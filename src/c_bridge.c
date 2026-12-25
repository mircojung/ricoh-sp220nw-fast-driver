#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <cups/raster.h>
#include <jbig.h>

/* CUPS raster stream state (fd 0 = stdin, or a file fd opened by Rust). */
static cups_raster_t *raster = NULL;

/* Returns 1 = page loaded, 0 = EOF, -1 = error.
 * Header semantics (verified locally against /usr/include/cups/raster.h):
 * cupsRasterReadHeader2 returns 1 on success, 0 on EOF; cupsRasterReadPixels
 * returns the number of bytes read. */
int raster_next_page(int fd, unsigned long *width, unsigned long *height,
                    unsigned long *bytes_per_line, unsigned *bits_per_pixel,
                    unsigned *num_colors, unsigned char **pixels_out)
{
    if (raster == NULL) {
        raster = cupsRasterOpen(fd, CUPS_RASTER_READ);
        if (raster == NULL)
            return -1;
    }
    cups_page_header2_t h;
    memset(&h, 0, sizeof(h));
    if (cupsRasterReadHeader2(raster, &h) != 1)
        return 0; /* EOF */
    if (h.cupsWidth == 0 || h.cupsHeight == 0 || h.cupsBytesPerLine == 0)
        return -1;
    size_t total = (size_t)h.cupsBytesPerLine * h.cupsHeight;
    unsigned char *buf = malloc(total);
    if (!buf)
        return -1;
    if (cupsRasterReadPixels(raster, buf, (unsigned)total) != total) {
        free(buf);
        return -1;
    }
    *width = h.cupsWidth;
    *height = h.cupsHeight;
    *bytes_per_line = h.cupsBytesPerLine;
    *bits_per_pixel = h.cupsBitsPerPixel;
    *num_colors = h.cupsNumColors;
    *pixels_out = buf;
    return 1;
}

void raster_close(void)
{
    if (raster) {
        cupsRasterClose(raster);
        raster = NULL;
    }
}

struct jbig_acc { unsigned char *buf; size_t len, cap; int err; };

static void jbig_data_out(unsigned char *start, size_t len, void *file)
{
    struct jbig_acc *acc = file;
    if (acc->len + len > acc->cap) {
        size_t nc = acc->cap ? acc->cap * 2 : 4096;
        while (nc < acc->len + len)
            nc *= 2;
        unsigned char *nb = realloc(acc->buf, nc);
        if (!nb) { acc->err = 1; return; }
        acc->buf = nb; acc->cap = nc;
    }
    memcpy(acc->buf + acc->len, start, len);
    acc->len += len;
}

/* Encode one page. Input pixels are CUPS raster rows (bytes_per_line * height).
 * Supports 1-bit (bit-packed, MSB first, 1=black) and 8-bit gray (threshold
 * <128 -> black). Returns 0 on success. */
int encode_jbig_page(const unsigned char *pixels, unsigned long width,
                     unsigned long height, unsigned long bytes_per_line,
                     unsigned bits_per_pixel, unsigned num_colors,
                     unsigned char **out, size_t *out_len,
                     unsigned long *dotcount)
{
    if (bits_per_pixel != 1 && bits_per_pixel != 8)
        return -1;
    if (bits_per_pixel == 8 && num_colors != 1)
        return -1;
    unsigned long row_bytes = (width + 7) / 8;
    unsigned char *tight = malloc((size_t)row_bytes * height);
    if (!tight)
        return -1;
    unsigned long dots = 0;
    for (unsigned long y = 0; y < height; y++) {
        unsigned char *dst = tight + (size_t)y * row_bytes;
        memset(dst, 0, row_bytes);
        if (bits_per_pixel == 1) {
            memcpy(dst, pixels + (size_t)y * bytes_per_line, row_bytes);
        } else {
            for (unsigned long x = 0; x < width; x++) {
                if (pixels[(size_t)y * bytes_per_line + x] >= 128)
                    dst[x / 8] |= (unsigned char)(0x80 >> (x % 8));
            }
        }
        for (unsigned long i = 0; i < row_bytes; i++)
            dots += __builtin_popcount(dst[i]);
    }
    unsigned char *planes[1];
    planes[0] = tight;
    struct jbig_acc acc = { NULL, 0, 0, 0 };
    struct jbg_enc_state enc;
    jbg_enc_init(&enc, width, height, 1, planes, jbig_data_out, &acc);
    jbg_enc_lrange(&enc, 0, 0);
    jbg_enc_options(&enc, JBG_ILEAVE | JBG_SMID,
                    JBG_TPDON | JBG_TPBON | JBG_DPON, 128, 0, 0);
    jbg_enc_out(&enc);
    jbg_enc_free(&enc);
    free(tight);
    if (acc.err || acc.len == 0) {
        free(acc.buf);
        return -1;
    }
    *out = acc.buf;
    *out_len = acc.len;
    *dotcount = dots;
    return 0;
}
