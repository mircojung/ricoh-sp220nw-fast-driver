# fastipp — delay-free direct-IPP driver for host-based Ricoh lasers (SP 220Nw)

A project by [748.io](https://748.io).

`fastipp` is a small CUPS backend that prints to host-based (GDI) Ricoh
laser printers such as the **SP 220Nw** without the multi-minute stalls the
stock CUPS flow suffers from.

## The problem

The SP 220Nw speaks slow IPP. With the stock CUPS flow, the scheduler sends a
`Get-Printer-Attributes` request before printing; the printer's weak
processor takes **~130 seconds** to answer it, and the job sits idle the
whole time (measured in `captures/cups_trace.pcap` — see
`analysis/timing_report.md`).

## The fix

`fastipp` skips all IPP negotiation:

1. Reads the job as CUPS raster (`application/vnd.cups-raster`).
2. Converts it to **PWG raster** (`image/pwg-raster`, PackBits-compressed)
   using the system `libcupsimage` via a ~40-line C bridge (`src/c_bridge.c`).
3. Sends a single `HTTP POST /ipp/print` with an IPP `Print-Job` (0x0002) —
   **no** `Get-Printer-Attributes`, **no** `Expect: 100-continue`,
   `Connection: close`.

Result: print start in **milliseconds-to-seconds** instead of minutes.

Verified live against a real SP 220Nw: text, rectangles and a real image
(small black logo + black→white gradient) all print correctly. The bridge
passes pixels unchanged except for DeviceK (`cupsColorSpace 3`, e.g.
Firefox `ColorModel=Gray`), which it inverts — no thresholding.

### Protocol quirks discovered (documented in `docs/cleanroom_spec.md`)

- The printer's IPP stack rejects the 2-byte *group version* in attribute
  groups — send the group tag `0x01` followed directly by attributes
  (exactly what CUPS itself does).
- The printer stalls for ~60 s after invalid documents; don't fuzz it.

## Simple setup (no build needed)

The PPD alone is not enough — the CUPS backend binary must also be
installed. The `dist/fastipp-0.1.0.tar.gz` release includes a prebuilt
binary, so:

```sh
tar -xzf fastipp-0.1.0.tar.gz
cd fastipp-0.1.0
./install.sh 192.168.1.50 /ipp/print RICOH-SP220Nw-FAST
lp -d RICOH-SP220Nw-FAST -o job-sheets=none some.pdf
```

Prerequisites: CUPS and Ghostscript. `sudo` is used once for the
backend/queue.

## Build & install from source

Requirements: `cargo`, `gcc`, libcups development files
(`/usr/include/cups/raster.h`, `libcupsimage`), CUPS running.

```sh
./install.sh 192.168.1.50 /ipp/print RICOH-SP220Nw-FAST
```

No IP addresses are hardcoded anywhere: the target comes exclusively from the
queue's device URI (`fastipp://host:port/path`), passed to the backend by CUPS
as `DEVICE_URI`.

Test:

```sh
lp -d RICOH-SP220Nw-FAST -o job-sheets=none /etc/hostname
```

## Repository layout

- `src/main.rs` — the backend (URI handling, IPP request building, HTTP POST)
- `src/c_bridge.c` — raster → PWG raster conversion via `libcupsimage`
- `build.rs` — links `libcupsimage` through the `cc` crate
- `ppd/ricoh-sp220nw.ppd` — minimal PPD (no `*cupsFilter`; CUPS hands the
  raster straight to the backend)
- `analysis/` — timing measurements from the captured trace
- `docs/cleanroom_spec.md` — observed protocol behaviour and verified pixel semantics (clean-room notes)
- `captures/` — local `.pcap` files, gitignored

## License

MIT — see `LICENSE`. This is a clean-room implementation based on observed
network traffic and public CUPS/libcupsimage interfaces; it contains no code
from any vendor driver.

---

Built by [748.io](https://748.io) — more at [https://748.io](https://748.io).
