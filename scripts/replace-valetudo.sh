#!/usr/bin/env bash
# Replace Valetudo with Vacuumator + Matter RVC on a rooted Xiaomi Mi Robot Vacuum Gen1
# and remove all Valetudo files and config references from the device.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

ROBOT_HOST="${ROBOT_HOST:-}"
SSH_KEY="${SSH_KEY:-${REPO_ROOT}/backups/ssh/robot.key}"
BACKUP_DIR=""
DO_BACKUP=1
DO_BUILD=0
RELEASE_DIR=""
ENABLE_MATTER_AUTOSTART=0
DRY_RUN=0

VACUUMATOR_BIN="${REPO_ROOT}/target/armv7-unknown-linux-musleabihf/release/vacuumator"
MATTER_BIN="${REPO_ROOT}/matter-service/target/armv7-unknown-linux-musleabihf/release/matter-service"
UPSTART_CONF="${SCRIPT_DIR}/vacuumator.conf"

usage() {
    cat <<'EOF'
Usage: scripts/replace-valetudo.sh --host <IP> [options]

Options:
  --host <IP>                 Robot IP address (or set ROBOT_HOST)
  --key <path>                SSH private key (default: backups/ssh/robot.key)
  --backup-dir <dir>          Local directory for Valetudo backups
                              (default: backups/valetudo-backup-<YYYYMMDD-HHMMSS>)
  --no-backup                 Skip pulling Valetudo files before removal
  --build                     Build ARMv7 release binaries before deploying
  --release-dir <dir>         Use downloaded GitHub Release binaries from <dir>
                              (vacuumator-armv7-musl, matter-service-armv7-musl)
  --enable-matter-autostart   Enable Matter service autostart on boot
  --dry-run                   Show planned steps without modifying the robot
  -h, --help                  Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --host) [[ $# -ge 2 ]] || { echo "Error: --host requires a value." >&2; exit 2; }; ROBOT_HOST="$2"; shift 2 ;;
        --key) [[ $# -ge 2 ]] || { echo "Error: --key requires a value." >&2; exit 2; }; SSH_KEY="$2"; shift 2 ;;
        --backup-dir) [[ $# -ge 2 ]] || { echo "Error: --backup-dir requires a value." >&2; exit 2; }; BACKUP_DIR="$2"; shift 2 ;;
        --no-backup) DO_BACKUP=0; shift ;;
        --build) DO_BUILD=1; shift ;;
        --release-dir) [[ $# -ge 2 ]] || { echo "Error: --release-dir requires a value." >&2; exit 2; }; RELEASE_DIR="$2"; shift 2 ;;
        --enable-matter-autostart) ENABLE_MATTER_AUTOSTART=1; shift ;;
        --dry-run) DRY_RUN=1; shift ;;
        -h|--help) usage; exit 0 ;;
        *) echo "Unknown option: $1" >&2; usage; exit 2 ;;
    esac
done

if [[ -z "$ROBOT_HOST" ]]; then
    echo "Error: --host <IP> is required (or set ROBOT_HOST)." >&2
    exit 2
fi

if [[ ! -f "$SSH_KEY" ]]; then
    echo "Error: SSH key not found at ${SSH_KEY}" >&2
    exit 1
fi

if [[ -z "$BACKUP_DIR" ]]; then
    BACKUP_DIR="${REPO_ROOT}/backups/valetudo-backup-$(date +%Y%m%d-%H%M%S)"
fi

SSH_OPTS=(
    -i "$SSH_KEY"
    -o HostKeyAlgorithms=+ssh-rsa
    -o PubkeyAcceptedAlgorithms=+ssh-rsa
    -o StrictHostKeyChecking=no
    -o ConnectTimeout=10
)

run_ssh() {
    ssh "${SSH_OPTS[@]}" "root@${ROBOT_HOST}" "$@"
}

if [[ -n "$RELEASE_DIR" ]]; then
    VACUUMATOR_BIN="${RELEASE_DIR}/vacuumator-armv7-musl"
    MATTER_BIN="${RELEASE_DIR}/matter-service-armv7-musl"
    if [[ -f "${RELEASE_DIR}/vacuumator.conf" ]]; then
        UPSTART_CONF="${RELEASE_DIR}/vacuumator.conf"
    fi
fi

if [[ "$DO_BUILD" -eq 1 ]]; then
    echo "==> Building ARMv7 musl release binaries..."
    if [[ "$DRY_RUN" -eq 0 ]]; then
        (cd "$REPO_ROOT" && cargo build --release --target armv7-unknown-linux-musleabihf -p vacuumator)
        (cd "${REPO_ROOT}/matter-service" && cargo build --release --target armv7-unknown-linux-musleabihf)
    else
        echo "  [dry-run] cargo build --release --target armv7-unknown-linux-musleabihf -p vacuumator"
        echo "  [dry-run] (cd matter-service && cargo build --release --target armv7-unknown-linux-musleabihf)"
    fi
fi

for f in "$VACUUMATOR_BIN" "$MATTER_BIN" "$UPSTART_CONF"; do
    if [[ ! -f "$f" ]]; then
        echo "Error: Required file not found: $f" >&2
        echo "Run with --build or build ARMv7 release binaries first." >&2
        exit 1
    fi
