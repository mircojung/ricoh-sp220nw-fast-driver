#!/bin/sh
# Install fastipp: CUPS backend + printer queue.
#
# Usage:
#   ./install.sh <printer-host> [ipp-path] [queue-name]
#
# Example:
#   ./install.sh 192.168.1.50 /ipp/print RICOH-SP220Nw-FAST
set -e
cd "$(dirname "$0")"

HOST="${1:?usage: ./install.sh <printer-host> [ipp-path] [queue-name]}"
IPP_PATH="${2:-/ipp/print}"
QUEUE="${3:-RICOH-SP220Nw-FAST}"

cargo build --release

# 1) Backend into the CUPS backend directory
sudo install -m 0755 target/release/fastipp /usr/lib/cups/backend/fastipp

# 2) (Re)create the printer queue with the direct-IPP backend URI
sudo lpadmin -p "$QUEUE" -E \
    -v "fastipp://${HOST}:631${IPP_PATH}" \
    -P ppd/ricoh-sp220nw.ppd \
    -L "Ricoh SP 220Nw (fast direct IPP)"

echo "fastipp installed for ${HOST}. Test with: lp -d $QUEUE -o job-sheets=none /etc/hostname"
