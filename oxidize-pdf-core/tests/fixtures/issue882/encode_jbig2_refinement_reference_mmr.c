/* Encode a 12x12 packed bitmap as a raw Group 4 strip for a JBIG2 MMR region.
 *
 * cc -Wall -Wextra -Werror encode_jbig2_refinement_reference_mmr.c -ltiff -o encoder
 * encoder INPUT.bin OUTPUT.mmr
 *
 * INPUT.bin has 12 rows of two bytes, MSB first, with low four padding bits
 * clear. A set bit is black (TIFF PHOTOMETRIC_MINISWHITE).
 */

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <tiffio.h>

int main(int argc, char **argv) {
    uint8_t bitmap[24];
    if (argc != 3) return 1;
    FILE *in = fopen(argv[1], "rb");
    if (!in) return 2;
    int valid = fread(bitmap, 1, sizeof(bitmap), in) == sizeof(bitmap)
        && fgetc(in) == EOF;
    if (fclose(in) != 0 || !valid) return 3;
    for (unsigned row = 0; row < 12; ++row) {
        if (bitmap[row * 2 + 1] & 0x0f) return 4;
    }

    TIFF *tif = TIFFOpen(argv[2], "w");
    if (!tif) return 5;
    TIFFSetField(tif, TIFFTAG_IMAGEWIDTH, (uint32_t)12);
    TIFFSetField(tif, TIFFTAG_IMAGELENGTH, (uint32_t)12);
    TIFFSetField(tif, TIFFTAG_BITSPERSAMPLE, 1);
    TIFFSetField(tif, TIFFTAG_SAMPLESPERPIXEL, 1);
    TIFFSetField(tif, TIFFTAG_ROWSPERSTRIP, (uint32_t)12);
    TIFFSetField(tif, TIFFTAG_PHOTOMETRIC, PHOTOMETRIC_MINISWHITE);
    TIFFSetField(tif, TIFFTAG_COMPRESSION, COMPRESSION_CCITTFAX4);
    TIFFSetField(tif, TIFFTAG_FILLORDER, FILLORDER_MSB2LSB);
    if (TIFFWriteEncodedStrip(tif, 0, bitmap, sizeof(bitmap)) <= 0) {
        TIFFClose(tif);
        return 6;
    }
    TIFFClose(tif);

    tif = TIFFOpen(argv[2], "r");
    if (!tif) return 7;
    uint8_t decoded[24];
    if (TIFFReadEncodedStrip(tif, 0, decoded, sizeof(decoded)) != sizeof(decoded)) {
        TIFFClose(tif);
        return 8;
    }
    for (unsigned row = 0; row < 12; ++row) {
        for (unsigned col = 0; col < 12; ++col) {
            unsigned index = row * 2 + col / 8;
            unsigned mask = 0x80u >> (col % 8);
            if ((decoded[index] & mask) != (bitmap[index] & mask)) {
                TIFFClose(tif);
                return 9;
            }
        }
    }
    tmsize_t size = TIFFRawStripSize(tif, 0);
    if (size <= 0) {
        TIFFClose(tif);
        return 10;
    }
    uint8_t *compressed = malloc((size_t)size);
    if (!compressed) {
        TIFFClose(tif);
        return 11;
    }
    if (TIFFReadRawStrip(tif, 0, compressed, size) != size) {
        free(compressed);
        TIFFClose(tif);
        return 12;
    }
    TIFFClose(tif);
    FILE *out = fopen(argv[2], "wb");
    if (!out) {
        free(compressed);
        return 13;
    }
    int ok = fwrite(compressed, 1, (size_t)size, out) == (size_t)size;
    free(compressed);
    return fclose(out) == 0 && ok ? 0 : 14;
}
