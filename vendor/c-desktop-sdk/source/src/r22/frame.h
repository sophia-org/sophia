#ifndef SOPHIA_R22_FRAME_H
#define SOPHIA_R22_FRAME_H
/* Draft shell revision 22: the frame records whose facts_generation carries the
 * generation of their output's binding. The layouts are the older ones. Codecs
 * and checks only: no session submits or accepts these. Private like selection.h.
 *
 * `facts_generation` is 0 in every record here, in and out, and encoding refuses
 * any other value: the generation of Outputs cannot be sent as a binding. */
#include "../shell_files/r20.h"

/* FrameStreamOpen, Close, Opened and Closed, and FrameOutcome. FrameRefused names
 * no binding and keeps the older codec. Each returns 0, -1 for a value the
 * contract refuses, or -4 for a bad argument, and writes its output only on
 * success. They compare nothing with the connection: a retired generation or one
 * never issued decodes, and Session judges it. */
int sf_r22_frame_encode(void *dst, size_t capacity, const struct sophia_sft_record *,
                        uint64_t binding_generation, size_t *written);
int sf_r22_frame_decode(const void *src, size_t bytes, struct sophia_sft_record *,
                        uint64_t *binding_generation);
/* FrameCommit of one binding's bar, or of its bar and popout. Otherwise as
 * sf_r20_commit_encode and sf_r20_commit_decode, with their results. */
int sf_r22_commit_encode(void *dst, size_t capacity, const struct sf_r20_limits *,
                         const struct sophia_sft_record *, uint64_t binding_generation,
                         const struct sf_r20_target *targets, size_t count, size_t *written);
int sf_r22_commit_decode(const void *src, size_t bytes, const struct sf_r20_limits *,
                         struct sophia_sft_record *, uint64_t *binding_generation,
                         struct sf_r20_target *targets, size_t *count);
#endif
