// Encode a two-instance arithmetic symbol aggregation and its text placement.
// Build against the official T.88 (2018) Annex K sample software.
// No sample source is copied into this repository.
#include <cstdio>
#include <cstdlib>
#include "ImageUtil.h"
#include "Jb2Common.h"
#include "Jb2_MQLapper.h"
#include "Jb2_T4T6Lapper.h"

int main(int argc, char**) {
    if (argc > 2) return 2;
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
    if (argc == 2) {
        encoded = MQ_EncInteger(0, encoded, &codec, IADT);
        encoded = MQ_EncInteger(0, encoded, &codec, IADT);
        encoded = MQ_EncInteger(0, encoded, &codec, IAFS);
        encoded = MQ_EncIntegerIAID(1, encoded, &codec, 1, IAID);
        encoded = MQ_EncInteger(0, encoded, &codec, IARI);
        encoded = MQ_EncInteger(OOB, encoded, &codec, IADS);
        encoded = MQ_flush(&codec, encoded);
        return std::fwrite(encoded->buf, 1, encoded->cur_p, stdout) ==
                       static_cast<size_t>(encoded->cur_p) ? 0 : 1;
    }
    encoded = MQ_EncInteger(6, encoded, &codec, IADH);
    encoded = MQ_EncInteger(12, encoded, &codec, IADW);
    encoded = MQ_EncInteger(2, encoded, &codec, IAAI);
    encoded = MQ_EncInteger(0, encoded, &codec, IADT);
    encoded = MQ_EncInteger(0, encoded, &codec, IADT);
    encoded = MQ_EncInteger(0, encoded, &codec, IAFS);
    encoded = MQ_EncIntegerIAID(0, encoded, &codec, 1, IAID);
    encoded = MQ_EncInteger(0, encoded, &codec, IARI);
    encoded = MQ_EncInteger(1, encoded, &codec, IADS);
    encoded = MQ_EncIntegerIAID(0, encoded, &codec, 1, IAID);
    encoded = MQ_EncInteger(0, encoded, &codec, IARI);
    encoded = MQ_EncInteger(OOB, encoded, &codec, IADS);
    encoded = MQ_EncInteger(OOB, encoded, &codec, IADW);
    encoded = MQ_EncInteger(0, encoded, &codec, IAEX);
    encoded = MQ_EncInteger(2, encoded, &codec, IAEX);
    encoded = MQ_flush(&codec, encoded);
    return std::fwrite(encoded->buf, 1, encoded->cur_p, stdout) ==
                   static_cast<size_t>(encoded->cur_p) ? 0 : 1;
}
