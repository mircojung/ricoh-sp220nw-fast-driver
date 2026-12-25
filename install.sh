#!/bin/sh
# Install rastertoddst (Rust + libcupsimage/libjbig C bridge) and create a
# CUPS printer on socket://10.10.11.209:9100. Note: this CUPS version rejects
# `?snmp=false` and `*cupsFilter2` in lpadmin, so the working syntax is used.
set -e
cd "$(dirname "$0")"

cargo build --release
sudo install -m 0755 target/release/rastertoddst /usr/lib/cups/filter/rastertoddst

# Create the fast DDST printer (-p = printer name, -P = PPD file).
# No -d: the existing default printer is left untouched.
sudo lpadmin -p RICOH-SP220Nw-FAST -E -v 'socket://10.10.11.209:9100' -P ppd/ricoh-sp220nw.ppd -L 'Ricoh SP 220Nw (DDST fast)'

echo 'Installed. Test with: lp -d RICOH-SP220Nw-FAST -o job-sheets=none test.txt'
