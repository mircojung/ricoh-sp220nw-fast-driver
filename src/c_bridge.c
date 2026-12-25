/*
 * C bridge for fastipp: convert CUPS raster (application/vnd.cups-raster)
 * to PWG raster (image/pwg-raster) using libcupsimage only.
 *
 * cupsRasterOpen(out_fd, CUPS_RASTER_WRITE_PWG) makes libcupsimage emit the
 * exact PWG-Raster format (RaS2 sync + "PwgRaster" format string +
 * PackBits-compressed rows) that the printer accepts — verified against our
 * own capture (captures/cups_trace.pcap, stream 6).
 */
#include <cups/raster.h>
#include <stdlib.h>

/* Convert raster on in_fd to PWG raster on out_fd.
 * Returns 0 on success, nonzero error code on failure. */
int raster_to_pwg(int in_fd, int out_fd) {
    cups_raster_t *in = cupsRasterOpen(in_fd, CUPS_RASTER_READ);
    cups_raster_t *out = NULL;
    cups_page_header2_t hdr;
    unsigned char *pixels = NULL;
    int rc = 0;

    if (!in) return 1;
    out = cupsRasterOpen(out_fd, CUPS_RASTER_WRITE_PWG);
    if (!out) {
        cupsRasterClose(in);
        return 2;
    }

    for (;;) {
        unsigned got = cupsRasterReadHeader2(in, &hdr);
        if (got == 0) break;               /* EOF */
        if (got != 1) { rc = 3; break; }   /* read error */
        if (hdr.cupsWidth == 0 || hdr.cupsHeight == 0) continue;

        size_t row = (size_t)hdr.cupsBytesPerLine;
        size_t total = row * (size_t)hdr.cupsHeight;
        free(pixels);
        pixels = (unsigned char *)malloc(total);
        if (!pixels) { rc = 4; break; }
        if (cupsRasterReadPixels(in, pixels, (unsigned)total) != (unsigned)total) {
            rc = 5;
            break;
        }
        /* DeviceK (cs==3) is inverted relative to what the printer expects:
         * live jobs 73/96 (Firefox options, ColorModel=Gray -> cs==3)
         * printed white-on-black, while cs==18 (SW) jobs printed correctly.
         * Invert only cs==3 pixels: 8-bit as 255-v, 1-bit as bitwise NOT.
         * Other colorspaces pass through unchanged (jobs 57/59, real image). */
        if (hdr.cupsColorSpace == 3) {
            if (hdr.cupsBitsPerColor == 1) {
                for (size_t i = 0; i < total; i++) pixels[i] = (unsigned char)~pixels[i];
            } else {
                for (size_t i = 0; i < total; i++) pixels[i] = (unsigned char)(255 - pixels[i]);
            }
        }
        if (cupsRasterWriteHeader2(out, &hdr) == 0) { rc = 6; break; }
        if (cupsRasterWritePixels(out, pixels, (unsigned)total) != (unsigned)total) {
            rc = 7;
            break;
        }
    }

    free(pixels);
    cupsRasterClose(in);
    cupsRasterClose(out);
    return rc;
}
