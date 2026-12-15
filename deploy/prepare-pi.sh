#!/bin/sh
# Install a verified ARM64 MyGarmin binary under /opt without starting services.
set -eu

usage() {
    echo "Usage: sudo $0 /path/to/mygarmin EXPECTED_SHA256" >&2
    exit 2
}

[ "$#" -eq 2 ] || usage
[ "$(id -u)" -eq 0 ] || { echo "Run this script with sudo." >&2; exit 1; }
[ "$(uname -m)" = "aarch64" ] || { echo "This installer targets 64-bit ARM Linux." >&2; exit 1; }

binary=$1
expected_sha=$2
case "$expected_sha" in *[!0-9a-f]*|'') echo "Expected SHA-256 must be 64 lowercase hexadecimal characters." >&2; exit 2 ;; esac
[ "${#expected_sha}" -eq 64 ] || { echo "Expected SHA-256 must be 64 lowercase hexadecimal characters." >&2; exit 2; }
[ -f "$binary" ] && [ -x "$binary" ] || { echo "Binary must be an executable regular file." >&2; exit 1; }
[ ! -L "$binary" ] || { echo "Binary must not be a symlink." >&2; exit 1; }

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
project_dir=$(CDPATH= cd -- "$script_dir/.." && pwd)
unit_source="$script_dir/systemd/mygarmin.service"
config_source="$project_dir/config.example.json"
env_source="$script_dir/mygarmin.env.example"
for source in "$unit_source" "$config_source" "$env_source"; do
    [ -f "$source" ] || { echo "Required deployment file is missing: $source" >&2; exit 1; }
done

actual_sha=$(sha256sum "$binary" | awk '{print $1}')
[ "$actual_sha" = "$expected_sha" ] || { echo "Binary SHA-256 does not match the supplied value." >&2; exit 1; }
version=$("$binary" --version | awk '{print $2}')
case "$version" in *[!A-Za-z0-9._+-]*|'') echo "Binary returned an invalid version string." >&2; exit 1 ;; esac

for path in /opt/mygarmin /opt/mygarmin/releases /opt/mygarmin/config \
    /opt/mygarmin/secrets /opt/mygarmin/data /opt/mygarmin/data/home; do
    [ ! -L "$path" ] || { echo "Refusing to use symlinked path: $path" >&2; exit 1; }
done
for path in /etc/systemd/system/mygarmin.service /opt/mygarmin/current; do
    if [ -e "$path" ] && [ ! -L "$path" ] && [ ! -f "$path" ] && [ "$path" != /opt/mygarmin/current ]; then
        echo "Refusing to replace a non-regular file: $path" >&2
        exit 1
    fi
done
if [ -e /etc/systemd/system/mygarmin.service ] &&
    ! cmp -s "$unit_source" /etc/systemd/system/mygarmin.service; then
    echo "Existing MyGarmin systemd unit differs; inspect it before updating." >&2
    exit 1
fi
[ ! -e /opt/mygarmin/previous ] || [ -L /opt/mygarmin/previous ] || {
    echo "Refusing to replace a non-symlink previous release path." >&2
    exit 1
}
[ ! -e /opt/mygarmin/current.new ] || [ -L /opt/mygarmin/current.new ] || {
    echo "Refusing to replace a non-symlink current staging path." >&2
    exit 1
}
[ ! -e /opt/mygarmin/previous.new ] || [ -L /opt/mygarmin/previous.new ] || {
    echo "Refusing to replace a non-symlink previous staging path." >&2
    exit 1
}
for path in /opt/mygarmin/config/config.json /opt/mygarmin/mygarmin.env \
    /opt/mygarmin/secrets/garmin-personal-api.key; do
    if [ -L "$path" ] || { [ -e "$path" ] && [ ! -f "$path" ]; }; then
        echo "Refusing to use a non-regular configuration or secret path: $path" >&2
        exit 1
    fi
