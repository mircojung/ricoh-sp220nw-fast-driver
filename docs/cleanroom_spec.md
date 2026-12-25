# Clean-Room Specification — Ricoh SP 220Nw, direct IPP (fastipp)

Derived only from our own capture (`captures/cups_trace.pcap`, gitignored),
black-box probes, and live print tests against the printer. No foreign driver
code was consulted.

## 1. Why the old setup is slow (Phase 2)

- First IPP request (`Get-Printer-Attributes`) hung for **130.8 s**; then
  24.6 s of IPP polling followed. The actual document transfer was small and
  fast once the connection worked. Port 9100 was never used.
- Conclusion: the delay is IPP negotiation, not data volume. The fix is to
  skip negotiation entirely: one `Print-Job` POST, no
  `Get-Printer-Attributes`, no `Expect: 100-continue`.

## 2. The fastipp flow

1. CUPS renders the job to `application/vnd.cups-raster` (PPD
   `cupsBitsPerColor 8`, `cupsColorSpace 3` DeviceK, 600 dpi).
2. `src/c_bridge.c` converts CUPS raster to PWG raster
   (`image/pwg-raster`) using only `libcupsimage`
   (`cupsRasterOpen` / `cupsRasterReadHeader2` / `cupsRasterReadPixels` /
   `cupsRasterWriteHeader2` / `cupsRasterWritePixels` with
   `CUPS_RASTER_WRITE_PWG`). No hand-written raster parser. The only
   pixel manipulation is inverting `cupsColorSpace 3` (DeviceK) pixels
   (see §3) — all other colorspaces pass through unchanged.
3. `src/main.rs` sends a single `POST /ipp/print` (IPP `Print-Job` 0x0002,
   `document-format: image/pwg-raster`) via HTTP/1.1, `Connection: close`.
   The target comes exclusively from the queue's `DEVICE_URI`
   (`fastipp://host:port/path`); nothing is hardcoded.

## 3. Pixel semantics (verified live, 2026-12-25)

- CUPS DeviceK, 8-bit: **0 = white, 255 = black** (verified locally with a
  black-rectangle test page: first rows all `0x00`).
- 1-bit raster: **1 = black**, MSB-first — already correct in PWG.
- DeviceK (`cupsColorSpace 3`) pixels must be inverted (8-bit `255-v`,
  1-bit bitwise NOT): Firefox's `ColorModel=Gray` jobs (cs==3) printed
  white-on-black in jobs 73/96 and correctly in job 103 after the fix.
  Other colorspaces (e.g. cs==18 SW) pass through unchanged — blanket
  inversion (jobs 51/52) broke those, and there is no
  `<128`/`>=128` threshold anywhere in the shipped code.
- Stock CUPS converts DeviceK to RGB (`cupsColorSpace 1`) when writing PWG;
  fastipp instead forwards DeviceK (`cupsColorSpace 3`) and the printer
  accepts it — verified by live prints.

## 4. Protocol quirks

- The printer's IPP stack rejects the 2-byte *group version* in attribute
  groups — send group tag `0x01` followed directly by attributes (exactly
  what CUPS itself does).
- The printer stalls for ~60 s after invalid documents; don't fuzz it.

## 5. Historical (abandoned) exploration

An earlier Phase-3 attempt used raw port 9100 (PJL/DDST/JBIG1) instead of
IPP. It was abandoned in favour of the direct-IPP approach above; those
probes remain only as background — no DDST/JBIG code ships in this repo.
