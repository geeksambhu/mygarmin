#!/bin/sh
# Prepare a Debian ARM64 host for MyGarmin without starting or enabling it.
set -eu

usage() {
    echo "Usage: sudo $0 /path/to/mygarmin EXPECTED_SHA256 /path/to/mygarmin-tunnel-token" >&2
    exit 2
}

[ "$#" -eq 3 ] || usage
[ "$(id -u)" -eq 0 ] || { echo "Run this script with sudo." >&2; exit 1; }
[ "$(uname -m)" = "aarch64" ] || { echo "This installer targets 64-bit ARM Linux." >&2; exit 1; }

binary=$1
expected_sha=$2
tunnel_token=$3
case "$expected_sha" in
    *[!0-9a-f]*|'') echo "Expected SHA-256 must be 64 lowercase hexadecimal characters." >&2; exit 2 ;;
esac
[ "${#expected_sha}" -eq 64 ] || { echo "Expected SHA-256 must be 64 lowercase hexadecimal characters." >&2; exit 2; }
[ -f "$binary" ] && [ -x "$binary" ] || { echo "Binary must be an executable regular file." >&2; exit 1; }
[ -f "$tunnel_token" ] && [ ! -L "$tunnel_token" ] || { echo "Tunnel token must be a regular file, not a symlink." >&2; exit 1; }
token_mode=$(stat -c '%a' "$tunnel_token")
case "$token_mode" in
    400|600) ;;
    *) echo "Tunnel token file must have mode 0400 or 0600." >&2; exit 1 ;;
esac

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
project_dir=$(CDPATH= cd -- "$script_dir/.." && pwd)
unit_source="$script_dir/systemd/mygarmin.service"
cloudflared_unit_template="$script_dir/systemd/cloudflared-mygarmin.service.in"
config_source="$project_dir/config.example.json"
env_source="$script_dir/mygarmin.env.example"

for source in "$unit_source" "$cloudflared_unit_template" "$config_source" "$env_source"; do
    [ -f "$source" ] || { echo "Required deployment file is missing: $source" >&2; exit 1; }
done

actual_sha=$(sha256sum "$binary" | awk '{print $1}')
[ "$actual_sha" = "$expected_sha" ] || { echo "Binary SHA-256 does not match the supplied value." >&2; exit 1; }

