// Reproduce the MQ payload used by arithmetic_text_two_strips_and_three_iaid_values_match_two_oracles.
// Build against the official T.88 (2018) sample software from ITU Annex K.
// The sample program's text-segment encoder omits symbol references, so this
// harness calls only its independent MQ integer and IAID encoder routines.
#include <cstdio>
#include <cstdlib>
#include "ImageUtil.h"
#include "Jb2Common.h"
#include "Jb2_MQLapper.h"
#include "Jb2_T4T6Lapper.h"

int main() {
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

    // Initial STRIPT=0. Strip 1: DT=0, FS=0, IDs 0 and 1, DS=0/OOB.
    encoded = MQ_EncInteger(0, encoded, &codec, IADT);
    encoded = MQ_EncInteger(0, encoded, &codec, IADT);
    encoded = MQ_EncInteger(0, encoded, &codec, IAFS);
    encoded = MQ_EncIntegerIAID(0, encoded, &codec, 2, IAID);
    encoded = MQ_EncInteger(0, encoded, &codec, IADS);
    encoded = MQ_EncIntegerIAID(1, encoded, &codec, 2, IAID);
    encoded = MQ_EncInteger(OOB, encoded, &codec, IADS);

    // Strip 2: DT=2, FS=2, IDs 2 and 1, DS=0/OOB.
    encoded = MQ_EncInteger(2, encoded, &codec, IADT);
    encoded = MQ_EncInteger(2, encoded, &codec, IAFS);
    encoded = MQ_EncIntegerIAID(2, encoded, &codec, 2, IAID);
    encoded = MQ_EncInteger(0, encoded, &codec, IADS);
    encoded = MQ_EncIntegerIAID(1, encoded, &codec, 2, IAID);
    encoded = MQ_EncInteger(OOB, encoded, &codec, IADS);
    encoded = MQ_flush(&codec, encoded);
    return std::fwrite(encoded->buf, 1, encoded->cur_p, stdout) ==
                   static_cast<size_t>(encoded->cur_p)
               ? 0
               : 1;
}
