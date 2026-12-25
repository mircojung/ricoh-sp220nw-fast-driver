# Clean-Room Specification — Ricoh SP 220Nw DDST over raw port 9100

Derived only from our own capture (`captures/cups_trace.pcap`) and black-box
probes against `10.10.11.209:9100` (Python stdlib socket). No foreign driver
code was consulted.

## 1. Why the old setup is slow (Phase 2)

- First IPP request (`Get-Printer-Attributes`) hung for **130.8 s**; then
  24.6 s of IPP polling followed. The actual document transfer was small and
  fast once the connection worked. Port 9100 was never used.
- Conclusion: the delay is IPP/SNMP negotiation, not data volume. A raw-9100
  filter avoids both loops.

## 2. Black-box PJL probing on port 9100

| Probe | Response | First byte |
|---|---|---|
| `\x1b%-12345X@PJL INFO ID\r\n\x1b%-12345X\r\n` | `@PJL INFO ID\r\n"SP 220Nw"\r\n\x0c` (27 bytes) | ~0.59 s |
| `@PJL INFO STATUS\r\n` | `@PJL INFO STATUS\r\nCODE=40000\r\nDISPLAY="PANSTS_POWERSAVE" ... ENGINETYPE=PLILO2_LC-P ... \x0c` (155 bytes) | ~0.51 s |
| `@PJL INFO ID` without UEL | same 27-byte response | — |
| empty connection | 0 bytes | — |

Port 9100 speaks PJL and answers in ~0.5 s — two orders of magnitude faster
than the 130.8 s IPP stall.

## 3. CUPS raster input (local headers only)

- `/usr/include/cups/raster.h`: `cups_page_header2_t` (1796-byte header),
  sync `RaS3`/`3SaR`. Verified locally: `cupsRasterReadHeader2` returns
  **1 on success, 0 on EOF**; `cupsRasterReadPixels` returns bytes read.
- A locally generated `gstoraster` sample gave: 4761×6816 px, 8-bit gray,
  `cupsColorSpace 3`, 1 color. Byte **0 = white, 255 = black**
  (verified with a black-rectangle test page: first rows all `0x00`).
- `src/c_bridge.c` uses `libcupsimage` (`cupsRasterOpen`/`cupsRasterReadHeader2`
  /`cupsRasterReadPixels`) — no hand-written raster parser.
- 8-bit gray is thresholded at `>= 128` → black; 1-bit raster is passed as
  bit-packed MSB-first (`1 = black`), exactly what `jbg_enc_init` expects.

## 4. JBIG1 encoding (local `/usr/include/jbig.h`, JBIG-KIT 2.1)

- `jbg_enc_init(&enc, width, height, 1, planes, data_out, &acc)`;
  `jbg_enc_lrange(&enc, 0, 0)`;
  `jbg_enc_options(&enc, JBG_ILEAVE | JBG_SMID, JBG_TPDON | JBG_TPBON | JBG_DPON, 128, 0, 0)`;
  then `jbg_enc_out` / `jbg_enc_free`.
- Output starts with the JBIG1 BIE header (`00 00 01 ...`) — no `FF FB` magic.
  Locally verified by encoding a 8×8 test bitmap and decoding it with
  `jbg_dec_in` (round-trip returned the correct dimensions).

## 5. DDST framing (PJL sequence used by `rastertoddst`)

Job start:
```
\x1b%-12345X@PJL JOB NAME="CUPS"\r\n
@PJL SET PAPER=A4\r\n
@PJL SET COPIES=1\r\n
@PJL ENTER LANGUAGE = DDST\r\n
```
Per page:
```
@PJL SET DOTCOUNT=<black pixels>\r\n
@PJL SET W=<width px>\r\n
@PJL SET H=<height px>\r\n
@PJL SET L=<JBIG blob bytes>\r\n
@PJL SET B=<ceil(width/8)>\r\n
<raw JBIG1 blob>\r\n
@PJL SET PAGE=END\r\n
```
Job end:
```
@PJL EOJ\r\n\x1b%-12345X
```

## 6. Verification

- Local filter run on a 31 MB CUPS raster: **0.04–0.06 s** to produce the
  DDST stream (vs. 155 s old IPP path).
- `/tmp/black.ddst` (black-rectangle page) sent with
  `nc -w 3 10.10.11.209 9100 < /tmp/black.ddst` — sent in ~2 s; printer
  afterwards answered `@PJL INFO ID` normally. Physical paper output must be
  confirmed by the user.
