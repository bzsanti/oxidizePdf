// SPDX-License-Identifier: MIT
// cc -Wall -Wextra -Werror generate_jbig2_pattern_matrix_planes.c -ltiff -o /tmp/issue882-pattern-planes
// /tmp/issue882-pattern-planes PREFIX
// Emits PREFIX-3.mmr through PREFIX-0.mmr. Each Group 4 strip is one 16x1
// Gray-code plane for the pattern indices 0..15, in descending bit order.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <tiffio.h>

static int encode(const char *prefix, int bit, const uint8_t row[2]) {
    char tif_path[4096], mmr_path[4096];
    if (snprintf(tif_path, sizeof(tif_path), "%s-%d.tif", prefix, bit) >= (int)sizeof(tif_path) ||
        snprintf(mmr_path, sizeof(mmr_path), "%s-%d.mmr", prefix, bit) >= (int)sizeof(mmr_path)) return 1;
    TIFF *tif = TIFFOpen(tif_path, "w");
    if (!tif) return 2;
    TIFFSetField(tif, TIFFTAG_IMAGEWIDTH, 16);
    TIFFSetField(tif, TIFFTAG_IMAGELENGTH, 1);
    TIFFSetField(tif, TIFFTAG_BITSPERSAMPLE, 1);
    TIFFSetField(tif, TIFFTAG_SAMPLESPERPIXEL, 1);
    TIFFSetField(tif, TIFFTAG_ROWSPERSTRIP, 1);
    TIFFSetField(tif, TIFFTAG_PHOTOMETRIC, PHOTOMETRIC_MINISWHITE);
    TIFFSetField(tif, TIFFTAG_FILLORDER, FILLORDER_MSB2LSB);
    TIFFSetField(tif, TIFFTAG_COMPRESSION, COMPRESSION_CCITTFAX4);
    if (TIFFWriteEncodedStrip(tif, 0, (void *)row, 2) != 2) {
        TIFFClose(tif);
        return 3;
    }
    TIFFClose(tif);
    tif = TIFFOpen(tif_path, "r");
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
    FILE *out = fopen(mmr_path, "wb");
    if (!out || fwrite(compressed, 1, (size_t)size, out) != (size_t)size) {
        if (out) fclose(out);
        free(compressed);
        return 8;
    }
    fclose(out);
    free(compressed);
    return 0;
}

int main(int argc, char **argv) {
    if (argc != 2) return 1;
    for (int bit = 3; bit >= 0; --bit) {
        uint8_t row[2] = {0, 0};
        for (int index = 0; index < 16; ++index) {
            int gray = index ^ (index >> 1);
            if ((gray >> bit) & 1) row[index / 8] |= (uint8_t)(0x80u >> (index % 8));
        }
        int result = encode(argv[1], bit, row);
        if (result) return result;
    }
    return 0;
}
