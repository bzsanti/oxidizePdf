// SPDX-License-Identifier: MIT
// Rebuild with: cc generate_ccitt_group3_compound_libtiff.c -ltiff -o /tmp/issue882_compound
// Then run /tmp/issue882_compound > ccitt-group3-compound-libtiff.txt.
// libtiff 4.5.1, Group 3 1D, MINISWHITE, MSB-first, one row per strip.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <tiffio.h>

#define WIDTH 8193u
#define STRIDE ((WIDTH + 7u) / 8u)

static const uint16_t runs[][9] = {
    {3000, 3000, 2193},
    {0, 3000, 100, 5093},
    {64, 3000, 63, 5000, 66},
    {2561, 1, 2560, 1, 3070},
    {63, 64, 65, 128, 256, 512, 1024, 2048, 4033},
    {4096, 0, 4097},
};
static const unsigned counts[] = {3, 4, 5, 5, 9, 3};

int main(void) {
  const char *path = "/tmp/issue882-compound.tif";
  for (unsigned case_id = 0; case_id < sizeof(counts) / sizeof(counts[0]); ++case_id) {
    uint8_t raw[STRIDE] = {0};
    unsigned x = 0;
    for (unsigned run = 0; run < counts[case_id]; ++run) {
      for (unsigned i = 0; i < runs[case_id][run]; ++i, ++x) {
        if (run & 1u) raw[x / 8] |= (uint8_t)(0x80u >> (x % 8));
      }
    }
    if (x != WIDTH) return 1;
    TIFF *tiff = TIFFOpen(path, "w");
    if (!tiff) return 2;
    TIFFSetField(tiff, TIFFTAG_IMAGEWIDTH, WIDTH);
    TIFFSetField(tiff, TIFFTAG_IMAGELENGTH, 1);
    TIFFSetField(tiff, TIFFTAG_BITSPERSAMPLE, 1);
    TIFFSetField(tiff, TIFFTAG_SAMPLESPERPIXEL, 1);
    TIFFSetField(tiff, TIFFTAG_ROWSPERSTRIP, 1);
    TIFFSetField(tiff, TIFFTAG_PHOTOMETRIC, PHOTOMETRIC_MINISWHITE);
    TIFFSetField(tiff, TIFFTAG_FILLORDER, FILLORDER_MSB2LSB);
    TIFFSetField(tiff, TIFFTAG_COMPRESSION, COMPRESSION_CCITTFAX3);
    TIFFSetField(tiff, TIFFTAG_GROUP3OPTIONS, 0);
    if (TIFFWriteEncodedStrip(tiff, 0, raw, STRIDE) < 0) return 3;
    TIFFClose(tiff);

    tiff = TIFFOpen(path, "r");
    if (!tiff) return 4;
    uint8_t decoded[STRIDE];
    if (TIFFReadEncodedStrip(tiff, 0, decoded, STRIDE) != STRIDE ||
        memcmp(decoded, raw, STRIDE) != 0) return 5;
    tmsize_t size = TIFFRawStripSize(tiff, 0);
    uint8_t *encoded = malloc((size_t)size);
    if (!encoded) return 6;
    if (TIFFReadRawStrip(tiff, 0, encoded, size) != size) return 7;
    printf("runs=");
    for (unsigned i = 0; i < counts[case_id]; ++i)
      printf("%s%u", i ? "," : "", runs[case_id][i]);
    printf(" encoded=");
    for (tmsize_t i = 0; i < size; ++i) printf("%02x", encoded[i]);
    printf("\n");
    free(encoded);
    TIFFClose(tiff);
  }
  return 0;
}
