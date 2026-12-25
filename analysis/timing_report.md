# Timing-Report — RICOH-SP220Nw (PRINTER_IP), Phase 2

Capture: `captures/cups_trace.pcap` (gitignored) — 895 Pakete, 200 KiB, 194.52 s,
11:50:59.816–11:54:14.341 CET, Interface `enp4s0` (Client CLIENT_IP).
SHA256: `789168c981c16dc9c3151c67e82461def7156f857b4fa2477e24da12b13933cb`

Testjob: `RICOH-SP220Nw-22`, 1 Seite Text (`analysis/test.txt`, 1024 Bytes),
eingereicht 11:50:59, `lpstat -W completed` meldete ihn 11:53:41 abgeschlossen
(= ca. 162 s nach Einreichung).

## Zeitachse (relativ zum ersten Paket, t=0 = 11:50:59.816)

| t (s) | Ereignis |
|---|---|
| 0.00–5.13 | mDNS-Antworten des Druckers (3 Pakete), 2 SNMP-`get-request` (t=2.02, 4.02, **keine Antwort im Capture**) |
| 6.03 | TCP-Verbindung Client → Drucker, Port 631 |
| 6.08 | **Get-Printer-Attributes** (742 Bytes IPP) — Server antwortet nur `100 Continue` (t=6.089), **keine IPP-Antwort** |
| 6.34–70.89 | Client retransmittiert die 742-Byte-Anfrage 7× (TCP-RTO, bis 64 s Wartezeit) |
| 126.83–134.89 | Verbindung wird abgebaut (FIN/RST), ohne Antwort |
| **136.85** | Neuer Versuch: Get-Printer-Attributes — Antwort sofort (13 ms), danach Validate-Job, Create-Job |
| 136.98 | **Send-Document**: nur **1376 Bytes** TCP-Payload, Antwort in 16 ms |
| 137.00–161.50 | Polling-Schleife: wiederholt Get-Printer-Attributes + Get-Job-Attributes (Intervall ~1–7 s) |
| 161.50 | Letzte IPP-Antwort; Job 11:53:41 abgeschlossen |
| 194.00–194.52 | Nur noch NBNS-Refreshes (idle, irrelevant) |

## Datenmengen (tshark, exakt)

- Client → Drucker (Port 631): **447 Pakete, 118.869 Frame-Bytes, 93.651 TCP-Payload-Bytes**
- Drucker → Client: **427 Pakete, 64.105 Frame-Bytes, 39.139 TCP-Payload-Bytes**
- **Port 9100: 0 Pakete** (RAW wurde nie benutzt)
- SNMP (161): 2 Requests, 170 Bytes, keine Antwort — nicht der Blocker (früh, vor der Verbindung)
- mDNS (5353): 3 Pakete, 1.240 Bytes — trivial

## Schlussfolgerung

1. **Die Hypothese „riesige unkomprimierte URF/PWG-Rasterdaten“ ist für diesen Test widerlegt:** Die gesamte übertragene Job-Datenmenge war ~1,4 KiB und wurde in 16 ms übertragen. Es gab **keine Megabyte-Übertragung** über Port 631.
2. **Die ~3 Minuten bestehen aus zwei Teilen:**
   - **130,8 s Stille:** Der erste `Get-Printer-Attributes`-Request (t=6.08) wurde vom Drucker nicht beantwortet; CUPS/Client wartete, retransmittierte und baute die Verbindung erst nach ~129 s ab. Danach funktionierte IPP sofort.
   - **~24,6 s Polling:** Nach `Send-Document` (t=136.98) pollte CUPS `Get-Job-Attributes`/`Get-Printer-Attributes`, bis der Job abgeschlossen war.
3. Folgerung (superseded): Ein Raw-Port-9100-Filter (DDST/JBIG1) wurde in Phase 3 versucht und verworfen. Die finale Lösung ist `fastipp`: ein direkter IPP `Print-Job` ohne `Get-Printer-Attributes` und ohne Polling — das umgeht **beide** IPP-Schleifen. Die Verzögerung ist ein IPP-/Firmware-Verhalten, kein Raster-Problem. (Ursache des ersten Hangs — Wake-up/Firmware — ist aus dem Capture nicht bewiesen, nur das Symptom ist belegt.) Live verifiziert 2026-12-25 (Jobs 57/59: Text und Bild korrekt, Passthrough ohne Pixel-Inversion).
