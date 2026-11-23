/* Generate and verify a Group 3 1D long-run strip with libtiff 4.5.1.
 * cc -Wall -Wextra -Werror generate_ccitt_g3_long_runs.c -o /tmp/g3 -ltiff
 * /tmp/g3 /tmp/g3-long-runs.tiff
 * Output is the raw strip in hex; the TIFF stays at the chosen path.
 * This generator is original code for the #882 test corpus.
 */
#include <stdio.h>
#include <string.h>
#include <tiffio.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    TIFF *tif = TIFFOpen(argv[1], "w");
    if (!tif) return 2;
    TIFFSetField(tif, TIFFTAG_IMAGEWIDTH, 1728);
    TIFFSetField(tif, TIFFTAG_IMAGELENGTH, 3);
    TIFFSetField(tif, TIFFTAG_BITSPERSAMPLE, 1);
    TIFFSetField(tif, TIFFTAG_SAMPLESPERPIXEL, 1);
    TIFFSetField(tif, TIFFTAG_ROWSPERSTRIP, 3);
    TIFFSetField(tif, TIFFTAG_COMPRESSION, COMPRESSION_CCITTFAX3);
    TIFFSetField(tif, TIFFTAG_GROUP3OPTIONS, 0);
    TIFFSetField(tif, TIFFTAG_PHOTOMETRIC, PHOTOMETRIC_MINISWHITE);
    TIFFSetField(tif, TIFFTAG_FILLORDER, FILLORDER_MSB2LSB);
    unsigned char row[216];
    memset(row, 0, sizeof(row));
    if (TIFFWriteScanline(tif, row, 0, 0) < 0) return 3;
    memset(row, 255, sizeof(row));
    if (TIFFWriteScanline(tif, row, 1, 0) < 0) return 3;
    memset(row, 0, sizeof(row));
    memset(row + 100, 255, 100);
    if (TIFFWriteScanline(tif, row, 2, 0) < 0) return 3;
    TIFFClose(tif);
    tif = TIFFOpen(argv[1], "r");
    if (!tif) return 4;
    for (uint32_t y = 0; y < 3; y++) {
        if (TIFFReadScanline(tif, row, y, 0) < 0) return 7;
        for (size_t x = 0; x < sizeof(row); x++) {
            unsigned char expected = y == 1 || (y == 2 && x >= 100 && x < 200) ? 255 : 0;
            if (row[x] != expected) return 8;
        }
    }
    tmsize_t size = TIFFRawStripSize(tif, 0);
    unsigned char raw[4096];
    if (size < 0 || size > (tmsize_t)sizeof(raw)) return 5;
    if (TIFFReadRawStrip(tif, 0, raw, size) != size) return 6;
    for (tmsize_t i = 0; i < size; i++) printf("%02x", raw[i]);
    printf("\n");
    TIFFClose(tif);
    return 0;
}
