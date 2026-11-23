// SPDX-License-Identifier: MIT
// cc -Wall -Wextra -Werror generate_jbig2_three_patterns_mmr.c -ltiff -o /tmp/issue882-three-patterns
// /tmp/issue882-three-patterns PREFIX
// Writes PREFIX.patterns.mmr, PREFIX.high.mmr, PREFIX.low.mmr and
// PREFIX.invalid-low.mmr for the out-of-range pattern-index regression.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <tiffio.h>

static int encode(const char *prefix, const char *name, uint32_t width,
                  uint32_t height, const uint8_t *pixels) {
    char tif_path[4096], mmr_path[4096];
    if (snprintf(tif_path, sizeof(tif_path), "%s.%s.tif", prefix, name) >= (int)sizeof(tif_path) ||
        snprintf(mmr_path, sizeof(mmr_path), "%s.%s.mmr", prefix, name) >= (int)sizeof(mmr_path)) {
        return 1;
    }
    TIFF *tif = TIFFOpen(tif_path, "w");
    if (!tif) return 2;
    TIFFSetField(tif, TIFFTAG_IMAGEWIDTH, width);
    TIFFSetField(tif, TIFFTAG_IMAGELENGTH, height);
    TIFFSetField(tif, TIFFTAG_BITSPERSAMPLE, 1);
    TIFFSetField(tif, TIFFTAG_SAMPLESPERPIXEL, 1);
    TIFFSetField(tif, TIFFTAG_ROWSPERSTRIP, height);
    TIFFSetField(tif, TIFFTAG_PHOTOMETRIC, PHOTOMETRIC_MINISWHITE);
    TIFFSetField(tif, TIFFTAG_FILLORDER, FILLORDER_MSB2LSB);
    TIFFSetField(tif, TIFFTAG_COMPRESSION, COMPRESSION_CCITTFAX4);
    tmsize_t raw_size = (tmsize_t)((width + 7) / 8 * height);
    if (TIFFWriteEncodedStrip(tif, 0, (void *)pixels, raw_size) < 0) {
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
    uint8_t *encoded = malloc((size_t)size);
    if (!encoded) {
        TIFFClose(tif);
        return 6;
    }
    if (TIFFReadRawStrip(tif, 0, encoded, size) != size) {
        free(encoded);
        TIFFClose(tif);
        return 7;
    }
    TIFFClose(tif);
    FILE *out = fopen(mmr_path, "wb");
    if (!out || fwrite(encoded, 1, (size_t)size, out) != (size_t)size) {
        if (out) fclose(out);
        free(encoded);
        return 8;
    }
    fclose(out);
    free(encoded);
    return 0;
}

int main(int argc, char **argv) {
    if (argc != 2) return 1;
    // Three 2x3 patterns: white, black, and alternating diagonal.
    const uint8_t patterns[3] = {0x38, 0x34, 0x38};
    // Gray-code planes for the grid indices [2, 0, 1]. The high plane is
    // [1,0,0]; the coded low plane is [1,0,1], so XOR yields [0,0,1].
    const uint8_t high[1] = {0x80}, low[1] = {0xa0}, invalid_low[1] = {0x20};
    int result = encode(argv[1], "patterns", 6, 3, patterns);
    if (result) return result;
    result = encode(argv[1], "high", 3, 1, high);
    if (result) return result;
    result = encode(argv[1], "low", 3, 1, low);
    if (result) return result;
    return encode(argv[1], "invalid-low", 3, 1, invalid_low);
}
