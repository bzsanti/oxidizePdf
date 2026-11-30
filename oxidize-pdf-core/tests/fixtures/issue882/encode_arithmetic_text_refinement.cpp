// Reproduce Annex H.1 text entropy with either refinement template, using the
// independent MQ encoder in the official ITU T.88 (2018) sample software.
// Usage: encode_arithmetic_text_refinement TEMPLATE [ATX1 ATY1 ATX2 ATY2
//        [RDW RDH RDX RDY]]
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include "ImageUtil.h"
#include "Jb2Common.h"
#include "Jb2_MQLapper.h"
#include "Jb2_T4T6Lapper.h"

static Image_s* image(const char* const* rows, int width, int height) {
    Image_s* result = ImageCreate(nullptr, width, height, 0, width, 0, height, CHAR);
    if (!result) return nullptr;
    auto* pixels = reinterpret_cast<uchar*>(result->data);
    for (int y = 0; y < height; ++y) {
        for (int x = 0; x < width; ++x) pixels[y * result->col1step + x] = rows[y][x] == '1';
    }
    return result;
}

static int pixel(const Image_s* bitmap, int x, int y) {
    if (x < 0 || y < 0 || x >= bitmap->tbx1 || y >= bitmap->tby1) return 0;
    return reinterpret_cast<const uchar*>(bitmap->data)[y * bitmap->col1step + x];
}

static StreamChain_s* template_zero(Image_s* reference, Image_s* refined,
                                    mqcodec_s* codec, StreamChain_s* stream,
                                    const int* at, int reference_dx, int reference_dy) {
    // ITU sample CX_RefEncode reads B2/B1/B0 from rD2_ instead of rD0_.
    // T.88 Figure 12 requires the reference row below the current row there.
    for (int y = 0; y < refined->tby1; ++y) {
        for (int x = 0; x < refined->tbx1; ++x) {
            int rx = x - reference_dx;
            int ry = y - reference_dy;
            int cx = 0;
            const int bits[] = {
                pixel(reference, rx + at[2], ry + at[3]),
                pixel(refined, x + at[0], y + at[1]),
                pixel(refined, x, y - 1),
                pixel(refined, x + 1, y - 1),
                pixel(refined, x - 1, y),
                pixel(reference, rx, ry - 1),
                pixel(reference, rx + 1, ry - 1),
                pixel(reference, rx - 1, ry),
                pixel(reference, rx, ry),
                pixel(reference, rx + 1, ry),
                pixel(reference, rx - 1, ry + 1),
                pixel(reference, rx, ry + 1),
                pixel(reference, rx + 1, ry + 1),
            };
            for (int bit : bits) cx = (cx << 1) | bit;
            stream = Enc_MQ(stream, codec, pixel(refined, x, y), cx, 0);
        }
    }
    return stream;
}

