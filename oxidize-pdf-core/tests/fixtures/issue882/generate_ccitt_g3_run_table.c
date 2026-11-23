/* Generate an independent Group 3 1D run-length corpus with libtiff 4.5.1.
 * cc -Wall -Wextra -Werror generate_ccitt_g3_run_table.c -o /tmp/g3-runs -ltiff
 * /tmp/g3-runs /tmp/g3-runs.tiff /tmp/g3-runs.bin
 * The TIFF and raw strip are generated locally; the committed strip is ours.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <tiffio.h>

enum { WIDTH = 2560, ROW_BYTES = WIDTH / 8, ROWS = 64 + 39 + 64 };

static unsigned white_run(unsigned y) {
    if (y < 64) return y;
    if (y < 103) return (y - 63) * 64;
    return WIDTH - 63 + (y - 103);
}

static void make_row(unsigned char row[ROW_BYTES], unsigned white) {
    memset(row, 255, ROW_BYTES);
    for (unsigned x = 0; x < white; x++) row[x / 8] &= (unsigned char)~(1u << (7 - x % 8));
}

int main(int argc, char **argv) {
    if (argc != 3) return 2;
    TIFF *tif = TIFFOpen(argv[1], "w");
    if (!tif) return 3;
    TIFFSetField(tif, TIFFTAG_IMAGEWIDTH, WIDTH);
    TIFFSetField(tif, TIFFTAG_IMAGELENGTH, ROWS);
    TIFFSetField(tif, TIFFTAG_BITSPERSAMPLE, 1);
    TIFFSetField(tif, TIFFTAG_SAMPLESPERPIXEL, 1);
    TIFFSetField(tif, TIFFTAG_ROWSPERSTRIP, ROWS);
    TIFFSetField(tif, TIFFTAG_COMPRESSION, COMPRESSION_CCITTFAX3);
    TIFFSetField(tif, TIFFTAG_GROUP3OPTIONS, 0);
    TIFFSetField(tif, TIFFTAG_PHOTOMETRIC, PHOTOMETRIC_MINISWHITE);
    TIFFSetField(tif, TIFFTAG_FILLORDER, FILLORDER_MSB2LSB);
    unsigned char row[ROW_BYTES];
    for (unsigned y = 0; y < ROWS; y++) {
        make_row(row, white_run(y));
        if (TIFFWriteScanline(tif, row, y, 0) < 0) return 4;
    }
    TIFFClose(tif);

    tif = TIFFOpen(argv[1], "r");
    if (!tif) return 5;
    unsigned char expected[ROW_BYTES];
    for (unsigned y = 0; y < ROWS; y++) {
        make_row(expected, white_run(y));
        if (TIFFReadScanline(tif, row, y, 0) < 0 || memcmp(row, expected, ROW_BYTES)) return 6;
    }
    tmsize_t length = TIFFRawStripSize(tif, 0);
    if (length <= 0 || length > 4096) return 7;
    unsigned char strip[4096];
    if (TIFFReadRawStrip(tif, 0, strip, length) != length) return 8;
    FILE *out = fopen(argv[2], "wb");
    if (!out) return 9;
    if (fwrite(strip, 1, (size_t)length, out) != (size_t)length) return 10;
    if (fclose(out)) return 11;
    TIFFClose(tif);
    printf("%zu\n", (size_t)length);
    return 0;
}
