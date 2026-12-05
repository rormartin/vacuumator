#!/usr/bin/env bash
# Verify that no Valetudo files, config references, or processes remain on the robot
# and that Vacuumator is running and healthy.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

ROBOT_HOST="${ROBOT_HOST:-}"
SSH_KEY="${SSH_KEY:-${REPO_ROOT}/backups/ssh/dustfab-vacuumator.key}"

usage() {
    cat <<'EOF'
Usage: scripts/verify-clean-robot.sh --host <IP> [--key <ssh_key>]

Checks a Xiaomi Mi Robot Vacuum Gen1 over SSH to confirm:
  1. No files matching *valetudo* exist on the device.
  2. No references to valetudo exist under /etc/.
  3. No valetudo process is running.
  4. The vacuumator Upstart service is running.
  5. The Vacuumator HTTP API responds on port 80.
  6. Cloud-block iptables DNAT rules remain active.
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --host) [[ $# -ge 2 ]] || { echo "Error: --host requires a value." >&2; exit 2; }; ROBOT_HOST="$2"; shift 2 ;;
        --key)  [[ $# -ge 2 ]] || { echo "Error: --key requires a value." >&2; exit 2; }; SSH_KEY="$2"; shift 2 ;;
        -h|--help) usage; exit 0 ;;
        *) echo "Unknown option: $1" >&2; usage; exit 2 ;;
    esac
done

if [[ -z "$ROBOT_HOST" ]]; then
    echo "Error: --host <IP> is required (or set ROBOT_HOST)." >&2
    exit 2
fi

SSH_OPTS=(
    -i "$SSH_KEY"
    -o HostKeyAlgorithms=+ssh-rsa
    -o PubkeyAcceptedAlgorithms=+ssh-rsa
    -o StrictHostKeyChecking=no
    -o ConnectTimeout=10
)

echo "==> Auditing robot at ${ROBOT_HOST}..."

ssh "${SSH_OPTS[@]}" "root@${ROBOT_HOST}" 'sh -s' <<'REMOTE'
set -eu
FAIL=0

echo "[1/6] Checking for *valetudo* files..."
FILES="$(find /etc /usr/local /mnt/data /opt /root /var /tmp -iname '*valetudo*' 2>/dev/null || true)"
if [ -n "$FILES" ]; then
    echo "  FAIL: Found Valetudo files:"
    printf '%s\n' "$FILES" | sed 's/^/    /'
    FAIL=1
else
    echo "  OK: Zero *valetudo* files found."
fi

echo "[2/6] Checking /etc for valetudo references..."
REFS="$(grep -rn -i valetudo /etc/ 2>/dev/null || true)"
if [ -n "$REFS" ]; then
    echo "  FAIL: Found valetudo references in /etc:"
    printf '%s\n' "$REFS" | sed 's/^/    /'
    FAIL=1
else
    echo "  OK: Zero valetudo references in /etc."
fi

echo "[3/6] Checking running processes..."
PROCS="$(ps aux 2>/dev/null | grep -i '[v]aletudo' || true)"
if [ -n "$PROCS" ]; then
    echo "  FAIL: Found running valetudo process:"
    printf '%s\n' "$PROCS" | sed 's/^/    /'
    FAIL=1
else
    echo "  OK: No valetudo process running."
fi

echo "[4/6] Checking Upstart vacuumator service..."
SVC="$(status vacuumator 2>&1 || true)"
case "$SVC" in
    *"start/running"*)
        echo "  OK: $SVC"
        ;;
    *)
        echo "  FAIL: vacuumator is not running ($SVC)"
        FAIL=1
        ;;
esac

echo "[5/6] Checking Vacuumator HTTP API on 127.0.0.1:80..."
if wget -q -O - http://127.0.0.1/api/status >/dev/null 2>&1; then
    echo "  OK: http://127.0.0.1/api/status responded."
else
    echo "  FAIL: http://127.0.0.1/api/status did not respond."
    FAIL=1
fi

echo "[6/6] Checking cloud-block iptables NAT rules..."
NAT_RULES="$(iptables -t nat -S OUTPUT 2>/dev/null || true)"
if printf '%s\n' "$NAT_RULES" | grep -q '127.0.0.1:8053'; then
    echo "  OK: Local DNAT rules for 127.0.0.1:8053 are active."
else
    echo "  FAIL: Missing iptables NAT rules for 127.0.0.1:8053."
    FAIL=1
fi

if [ -f /mnt/data/vacuumator-matter/autostart ]; then
    echo "[Matter] Checking matter-service process (autostart enabled)..."
    MATTER_LINE="$(ps -o pid,stat,rss,comm | grep '[m]atter-service' || true)"
    if [ -n "$MATTER_LINE" ] && ! printf '%s\n' "$MATTER_LINE" | awk '{print $2}' | grep -q 'Z'; then
        echo "  OK: $MATTER_LINE"
    else
        echo "  FAIL: matter-service is not running cleanly (${MATTER_LINE:-missing})."
        FAIL=1
    fi
fi

echo ""
echo "--- Memory summary ---"
ps -o pid,rss,comm | grep -E 'PID|vacuumator|matter-service' || true
free -m | head -n 2 || true

exit "$FAIL"
REMOTE