int main(int argc, char** argv) {
    if (argc != 2 && argc != 3 && argc != 6 && argc != 10) return 2;
    int tmpl = std::atoi(argv[1]);
    if (tmpl != 0 && tmpl != 1) return 2;
    int invalid = 0;
    if (argc == 3) {
        if (std::strcmp(argv[2], "invalid-id") == 0) invalid = 1;
        else if (std::strcmp(argv[2], "invalid-ri") == 0) invalid = 2;
        else return 2;
    }
    int at[4] = {-1, -1, -1, -1};
    if (argc >= 6) for (int i = 0; i < 4; ++i) at[i] = std::atoi(argv[i + 2]);
    int delta[4] = {-1, 2, 1, -2};
    if (argc == 10) for (int i = 0; i < 4; ++i) delta[i] = std::atoi(argv[i + 6]);
    const char* reference_rows[] = {"011110", "100001", "100000", "100000", "100001", "011110"};
    const char* refined_rows[] = {"11110", "10001", "10001", "10001", "11110", "10000", "10000", "10000"};
    const char* alternate_rows[] = {"1111100", "1000010", "1011010", "1000010", "1111100", "0010000"};
    int width = 6 + delta[0], height = 6 + delta[1];
    bool valid_bitmap = (width == 5 && height == 8) || (width == 7 && height == 6);
    bool invalid_dimension = (width == 0 && height == 8) || (width == 5 && height == 0);
    if (!valid_bitmap && !invalid_dimension) return 2;
    int reference_dx = (delta[0] >= 0 ? delta[0] / 2 : -((-delta[0] + 1) / 2)) + delta[2];
    int reference_dy = (delta[1] >= 0 ? delta[1] / 2 : -((-delta[1] + 1) / 2)) + delta[3];
    Image_s* reference = image(reference_rows, 6, 6);
    Image_s* refined = valid_bitmap
                           ? (width == 5 ? image(refined_rows, width, height)
                                         : image(alternate_rows, width, height))
                           : nullptr;
    if (!reference || (valid_bitmap && !refined)) return 1;

    StreamChain_s stream{};
    stream.buf_length = 4096;
    stream.buf = static_cast<uchar*>(std::calloc(stream.buf_length, 1));
    mqcodec_s codec{};
    codec.numCX = Number_CX;
    codec.index = static_cast<uchar*>(std::calloc(codec.numCX, 1));
    codec.CX = static_cast<uchar*>(std::calloc(codec.numCX, 1));
    if (!stream.buf || !codec.index || !codec.CX) return 1;
    InitMQ_Codec(&codec, &stream, codec.numCX, ENC, stream.buf_length, JBIG2);
    StreamChain_s* encoded = &stream;

    encoded = MQ_EncInteger(0, encoded, &codec, IADT);  // STRIPT
    encoded = MQ_EncInteger(0, encoded, &codec, IADT);  // DT
    encoded = MQ_EncInteger(0, encoded, &codec, IAFS);  // FS
    encoded = MQ_EncIntegerIAID(1, encoded, &codec, 2, IAID);
    encoded = MQ_EncInteger(0, encoded, &codec, IARI);
    encoded = MQ_EncInteger(0, encoded, &codec, IADS);
    encoded = MQ_EncIntegerIAID(0, encoded, &codec, 2, IAID);
    encoded = MQ_EncInteger(0, encoded, &codec, IARI);
    encoded = MQ_EncInteger(0, encoded, &codec, IADS);
    encoded = MQ_EncIntegerIAID(invalid == 1 ? 3 : 1, encoded, &codec, 2, IAID);
    if (invalid == 1) {
        encoded = MQ_flush(&codec, encoded);
        return std::fwrite(encoded->buf, 1, encoded->cur_p, stdout) ==
                       static_cast<size_t>(encoded->cur_p) ? 0 : 1;
    }
    encoded = MQ_EncInteger(invalid == 2 ? 2 : 1, encoded, &codec, IARI);
    if (invalid == 2) {
        encoded = MQ_flush(&codec, encoded);
        return std::fwrite(encoded->buf, 1, encoded->cur_p, stdout) ==
                       static_cast<size_t>(encoded->cur_p) ? 0 : 1;
    }
    encoded = MQ_EncInteger(delta[0], encoded, &codec, IARDW);
    encoded = MQ_EncInteger(delta[1], encoded, &codec, IARDH);
    encoded = MQ_EncInteger(delta[2], encoded, &codec, IARDX);
    encoded = MQ_EncInteger(delta[3], encoded, &codec, IARDY);
    if (invalid_dimension) {
        encoded = MQ_flush(&codec, encoded);
        return std::fwrite(encoded->buf, 1, encoded->cur_p, stdout) ==
                       static_cast<size_t>(encoded->cur_p) ? 0 : 1;
    }
    if (tmpl == 0) {
        encoded = template_zero(reference, refined, &codec, encoded, at,
                                reference_dx, reference_dy);
    } else {
        encoded = MQ_RefinementEncImage(reference, refined, reference_dx,
                                        reference_dy, &codec, encoded,
                                        0, tmpl, at[0], at[1], at[2], at[3]);
    }
    encoded = MQ_EncInteger(0, encoded, &codec, IADS);
    encoded = MQ_EncIntegerIAID(2, encoded, &codec, 2, IAID);
    encoded = MQ_EncInteger(0, encoded, &codec, IARI);
    encoded = MQ_EncInteger(OOB, encoded, &codec, IADS);
    encoded = MQ_flush(&codec, encoded);
    return std::fwrite(encoded->buf, 1, encoded->cur_p, stdout) ==
                   static_cast<size_t>(encoded->cur_p) ? 0 : 1;
}
