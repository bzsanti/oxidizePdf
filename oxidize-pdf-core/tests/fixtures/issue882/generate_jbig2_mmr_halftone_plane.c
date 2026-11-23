/* Encode one or two one-byte bitmap rows as a raw Group 4 strip.
 *
 * cc -Wall -Wextra -Werror generate_jbig2_mmr_halftone_plane.c -ltiff -o /tmp/issue882-mmr-plane
 * /tmp/issue882-mmr-plane /tmp/issue882-mmr-plane.mmr
 * /tmp/issue882-mmr-plane /tmp/issue882-mmr-zero.mmr 2 00
 * /tmp/issue882-mmr-plane /tmp/issue882-mmr-patterns.mmr 4 10
 * /tmp/issue882-mmr-plane /tmp/issue882-mmr-grid-2x2.mmr 2 40 80
 * /tmp/issue882-mmr-plane /tmp/issue882-mmr-grid-3x2.mmr 3 a0 40
 * /tmp/issue882-mmr-plane /tmp/issue882-mmr-grid-3x2-low.mmr 3 20 00
 *
 * The default 2x1 row is white/black (0x40). Width and row byte may be
 * supplied for other bitmaps; a second row byte adds a second row.
 */

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <tiffio.h>

static int parse_row(const char *text, unsigned long width, uint8_t *row) {
    char *end;
    unsigned long value = strtoul(text, &end, 16);
    if (*end || value > 255 || (value & ((1u << (8 - width)) - 1u))) return 0;
    *row = (uint8_t)value;
    return 1;
}

int main(int argc, char **argv) {
    if (argc != 2 && argc != 4 && argc != 5) {
        fprintf(stderr, "usage: %s OUTPUT.mmr [WIDTH ROW_HEX [ROW_HEX]]\n", argv[0]);
        return 1;
    }

    unsigned long width = 2;
    uint32_t height = argc == 5 ? 2 : 1;
    uint8_t bitmap[2] = {0x40, 0}; /* white, then black; MSB first */
    if (argc >= 4) {
        char *end;
        width = strtoul(argv[2], &end, 10);
        if (*end || width == 0 || width > 8) return 1;
        if (!parse_row(argv[3], width, &bitmap[0])) return 1;
        if (argc == 5 && !parse_row(argv[4], width, &bitmap[1])) return 1;
    }
    TIFF *tif = TIFFOpen(argv[1], "w");
    if (!tif) return 2;
    TIFFSetField(tif, TIFFTAG_IMAGEWIDTH, (uint32_t)width);
    TIFFSetField(tif, TIFFTAG_IMAGELENGTH, height);
    TIFFSetField(tif, TIFFTAG_BITSPERSAMPLE, 1);
    TIFFSetField(tif, TIFFTAG_SAMPLESPERPIXEL, 1);
    TIFFSetField(tif, TIFFTAG_ROWSPERSTRIP, height);
    TIFFSetField(tif, TIFFTAG_PHOTOMETRIC, PHOTOMETRIC_MINISWHITE);
    TIFFSetField(tif, TIFFTAG_COMPRESSION, COMPRESSION_CCITTFAX4);
    TIFFSetField(tif, TIFFTAG_FILLORDER, FILLORDER_MSB2LSB);
    if (TIFFWriteEncodedStrip(tif, 0, (void *)bitmap, height) <= 0) {
        TIFFClose(tif);
        return 3;
    }
    TIFFClose(tif);

    tif = TIFFOpen(argv[1], "r");
    if (!tif) return 4;
    tmsize_t size = TIFFRawStripSize(tif, 0);
    if (size <= 0) {
        TIFFClose(tif);
        return 5;
    }
    uint8_t *compressed = malloc((size_t)size);
    if (!compressed) {
        TIFFClose(tif);
        return 6;
    }
    if (TIFFReadRawStrip(tif, 0, compressed, size) != size) {
        free(compressed);
        TIFFClose(tif);
        return 7;
    }
    TIFFClose(tif);

    FILE *out = fopen(argv[1], "wb");
    if (!out || fwrite(compressed, 1, (size_t)size, out) != (size_t)size) {
        free(compressed);
        if (out) fclose(out);
        return 8;
    }
    free(compressed);
    return fclose(out) == 0 ? 0 : 9;
}
