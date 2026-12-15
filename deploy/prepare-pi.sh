#!/bin/sh
# Prepare a Debian ARM64 host for MyGarmin without starting or enabling it.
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
case "$expected_sha" in
    *[!0-9a-f]*|'') echo "Expected SHA-256 must be 64 lowercase hexadecimal characters." >&2; exit 2 ;;
esac
[ "${#expected_sha}" -eq 64 ] || { echo "Expected SHA-256 must be 64 lowercase hexadecimal characters." >&2; exit 2; }
[ -f "$binary" ] && [ -x "$binary" ] || { echo "Binary must be an executable regular file." >&2; exit 1; }

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
project_dir=$(CDPATH= cd -- "$script_dir/.." && pwd)
unit_source="$script_dir/systemd/mygarmin.service"
config_source="$project_dir/config.example.json"
env_source="$script_dir/mygarmin.env.example"

for source in "$unit_source" "$config_source" "$env_source"; do
    [ -f "$source" ] || { echo "Required deployment file is missing: $source" >&2; exit 1; }
done

for directory in /var/lib/mygarmin /etc/mygarmin /etc/mygarmin/secrets; do
    if [ -L "$directory" ]; then
        echo "Refusing to use a symlinked deployment directory: $directory" >&2
        exit 1
    fi
done
for file in /var/lib/mygarmin/config.json /etc/mygarmin/mygarmin.env \
    /etc/mygarmin/secrets/garmin-personal-api.key \
    /etc/mygarmin/secrets/http-origin-token /etc/systemd/system/mygarmin.service; do
    if [ -L "$file" ] || { [ -e "$file" ] && [ ! -f "$file" ]; }; then
        echo "Refusing to replace a non-regular deployment file: $file" >&2
        exit 1
    fi
done

actual_sha=$(sha256sum "$binary" | awk '{print $1}')
[ "$actual_sha" = "$expected_sha" ] || { echo "Binary SHA-256 does not match the supplied value." >&2; exit 1; }

if ! getent group mygarmin >/dev/null; then
    groupadd --system mygarmin
fi
if ! id mygarmin >/dev/null 2>&1; then
    useradd --system --gid mygarmin --home-dir /var/lib/mygarmin \
        --create-home --shell /usr/sbin/nologin mygarmin
fi

install -o root -g root -m 0755 "$binary" /usr/local/bin/mygarmin
install -d -o mygarmin -g mygarmin -m 0700 /var/lib/mygarmin
install -d -o root -g mygarmin -m 0750 /etc/mygarmin/secrets

if [ ! -e /var/lib/mygarmin/config.json ]; then
    install -o mygarmin -g mygarmin -m 0600 "$config_source" /var/lib/mygarmin/config.json
fi

if [ ! -e /etc/mygarmin/mygarmin.env ]; then
    install -o root -g mygarmin -m 0640 "$env_source" /etc/mygarmin/mygarmin.env
fi

for secret in garmin-personal-api.key http-origin-token; do
    secret_path="/etc/mygarmin/secrets/$secret"
    if [ ! -e "$secret_path" ]; then
        install -o mygarmin -g mygarmin -m 0600 /dev/null "$secret_path"
    else
        chown mygarmin:mygarmin "$secret_path"
        chmod 0600 "$secret_path"
    fi
done

if [ -e /etc/systemd/system/mygarmin.service ]; then
    if ! cmp -s "$unit_source" /etc/systemd/system/mygarmin.service; then
        echo "Existing MyGarmin unit differs; refusing to replace it." >&2
        exit 1
    fi
else
    install -o root -g root -m 0644 "$unit_source" /etc/systemd/system/mygarmin.service
fi

systemctl daemon-reload
echo "Prepared MyGarmin $(/usr/local/bin/mygarmin --version)."
echo "Service remains stopped and disabled. Review /etc/mygarmin/mygarmin.env and /var/lib/mygarmin/config.json."
echo "Garmin key file: /etc/mygarmin/secrets/garmin-personal-api.key (owner mygarmin, mode 0600)."
