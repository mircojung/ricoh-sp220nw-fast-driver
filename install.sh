#!/bin/sh
# Simple setup for fastipp: CUPS backend + printer queue.
# PPD alone is NOT enough — this script installs the backend binary too.
#
# Usage (from the dist tarball — no Rust needed, binary is included):
#   ./install.sh <printer-host> [ipp-path] [queue-name]
# Example:
#   ./install.sh 192.168.1.50 /ipp/print RICOH-SP220Nw-FAST
#
# From the source repo, cargo is used to build the binary first.
set -e
cd "$(dirname "$0")"

HOST="${1:?usage: ./install.sh <printer-host> [ipp-path] [queue-name]}"
IPP_PATH="${2:-/ipp/print}"
QUEUE="${3:-RICOH-SP220Nw-FAST}"

# Pick a binary: prebuilt (dist tarball) > previously built > build from source
if [ -x ./fastipp ]; then
    BIN=./fastipp
elif [ -x target/release/fastipp ]; then
    BIN=target/release/fastipp
else
    command -v cargo >/dev/null || { echo "ERROR: no prebuilt binary and no cargo. Install Rust/Cargo or use the dist tarball."; exit 1; }
    cargo build --release
    BIN=target/release/fastipp
fi

# 1) Backend into the CUPS backend directory
sudo install -m 0755 "$BIN" /usr/lib/cups/backend/fastipp

# 2) (Re)create the printer queue with the direct-IPP backend URI
sudo lpadmin -p "$QUEUE" -E \
    -v "fastipp://${HOST}:631${IPP_PATH}" \
    -P ppd/ricoh-sp220nw.ppd \
    -L "Ricoh SP 220Nw (fast direct IPP)"

echo "fastipp installed for ${HOST}. Test with: lp -d $QUEUE -o job-sheets=none /etc/hostname"
