#![forbid(unsafe_code)]

use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce, aead::Aead, aead::Payload};
use hkdf::Hkdf;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use sha2::Sha256;
use std::{fs, path::Path, sync::Mutex, time::Duration};
use thiserror::Error;
use zeroize::Zeroizing;

const KEY_BYTES: usize = 32;
const NONCE_BYTES: usize = 24;
const MAX_KEY_BYTES: usize = 512;
const MAX_VALUE_BYTES: usize = 2 * 1024 * 1024;
const CACHE_SCHEMA_VERSION: i64 = 1;
const HKDF_SALT: &[u8] = b"mygarmin encrypted cache key derivation v1";

#[derive(Debug, Error)]
pub enum CacheError {
    #[error("cache I/O failed")]
    Io(#[from] std::io::Error),
    #[error("cache database failed")]
    Database(#[from] rusqlite::Error),
    #[error("cache encryption failed")]
    Encryption,
    #[error("cache value exceeds the 2 MiB limit")]
    ValueTooLarge,
    #[error("cache key must contain between 1 and 512 bytes")]
    InvalidKey,
    #[error("cache key must be exactly 32 bytes")]
    InvalidMasterKey,
    #[error("cache key derivation failed")]
    KeyDerivation,
    #[error("cache schema version is newer than this binary supports")]
    NewerSchema,
    #[error("cache mutex was poisoned")]
    Poisoned,
    #[error("cached JSON is invalid")]
    InvalidJson(#[from] serde_json::Error),
}

pub struct Cache {
    connection: Mutex<Connection>,
    encryption_key: Zeroizing<[u8; KEY_BYTES]>,
    index_key: Zeroizing<[u8; KEY_BYTES]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheStats {
    pub entries: u64,
    pub encrypted_bytes: u64,
}

impl Cache {
    pub fn open(path: &Path, master_key: &[u8]) -> Result<Self, CacheError> {
        if master_key.len() != KEY_BYTES {
            return Err(CacheError::InvalidMasterKey);
        }
        prepare_private_path(path)?;

        let hkdf = Hkdf::<Sha256>::new(Some(HKDF_SALT), master_key);
        let mut encryption_key = Zeroizing::new([0; KEY_BYTES]);
        let mut index_key = Zeroizing::new([0; KEY_BYTES]);
        hkdf.expand(b"payload encryption", encryption_key.as_mut())
            .map_err(|_| CacheError::KeyDerivation)?;
        hkdf.expand(b"opaque cache index", index_key.as_mut())
            .map_err(|_| CacheError::KeyDerivation)?;

        let connection = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        connection.busy_timeout(Duration::from_secs(2))?;
        connection.pragma_update(None, "journal_mode", "DELETE")?;
        connection.pragma_update(None, "synchronous", "FULL")?;
        connection.pragma_update(None, "secure_delete", "ON")?;
        connection.pragma_update(None, "temp_store", "MEMORY")?;
        migrate(&connection)?;

        Ok(Self {
            connection: Mutex::new(connection),
            encryption_key,
            index_key,
        })
    }

    pub fn generate_master_key() -> Result<Zeroizing<[u8; KEY_BYTES]>, CacheError> {
        let mut key = Zeroizing::new([0; KEY_BYTES]);
        getrandom::fill(key.as_mut()).map_err(|_| CacheError::Encryption)?;
        Ok(key)
    }

    pub fn put(
        &self,
        key: &str,
        value: &serde_json::Value,
        ttl: Duration,
    ) -> Result<(), CacheError> {
        validate_key(key)?;
        let plaintext = Zeroizing::new(serde_json::to_vec(value)?);
        if plaintext.len() > MAX_VALUE_BYTES {
            return Err(CacheError::ValueTooLarge);
        }
        let index = self.index(key)?;
        let cipher = XChaCha20Poly1305::new_from_slice(self.encryption_key.as_ref())
            .map_err(|_| CacheError::Encryption)?;
        let mut nonce = Zeroizing::new([0; NONCE_BYTES]);
        getrandom::fill(nonce.as_mut()).map_err(|_| CacheError::Encryption)?;
        let ciphertext = cipher
            .encrypt(
                &XNonce::try_from(&nonce[..]).map_err(|_| CacheError::Encryption)?,
                Payload {
                    msg: &plaintext,
                    aad: &index,
                },
            )
            .map_err(|_| CacheError::Encryption)?;
        let mut sealed = Vec::with_capacity(NONCE_BYTES + ciphertext.len());
        sealed.extend_from_slice(nonce.as_ref());
        sealed.extend_from_slice(&ciphertext);

        let ttl = i64::try_from(ttl.as_secs()).unwrap_or(i64::MAX);
        let expires_at = unix_time().saturating_add(ttl);
        self.connection
            .lock()
            .map_err(|_| CacheError::Poisoned)?
            .execute(
                "INSERT INTO cache (cache_key, expires_at, ciphertext) VALUES (?1, ?2, ?3) \
                 ON CONFLICT(cache_key) DO UPDATE SET expires_at=excluded.expires_at, ciphertext=excluded.ciphertext",
                params![index.as_slice(), expires_at, sealed],
            )?;
        Ok(())
    }

    pub fn get(&self, key: &str) -> Result<Option<serde_json::Value>, CacheError> {
        validate_key(key)?;
        let index = self.index(key)?;
        let connection = self.connection.lock().map_err(|_| CacheError::Poisoned)?;
        let row: Option<(i64, Vec<u8>)> = connection
            .query_row(
                "SELECT expires_at, ciphertext FROM cache WHERE cache_key=?1",
                params![index.as_slice()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((expires_at, sealed)) = row else {
            return Ok(None);
        };
        if expires_at <= unix_time() {
            connection.execute(
                "DELETE FROM cache WHERE cache_key=?1",
                params![index.as_slice()],
            )?;
            return Ok(None);
        }
        if sealed.len() < NONCE_BYTES {
            return Err(CacheError::Encryption);
        }
        let (nonce_bytes, ciphertext) = sealed.split_at(NONCE_BYTES);
        let nonce = XNonce::try_from(nonce_bytes).map_err(|_| CacheError::Encryption)?;
        let cipher = XChaCha20Poly1305::new_from_slice(self.encryption_key.as_ref())
            .map_err(|_| CacheError::Encryption)?;
        let plaintext = Zeroizing::new(
            cipher
                .decrypt(
                    &nonce,
                    Payload {
                        msg: ciphertext,
                        aad: &index,
                    },
                )
                .map_err(|_| CacheError::Encryption)?,
        );
        Ok(Some(serde_json::from_slice(&plaintext)?))
    }

    pub fn purge_expired(&self) -> Result<u64, CacheError> {
        let removed = self
            .connection
            .lock()
            .map_err(|_| CacheError::Poisoned)?
            .execute("DELETE FROM cache WHERE expires_at <= ?1", [unix_time()])?;
        Ok(removed as u64)
    }

    pub fn purge_all(&self) -> Result<u64, CacheError> {
        let removed = self
            .connection
            .lock()
            .map_err(|_| CacheError::Poisoned)?
            .execute("DELETE FROM cache", [])?;
        Ok(removed as u64)
    }

    pub fn stats(&self) -> Result<CacheStats, CacheError> {
        let connection = self.connection.lock().map_err(|_| CacheError::Poisoned)?;
        let (entries, encrypted_bytes): (i64, i64) = connection.query_row(
            "SELECT COUNT(*), COALESCE(SUM(length(ciphertext)), 0) FROM cache",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Ok(CacheStats {
            entries: entries as u64,
            encrypted_bytes: encrypted_bytes as u64,
        })
    }

    fn index(&self, key: &str) -> Result<[u8; 32], CacheError> {
        use hmac::{Hmac, Mac};
        let mut mac = Hmac::<Sha256>::new_from_slice(self.index_key.as_ref())
            .map_err(|_| CacheError::KeyDerivation)?;
        mac.update(key.as_bytes());
        Ok(mac.finalize().into_bytes().into())
    }
}

fn validate_key(key: &str) -> Result<(), CacheError> {
    if key.is_empty() || key.len() > MAX_KEY_BYTES {
        return Err(CacheError::InvalidKey);
    }
    Ok(())
}

fn unix_time() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .min(i64::MAX as u64) as i64
}

fn migrate(connection: &Connection) -> Result<(), CacheError> {
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version > CACHE_SCHEMA_VERSION {
        return Err(CacheError::NewerSchema);
    }
    if version == 0 {
        let transaction = connection.unchecked_transaction()?;
        transaction.execute_batch(
            "CREATE TABLE cache (
                cache_key BLOB PRIMARY KEY NOT NULL,
                expires_at INTEGER NOT NULL,
                ciphertext BLOB NOT NULL
             ) WITHOUT ROWID;
             PRAGMA user_version = 1;",
        )?;
        transaction.commit()?;
    }
    Ok(())
}

fn prepare_private_path(path: &Path) -> Result<(), CacheError> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    if let Some(parent) = parent {
        #[cfg(unix)]
        {
            use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
            if !parent.exists() {
                let mut builder = fs::DirBuilder::new();
                builder.recursive(true).mode(0o700);
                builder.create(parent)?;
            }
            let metadata = fs::symlink_metadata(parent)?;
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "cache directory must not be a symlink",
                )
                .into());
            }
            if metadata.permissions().mode() & 0o077 != 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "cache directory permissions must be 700 or stricter",
                )
                .into());
            }
        }
        #[cfg(not(unix))]
        fs::create_dir_all(parent)?;
    }

    if path.exists() {
        let metadata = fs::symlink_metadata(path)?;
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "cache database must be a regular file",
            )
            .into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o077 != 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "cache database permissions must be 600 or stricter",
                )
                .into());
            }
        }
    } else {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        drop(options.open(path)?);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn cache_path() -> std::path::PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let directory = std::env::temp_dir().join(format!(
            "mygarmin-cache-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
        }
        directory.join("cache.sqlite")
    }

    fn remove_cache(path: &Path) {
        let _ = fs::remove_file(path);
        let _ = fs::remove_dir(path.parent().unwrap());
    }

    #[test]
    fn cache_round_trip_is_encrypted_and_keyed() {
        let path = cache_path();
        let master_key = Cache::generate_master_key().unwrap();
        let cache = Cache::open(&path, &master_key[..]).unwrap();
        let secret = json!({"resting_hr": 54, "private_note": "synthetic health record"});
        cache
            .put("daily-summary:2026-01-02", &secret, Duration::from_secs(60))
            .unwrap();
        assert_eq!(cache.get("daily-summary:2026-01-02").unwrap(), Some(secret));
        assert_eq!(cache.get("daily-summary:2026-01-03").unwrap(), None);
        assert_eq!(cache.stats().unwrap().entries, 1);
        drop(cache);

        let bytes = fs::read(&path).unwrap();
        assert!(
            !bytes
                .windows(b"synthetic health record".len())
                .any(|window| window == b"synthetic health record")
        );
        assert!(
            !bytes
                .windows(b"daily-summary:2026-01-02".len())
                .any(|window| window == b"daily-summary:2026-01-02")
        );
        remove_cache(&path);
    }

    #[test]
    fn cache_rejects_wrong_key_and_invalid_inputs() {
        let path = cache_path();
        let first_key = Cache::generate_master_key().unwrap();
        let wrong_key = Cache::generate_master_key().unwrap();
        let cache = Cache::open(&path, &first_key[..]).unwrap();
        cache
            .put(
                "health:today",
                &json!({"value": 1}),
                Duration::from_secs(60),
            )
            .unwrap();
        assert_eq!(
            Cache::open(&path, &wrong_key[..])
                .unwrap()
                .get("health:today")
                .unwrap(),
            None
        );
        assert!(matches!(
            cache.put("", &json!({}), Duration::from_secs(1)),
            Err(CacheError::InvalidKey)
        ));
        assert!(matches!(
            Cache::open(&path, b"short"),
            Err(CacheError::InvalidMasterKey)
        ));
        let index = cache.index("health:today").unwrap();
        cache
            .connection
            .lock()
            .unwrap()
            .execute(
                "UPDATE cache SET ciphertext=zeroblob(length(ciphertext)) WHERE cache_key=?1",
                params![index.as_slice()],
            )
            .unwrap();
        assert!(matches!(
            cache.get("health:today"),
            Err(CacheError::Encryption)
        ));
        assert_eq!(cache.purge_all().unwrap(), 1);
        assert_eq!(cache.stats().unwrap().entries, 0);
        drop(cache);
        remove_cache(&path);
    }

    #[test]
    fn cache_expires_entries() {
        let path = cache_path();
        let key = Cache::generate_master_key().unwrap();
        let cache = Cache::open(&path, &key[..]).unwrap();
        cache
            .put("short-lived", &json!([1]), Duration::ZERO)
            .unwrap();
        assert_eq!(cache.get("short-lived").unwrap(), None);
        assert_eq!(cache.purge_expired().unwrap(), 0);
        drop(cache);
        remove_cache(&path);
    }

    #[cfg(unix)]
    #[test]
    fn cache_files_are_private_and_symlink_databases_are_rejected() {
        use std::os::unix::fs::PermissionsExt;

        let path = cache_path();
        let key = Cache::generate_master_key().unwrap();
        let cache = Cache::open(&path, &key[..]).unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        drop(cache);

        let symlink = path.with_file_name("cache-link.sqlite");
        std::os::unix::fs::symlink(&path, &symlink).unwrap();
        assert!(matches!(
            Cache::open(&symlink, &key[..]),
            Err(CacheError::Io(error)) if error.kind() == std::io::ErrorKind::PermissionDenied
        ));
        let _ = fs::remove_file(symlink);
        remove_cache(&path);
    }
}