done
for link in /opt/mygarmin/current /opt/mygarmin/previous; do
    if [ -L "$link" ]; then
        target=$(readlink -f "$link") || { echo "Cannot resolve managed release link: $link" >&2; exit 1; }
        case "$target" in
            /opt/mygarmin/releases/*/mygarmin) [ -f "$target" ] && [ ! -L "$target" ] || { echo "Managed release link has invalid target: $link" >&2; exit 1; } ;;
            *) echo "Managed release link points outside the release directory: $link" >&2; exit 1 ;;
        esac
    fi
done

install -d -o root -g root -m 0755 /opt/mygarmin /opt/mygarmin/releases
install -d -o root -g root -m 0755 /opt/mygarmin/data

if ! getent group mygarmin >/dev/null; then
    groupadd --system mygarmin
fi
if ! id mygarmin >/dev/null 2>&1; then
    useradd --system --gid mygarmin --home-dir /opt/mygarmin/data/home \
        --create-home --shell /usr/sbin/nologin mygarmin
fi

install -d -o root -g mygarmin -m 0750 /opt/mygarmin/config /opt/mygarmin/secrets
install -d -o mygarmin -g mygarmin -m 0700 /opt/mygarmin/data /opt/mygarmin/data/home
release="/opt/mygarmin/releases/$version"
if [ -e "$release" ]; then
    [ -d "$release" ] && [ ! -L "$release" ] || { echo "Existing release path is not a regular directory." >&2; exit 1; }
    [ -f "$release/mygarmin.sha256" ] && [ "$(cat "$release/mygarmin.sha256")" = "$expected_sha" ] || {
        echo "Version $version already exists with different contents; refusing to overwrite it." >&2
        exit 1
    }
else
    install -d -o root -g root -m 0755 "$release"
    install -o root -g root -m 0755 "$binary" "$release/mygarmin"
    printf '%s\n' "$expected_sha" > "$release/mygarmin.sha256"
    chmod 0644 "$release/mygarmin.sha256"
fi

if [ ! -e /opt/mygarmin/config/config.json ]; then
    install -o mygarmin -g mygarmin -m 0600 "$config_source" /opt/mygarmin/config/config.json
fi
if [ ! -e /opt/mygarmin/secrets/garmin-personal-api.key ]; then
    install -o mygarmin -g mygarmin -m 0600 /dev/null /opt/mygarmin/secrets/garmin-personal-api.key
fi
if [ ! -e /opt/mygarmin/mygarmin.env ]; then
    install -o root -g mygarmin -m 0640 "$env_source" /opt/mygarmin/mygarmin.env
fi

if [ ! -e /etc/systemd/system/mygarmin.service ]; then
    install -o root -g root -m 0644 "$unit_source" /etc/systemd/system/mygarmin.service
fi

chown root:mygarmin /opt/mygarmin/mygarmin.env
chmod 0640 /opt/mygarmin/mygarmin.env
chown mygarmin:mygarmin /opt/mygarmin/secrets/garmin-personal-api.key
chmod 0600 /opt/mygarmin/secrets/garmin-personal-api.key
systemctl daemon-reload

if [ -L /opt/mygarmin/current ]; then
    previous_target=$(readlink /opt/mygarmin/current)
    ln -s "$previous_target" /opt/mygarmin/previous.new
    mv -Tf /opt/mygarmin/previous.new /opt/mygarmin/previous
fi
ln -s "$release" /opt/mygarmin/current.new
mv -Tf /opt/mygarmin/current.new /opt/mygarmin/current

echo "Installed MyGarmin $version at $release."
echo "Systemd service remains stopped and disabled; existing tunnel configuration was not changed."
echo "Review /opt/mygarmin/mygarmin.env and /opt/mygarmin/config/config.json."
echo "Garmin key file: /opt/mygarmin/secrets/garmin-personal-api.key (mygarmin:mygarmin, mode 0600)."
