// SPDX-License-Identifier: MIT
// Rebuild with: cc generate_ccitt_run_table_libtiff.c -ltiff -o /tmp/issue882_run_table
// Then run /tmp/issue882_run_table > ccitt-run-table-libtiff.txt.
// libtiff 4.5.1, Group 3 1D, MINISWHITE, MSB-first, one row per strip.
#include <tiffio.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(void) {
  const uint32_t width = 2561;
  const uint32_t stride = (width + 7) / 8;
  uint8_t *row = calloc(stride, 1);
  if (!row) return 1;
  for (int black_run = 0; black_run < 2; ++black_run) {
    for (uint32_t length = 1; length <= 2560;
         length = length < 63 ? length + 1 : (length == 63 ? 64 : length + 64)) {
      for (uint32_t x = 0; x < width; ++x) {
        const int black = black_run ? x < length : x >= length;
        if (black) row[x / 8] |= (uint8_t)(0x80u >> (x % 8));
        else row[x / 8] &= (uint8_t)~(0x80u >> (x % 8));
      }
      const char *path = "/tmp/issue882-run-table.tif";
      TIFF *tiff = TIFFOpen(path, "w");
      if (!tiff) return 2;
      TIFFSetField(tiff, TIFFTAG_IMAGEWIDTH, width);
      TIFFSetField(tiff, TIFFTAG_IMAGELENGTH, 1);
      TIFFSetField(tiff, TIFFTAG_BITSPERSAMPLE, 1);
      TIFFSetField(tiff, TIFFTAG_SAMPLESPERPIXEL, 1);
      TIFFSetField(tiff, TIFFTAG_ROWSPERSTRIP, 1);
      TIFFSetField(tiff, TIFFTAG_PHOTOMETRIC, PHOTOMETRIC_MINISWHITE);
      TIFFSetField(tiff, TIFFTAG_FILLORDER, FILLORDER_MSB2LSB);
      TIFFSetField(tiff, TIFFTAG_COMPRESSION, COMPRESSION_CCITTFAX3);
      TIFFSetField(tiff, TIFFTAG_GROUP3OPTIONS, 0);
      if (TIFFWriteEncodedStrip(tiff, 0, row, stride) < 0) return 3;
      TIFFClose(tiff);
      tiff = TIFFOpen(path, "r");
      if (!tiff) return 4;
      tmsize_t encoded_length = TIFFRawStripSize(tiff, 0);
      uint8_t *encoded = malloc((size_t)encoded_length);
      if (!encoded) return 5;
      if (TIFFReadRawStrip(tiff, 0, encoded, encoded_length) != encoded_length) return 6;
      printf("black_run=%d length=%u encoded=", black_run, length);
      for (tmsize_t i = 0; i < encoded_length; ++i) printf("%02x", encoded[i]);
      printf("\n");
      free(encoded);
      TIFFClose(tiff);
    }
  }
  free(row);
  return 0;
}
