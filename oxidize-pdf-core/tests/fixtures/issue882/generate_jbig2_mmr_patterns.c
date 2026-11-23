/* Generate the 64x4 collective bitmap for 16 distinct 4x4 JBIG2 patterns.
 *
 * cc generate_jbig2_mmr_patterns.c -ltiff -o /tmp/issue882-pattern-encode
 * /tmp/issue882-pattern-encode /tmp/issue882-pattern
 *
 * Writes PREFIX.collective.bin (32 bytes), PREFIX.tif and PREFIX.mmr.
 * The TIFF Group 4 strip is the raw MMR payload used by the JBIG2 fixture.
 */

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <tiffio.h>

static int path_with_suffix(char *buffer, size_t size, const char *prefix, const char *suffix) {
    int written = snprintf(buffer, size, "%s%s", prefix, suffix);
    return written > 0 && (size_t)written < size;
}

int main(int argc, char **argv) {
    if (argc != 2) {
        fprintf(stderr, "usage: %s PREFIX\n", argv[0]);
        return 1;
    }

    uint8_t bitmap[32] = {0};
    for (int y = 0; y < 4; ++y) {
        for (int x = 0; x < 64; ++x) {
            int pattern = x / 4;
            int local_x = x % 4;
            if ((pattern >> ((local_x + y) % 4)) & 1) {
                bitmap[y * 8 + x / 8] |= (uint8_t)(0x80u >> (x % 8));
            }
        }
    }

    char path[4096];
    if (!path_with_suffix(path, sizeof(path), argv[1], ".collective.bin")) return 2;
    FILE *raw = fopen(path, "wb");
    if (!raw || fwrite(bitmap, 1, sizeof(bitmap), raw) != sizeof(bitmap)) return 3;
    fclose(raw);

    if (!path_with_suffix(path, sizeof(path), argv[1], ".tif")) return 4;
    TIFF *tif = TIFFOpen(path, "w");
    if (!tif) return 5;
    TIFFSetField(tif, TIFFTAG_IMAGEWIDTH, 64);
    TIFFSetField(tif, TIFFTAG_IMAGELENGTH, 4);
    TIFFSetField(tif, TIFFTAG_BITSPERSAMPLE, 1);
    TIFFSetField(tif, TIFFTAG_SAMPLESPERPIXEL, 1);
    TIFFSetField(tif, TIFFTAG_ROWSPERSTRIP, 4);
    TIFFSetField(tif, TIFFTAG_PHOTOMETRIC, PHOTOMETRIC_MINISWHITE);
    TIFFSetField(tif, TIFFTAG_COMPRESSION, COMPRESSION_CCITTFAX4);
    TIFFSetField(tif, TIFFTAG_FILLORDER, FILLORDER_MSB2LSB);
    if (TIFFWriteEncodedStrip(tif, 0, bitmap, sizeof(bitmap)) <= 0) return 6;
    TIFFClose(tif);

    tif = TIFFOpen(path, "r");
    if (!tif) return 7;
    tmsize_t size = TIFFRawStripSize(tif, 0);
    if (size <= 0) return 8;
    uint8_t *compressed = malloc((size_t)size);
    if (!compressed) return 9;
    if (TIFFReadRawStrip(tif, 0, compressed, size) != size) return 10;
    TIFFClose(tif);

    if (!path_with_suffix(path, sizeof(path), argv[1], ".mmr")) return 11;
    FILE *out = fopen(path, "wb");
    if (!out || fwrite(compressed, 1, (size_t)size, out) != (size_t)size) return 12;
    fclose(out);
    free(compressed);
    return 0;
}
