// Encode a generic refinement that copies the 37x8 Annex H.1 text bitmap.
// Build against the official ITU T.88 (2018) sample software. The encoded
// region references an intermediate text segment of the same dimensions.
#include <cstdio>
#include <cstdlib>
#include "ImageUtil.h"
#include "Jb2Common.h"
#include "Jb2_MQLapper.h"

int main() {
    const char* rows[] = {
        "0111100001111000111100001111000011110",
        "1000010000000100100010000000100100001",
        "1000000001111100100010001111100100000",
        "1000000010000100100010010000100100000",
        "1000010010000100111100010000100100001",
        "0111100001111100100000001111100011110",
        "0000000000000000100000000000000000000",
        "0000000000000000100000000000000000000",
    };
    Image_s* image = ImageCreate(nullptr, 37, 8, 0, 37, 0, 8, CHAR);
    if (!image) return 1;
    auto* pixels = reinterpret_cast<uchar*>(image->data);
    for (int y = 0; y < 8; ++y) {
        for (int x = 0; x < 37; ++x) pixels[y * image->col1step + x] = rows[y][x] == '1';
    }
    StreamChain_s stream{};
    stream.buf_length = 4096;
    stream.buf = static_cast<uchar*>(std::calloc(stream.buf_length, 1));
    mqcodec_s codec{};
    codec.numCX = Number_CX;
    codec.index = static_cast<uchar*>(std::calloc(codec.numCX, 1));
    codec.CX = static_cast<uchar*>(std::calloc(codec.numCX, 1));
    if (!stream.buf || !codec.index || !codec.CX) return 1;
    InitMQ_Codec(&codec, &stream, codec.numCX, ENC, stream.buf_length, JBIG2);
    StreamChain_s* encoded = MQ_RefinementEncImage(image, image, 0, 0, &codec, &stream,
                                                    0, 1, 0, 0, 0, 0);
    encoded = MQ_flush(&codec, encoded);
    return std::fwrite(encoded->buf, 1, encoded->cur_p, stdout) ==
                   static_cast<size_t>(encoded->cur_p) ? 0 : 1;
}
