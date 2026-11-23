// SPDX-License-Identifier: MIT
// Independent Group 3 row probe for issue #882.
// Build: cc probe_ccitt_recovery_libtiff.c -ltiff -o /tmp/issue882_recovery_probe
// Run: /tmp/issue882_recovery_probe
// libtiff reports the damaged second line but still decodes the third line.
#include <tiffio.h>
#include <stdio.h>
#include <stdint.h>

int main(void) {
  const uint8_t strips[2][8] = {
      {0x00, 0x13, 0x51, 0x40, 0x06, 0x60, 0x03, 0x30},
      {0x00, 0x13, 0x51, 0x40, 0x07, 0xfc, 0x00, 0x66},
  };
  for (int variant = 0; variant < 2; ++variant) {
    TIFF *file = TIFFOpen("/tmp/issue882_recovery_probe.tif", "w");
    if (!file) return 1;
    TIFFSetField(file, TIFFTAG_IMAGEWIDTH, 8);
    TIFFSetField(file, TIFFTAG_IMAGELENGTH, 3);
    TIFFSetField(file, TIFFTAG_BITSPERSAMPLE, 1);
    TIFFSetField(file, TIFFTAG_SAMPLESPERPIXEL, 1);
    TIFFSetField(file, TIFFTAG_ROWSPERSTRIP, 3);
    TIFFSetField(file, TIFFTAG_PHOTOMETRIC, PHOTOMETRIC_MINISWHITE);
    TIFFSetField(file, TIFFTAG_FILLORDER, FILLORDER_MSB2LSB);
    TIFFSetField(file, TIFFTAG_COMPRESSION, COMPRESSION_CCITTFAX3);
    TIFFSetField(file, TIFFTAG_GROUP3OPTIONS, 0);
    if (TIFFWriteRawStrip(file, 0, (void *)strips[variant], 8) < 0) return 2;
    TIFFClose(file);
    file = TIFFOpen("/tmp/issue882_recovery_probe.tif", "r");
    if (!file) return 3;
    for (int row = 0; row < 3; ++row) {
      uint8_t pixels = 0;
      int result = TIFFReadScanline(file, &pixels, row, 0);
      printf("variant=%d row=%d result=%d pixels=%02x\n", variant, row, result, pixels);
    }
    TIFFClose(file);
  }
  return 0;
}