done

echo "==> Checking SSH connectivity to root@${ROBOT_HOST}..."
run_ssh "uname -a"

if [[ "$DRY_RUN" -eq 1 ]]; then
    echo ""
    echo "==> Dry-run summary (no changes made):"
    echo "  1. Backup Valetudo files to: ${BACKUP_DIR} (enabled=${DO_BACKUP})"
    echo "  2. Stop valetudo, vacuumator, and matter-service on ${ROBOT_HOST}"
    echo "  3. Upload $(basename "$VACUUMATOR_BIN") and $(basename "$MATTER_BIN") to /usr/local/bin/"
    echo "  4. Install ${UPSTART_CONF} to /etc/init/vacuumator.conf"
    echo "  5. Remove /etc/init/valetudo.conf, /usr/local/bin/valetudo, /mnt/data/valetudo*, /var/log/upstart/valetudo*, /tmp/valetudo*"
    echo "  6. Rename Valetudo banners in /etc/hosts, /etc/rc.local, and /etc/motd (keeping all firewall and host rules)"
    echo "  7. Start Upstart service 'vacuumator' and run scripts/verify-clean-robot.sh"
    exit 0
fi

if [[ "$DO_BACKUP" -eq 1 ]]; then
    echo "==> Backing up existing Valetudo and system files to ${BACKUP_DIR}..."
    mkdir -p "$BACKUP_DIR"
    for remote_path in \
        /usr/local/bin/valetudo \
        /etc/init/valetudo.conf \
        /mnt/data/valetudo_config.json \
        /mnt/data/valetudo.conf.orig \
        /etc/hosts \
        /etc/rc.local \
        /etc/motd
    do
        base="$(basename "$remote_path")"
        if run_ssh "test -f '${remote_path}'"; then
            echo "  Saving ${remote_path} -> ${BACKUP_DIR}/${base}"
            run_ssh "cat '${remote_path}'" > "${BACKUP_DIR}/${base}"
        fi
    done
fi

echo "==> Stopping existing services on ${ROBOT_HOST}..."
run_ssh 'sh -s' <<'REMOTE'
set -eu
stop valetudo 2>/dev/null || true
stop vacuumator 2>/dev/null || true
killall valetudo 2>/dev/null || true
killall matter-service 2>/dev/null || true
killall vacuumator 2>/dev/null || true
sleep 1
REMOTE

echo "==> Installing vacuumator and matter-service binaries..."
run_ssh "cat > /usr/local/bin/vacuumator.new && chmod 0755 /usr/local/bin/vacuumator.new && mv /usr/local/bin/vacuumator.new /usr/local/bin/vacuumator" < "$VACUUMATOR_BIN"
run_ssh "cat > /usr/local/bin/matter-service.new && chmod 0755 /usr/local/bin/matter-service.new && mv /usr/local/bin/matter-service.new /usr/local/bin/matter-service" < "$MATTER_BIN"

echo "==> Installing /etc/init/vacuumator.conf..."
run_ssh "cat > /etc/init/vacuumator.conf && chmod 0644 /etc/init/vacuumator.conf" < "$UPSTART_CONF"

echo "==> Preparing /mnt/data/vacuumator-matter..."
if [[ "$ENABLE_MATTER_AUTOSTART" -eq 1 ]]; then
    run_ssh "mkdir -p /mnt/data/vacuumator-matter && touch /mnt/data/vacuumator-matter/autostart"
else
    run_ssh "mkdir -p /mnt/data/vacuumator-matter"
fi

echo "==> Removing all Valetudo files and renaming legacy banners..."
run_ssh 'sh -s' <<'REMOTE'
set -eu

# Remove Valetudo Upstart job, binary, config, and logs
rm -f /etc/init/valetudo.conf
rm -f /usr/local/bin/valetudo
rm -rf /mnt/data/valetudo*
rm -f /var/log/upstart/valetudo*
rm -rf /tmp/valetudo*

# Keep all cloud-blocking host entries, but replace the legacy comment header
if [ -f /etc/hosts ]; then
    sed -i 's/### VALETUDO HOSTS/### VACUUMATOR CLOUD BLOCK HOSTS/g' /etc/hosts
fi

# Keep all iptables/ip6tables DNAT and REJECT rules, but replace the legacy comment header
if [ -f /etc/rc.local ]; then
    sed -i 's/### VALETUDO RC.LOCAL/### VACUUMATOR RC.LOCAL/g' /etc/rc.local
fi

# Clean Dustfab/Valetudo URL from /etc/motd
if [ -f /etc/motd ]; then
    sed -i 's|Built by Dustfab (https://fab.valetudo.cloud/)|Vacuumator (local cloud-free firmware)|g' /etc/motd
fi

sync
REMOTE

echo "==> Starting vacuumator via Upstart..."
run_ssh 'sh -s' <<'REMOTE'
set -eu
initctl reload-configuration
start vacuumator
sleep 2
status vacuumator
REMOTE

echo ""
"${SCRIPT_DIR}/verify-clean-robot.sh" --host "$ROBOT_HOST" --key "$SSH_KEY"
echo ""
echo "==> Migration complete. Open http://${ROBOT_HOST} to access the Vacuumator Web UI."