cloudflared_bin=$(command -v cloudflared || true)
case "$cloudflared_bin" in
    /*) ;;
    *) echo "cloudflared must already be installed at an absolute path." >&2; exit 1 ;;
esac
[ -x "$cloudflared_bin" ] || { echo "cloudflared executable is unavailable." >&2; exit 1; }
if ! "$cloudflared_bin" tunnel --no-autoupdate run --help 2>&1 | grep -q -- '--token-file'; then
    echo "Installed cloudflared does not support secure token-file operation." >&2
    exit 1
fi
case "$cloudflared_bin" in
    *[!A-Za-z0-9_./-]*) echo "cloudflared path contains unsupported characters." >&2; exit 1 ;;
esac

cloudflared_unit_tmp=$(mktemp)
trap 'rm "$cloudflared_unit_tmp"' EXIT HUP INT TERM
sed "s|@CLOUDFLARED_BIN@|$cloudflared_bin|g" "$cloudflared_unit_template" > "$cloudflared_unit_tmp"

for directory in /var/lib/mygarmin /etc/mygarmin /etc/mygarmin/secrets \
    /etc/cloudflared /etc/cloudflared/mygarmin; do
    if [ -L "$directory" ]; then
        echo "Refusing to use a symlinked deployment directory: $directory" >&2
        exit 1
    fi
done
for file in /var/lib/mygarmin/config.json /etc/mygarmin/mygarmin.env \
    /etc/mygarmin/secrets/garmin-personal-api.key \
    /etc/mygarmin/secrets/http-origin-token /etc/systemd/system/mygarmin.service \
    /etc/cloudflared/mygarmin/token /etc/systemd/system/cloudflared-mygarmin.service; do
    if [ -L "$file" ] || { [ -e "$file" ] && [ ! -f "$file" ]; }; then
        echo "Refusing to replace a non-regular deployment file: $file" >&2
        exit 1
    fi
done

if [ -e /etc/cloudflared/mygarmin/token ] && ! cmp -s "$tunnel_token" /etc/cloudflared/mygarmin/token; then
    echo "A different MyGarmin tunnel token is already installed; refusing to replace it." >&2
    exit 1
fi
if [ -e /etc/systemd/system/mygarmin.service ] &&
    ! cmp -s "$unit_source" /etc/systemd/system/mygarmin.service; then
    echo "Existing MyGarmin unit differs; refusing to replace it." >&2
    exit 1
fi
if [ -e /etc/systemd/system/cloudflared-mygarmin.service ] &&
    ! cmp -s "$cloudflared_unit_tmp" /etc/systemd/system/cloudflared-mygarmin.service; then
    echo "Existing Cloudflare MyGarmin unit differs; refusing to replace it." >&2
    exit 1
fi

if ! getent group mygarmin >/dev/null; then
    groupadd --system mygarmin
fi
if ! id mygarmin >/dev/null 2>&1; then
    useradd --system --gid mygarmin --home-dir /var/lib/mygarmin \
        --create-home --shell /usr/sbin/nologin mygarmin
fi
if ! getent group cloudflared-mygarmin >/dev/null; then
    groupadd --system cloudflared-mygarmin
fi
if ! id cloudflared-mygarmin >/dev/null 2>&1; then
    useradd --system --gid cloudflared-mygarmin --no-create-home \
        --home-dir /nonexistent --shell /usr/sbin/nologin cloudflared-mygarmin
fi

install -o root -g root -m 0755 "$binary" /usr/local/bin/mygarmin
install -d -o mygarmin -g mygarmin -m 0700 /var/lib/mygarmin
install -d -o root -g mygarmin -m 0750 /etc/mygarmin/secrets

if [ ! -e /var/lib/mygarmin/config.json ]; then
    install -o mygarmin -g mygarmin -m 0600 "$config_source" /var/lib/mygarmin/config.json
else
    chown mygarmin:mygarmin /var/lib/mygarmin/config.json
    chmod 0600 /var/lib/mygarmin/config.json
fi

if [ ! -e /etc/mygarmin/mygarmin.env ]; then
    install -o root -g mygarmin -m 0640 "$env_source" /etc/mygarmin/mygarmin.env
else
    chown root:mygarmin /etc/mygarmin/mygarmin.env
    chmod 0640 /etc/mygarmin/mygarmin.env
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

install -d -o root -g cloudflared-mygarmin -m 0750 /etc/cloudflared/mygarmin
if [ ! -e /etc/cloudflared/mygarmin/token ]; then
    install -o cloudflared-mygarmin -g cloudflared-mygarmin -m 0600 \
        "$tunnel_token" /etc/cloudflared/mygarmin/token
else
    chown cloudflared-mygarmin:cloudflared-mygarmin /etc/cloudflared/mygarmin/token
    chmod 0600 /etc/cloudflared/mygarmin/token
fi

if [ ! -e /etc/systemd/system/mygarmin.service ]; then
    install -o root -g root -m 0644 "$unit_source" /etc/systemd/system/mygarmin.service
fi

if [ ! -e /etc/systemd/system/cloudflared-mygarmin.service ]; then
    install -o root -g root -m 0644 "$cloudflared_unit_tmp" /etc/systemd/system/cloudflared-mygarmin.service
fi

systemctl daemon-reload
echo "Prepared MyGarmin $(/usr/local/bin/mygarmin --version)."
echo "MyGarmin and its dedicated Cloudflare Tunnel unit remain stopped and disabled."
echo "Review /etc/mygarmin/mygarmin.env and /var/lib/mygarmin/config.json."
echo "Garmin key file: /etc/mygarmin/secrets/garmin-personal-api.key (owner mygarmin, mode 0600)."
