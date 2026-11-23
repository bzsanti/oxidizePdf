// SPDX-License-Identifier: MIT
// Rebuild with: cc generate_ccitt_group3_libtiff.c -ltiff -o /tmp/issue882_ccitt
// Then run /tmp/issue882_ccitt > ccitt-group3-libtiff.txt.
// Generated against libtiff 4.5.1. Source pixels use TIFF MINISWHITE and
// MSB-first fill order; the text fixture stores the raw compressed strip.
#include <tiffio.h>
#include <stdio.h>
#include <stdint.h>
#include <string.h>
#include <stdlib.h>

int main(void) {
  const uint32_t widths[] = {1, 2, 3, 5, 7, 8, 9, 16, 17, 20, 24, 31, 32, 33, 48, 63,
                             64, 65, 127, 128, 129, 255, 256, 257, 511, 1024, 1728,
                             1729, 2048, 4096};
  const uint32_t height = 12;
  // mode 0: Group 3 1D; mode 1: Group 3 mixed; mode 2: Group 4.
  for (int mode = 0; mode < 3; mode++) for (int align = 0; align < 2; align++) for (size_t wi = 0; wi < sizeof(widths) / sizeof(widths[0]); wi++) {
    if (mode == 2 && align) continue;
    uint32_t width = widths[wi], stride = (width + 7) / 8;
    uint8_t *raw = calloc(height * stride, 1); if (!raw) return 5;
    for (uint32_t y = 0; y < height; y++) for (uint32_t x = 0; x < width; x++) {
      int black = (y % 6 == 0) ? 0 : (y % 6 == 1) ? 1 : (y % 6 == 2) ? (x % 2 == 0) : (y % 6 == 3) ? (x >= width / 3 && x < width * 2 / 3) : (y % 6 == 4) ? (x == 0 || x + 1 == width) : ((x * 13 + y * 7) % 11 < 5);
      if (black) raw[y * stride + x / 8] |= (uint8_t)(0x80 >> (x % 8));
    }
    char path[100]; snprintf(path, sizeof(path), "/tmp/issue882-group3-%d-%d-%u.tif", mode, align, width);
    TIFF *t = TIFFOpen(path, "w"); if (!t) return 1;
    TIFFSetField(t, TIFFTAG_IMAGEWIDTH, width);
    TIFFSetField(t, TIFFTAG_IMAGELENGTH, height);
    TIFFSetField(t, TIFFTAG_BITSPERSAMPLE, 1);
    TIFFSetField(t, TIFFTAG_SAMPLESPERPIXEL, 1);
    TIFFSetField(t, TIFFTAG_ROWSPERSTRIP, height);
    TIFFSetField(t, TIFFTAG_PHOTOMETRIC, PHOTOMETRIC_MINISWHITE);
    TIFFSetField(t, TIFFTAG_FILLORDER, FILLORDER_MSB2LSB);
    TIFFSetField(t, TIFFTAG_COMPRESSION,
                 mode == 2 ? COMPRESSION_CCITTFAX4 : COMPRESSION_CCITTFAX3);
    if (mode != 2) TIFFSetField(t, TIFFTAG_GROUP3OPTIONS,
                 (mode ? GROUP3OPT_2DENCODING : 0) | (align ? GROUP3OPT_FILLBITS : 0));
    if (TIFFWriteEncodedStrip(t, 0, raw, height * stride) < 0) return 2;
    TIFFClose(t);
    t = TIFFOpen(path, "r"); if (!t) return 3;
    tmsize_t bytes = TIFFRawStripSize(t, 0); uint8_t *encoded = malloc(bytes);
    tmsize_t got = TIFFReadRawStrip(t, 0, encoded, bytes); if (got < 0) return 4;
    printf("mode=%d align=%d width=%u encoded=", mode, align, width);
    for (tmsize_t i = 0; i < got; i++) printf("%02x", encoded[i]);
    printf(" expected="); for (size_t i = 0; i < height * stride; i++) printf("%02x", raw[i]);
    printf("\n"); free(encoded); free(raw); TIFFClose(t);
  }
  return 0;
}
