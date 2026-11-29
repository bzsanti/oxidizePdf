/* Encode the 6x1 collective bitmap 10|0100 with libtiff Group 4.
 *
 * cc generate_jbig2_symbol_pair_mmr.c -ltiff -o /tmp/issue882-symbol-encode
 * /tmp/issue882-symbol-encode PREFIX
 *
 * Writes PREFIX.collective.bin, PREFIX.tif and PREFIX.mmr. The raw strip is
 * the JBIG2 MMR payload, independent of the project decoder.
 */

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <tiffio.h>

int main(int argc, char **argv) {
    if (argc != 2) {
        fprintf(stderr, "usage: %s PREFIX\n", argv[0]);
        return 1;
    }
    uint8_t bitmap = 0x90;
    char path[4096];
    if (snprintf(path, sizeof(path), "%s.collective.bin", argv[1]) >= (int)sizeof(path)) return 2;
    FILE *raw = fopen(path, "wb");
    if (!raw || fwrite(&bitmap, 1, 1, raw) != 1) return 3;
    fclose(raw);

    if (snprintf(path, sizeof(path), "%s.tif", argv[1]) >= (int)sizeof(path)) return 4;
    TIFF *tif = TIFFOpen(path, "w");
    if (!tif) return 5;
    TIFFSetField(tif, TIFFTAG_IMAGEWIDTH, 6);
    TIFFSetField(tif, TIFFTAG_IMAGELENGTH, 1);
    TIFFSetField(tif, TIFFTAG_BITSPERSAMPLE, 1);
    TIFFSetField(tif, TIFFTAG_SAMPLESPERPIXEL, 1);
    TIFFSetField(tif, TIFFTAG_ROWSPERSTRIP, 1);
    TIFFSetField(tif, TIFFTAG_PHOTOMETRIC, PHOTOMETRIC_MINISWHITE);
    TIFFSetField(tif, TIFFTAG_COMPRESSION, COMPRESSION_CCITTFAX4);
    TIFFSetField(tif, TIFFTAG_FILLORDER, FILLORDER_MSB2LSB);
    if (TIFFWriteEncodedStrip(tif, 0, &bitmap, 1) <= 0) return 6;
    TIFFClose(tif);

    tif = TIFFOpen(path, "r");
    if (!tif) return 7;
    tmsize_t size = TIFFRawStripSize(tif, 0);
    if (size <= 0) return 8;
    uint8_t *compressed = malloc((size_t)size);
    if (!compressed) return 9;
    if (TIFFReadRawStrip(tif, 0, compressed, size) != size) return 10;
    TIFFClose(tif);
    if (snprintf(path, sizeof(path), "%s.mmr", argv[1]) >= (int)sizeof(path)) return 11;
    FILE *out = fopen(path, "wb");
    if (!out || fwrite(compressed, 1, (size_t)size, out) != (size_t)size) return 12;
    fclose(out);
    free(compressed);
    return 0;
}
