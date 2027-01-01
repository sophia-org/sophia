#ifndef SOPHIA_R22_BINDINGS_H
#define SOPHIA_R22_BINDINGS_H
/* Draft shell revision 22: the OutputBindings object only. Layout from Sophia's
 * draft in spec/sophia-shell-r22.kdl. Private: only its
 * test and the OUTPUT_BAR=1 trial build this; the ordinary libraries do not
 * contain it, and no ordinary client offers the revision. */
#include "../sophia_shell_files.h"
#include <stddef.h>
#include <stdint.h>

#define SF_R22_OUTPUT_BINDINGS 9u
#define SF_R22_MAX_BINDINGS 19u /* 16 outputs and 3 bindings whose output has left */
#define SF_R22_BINDINGS_BYTES (32u + 48u + SF_R22_MAX_BINDINGS * 40u)

enum { SF_R22_BOUND = 1, SF_R22_RETIRING = 2, SF_R22_NONE = 3 };

struct sf_r22_binding {
    uint64_t output_id, output_generation;
    uint64_t binding_generation; /* 0 in state None */
    uint16_t state;
    uint16_t reason; /* 1 to 5 in state None, otherwise 0 */
    uint32_t source; /* 1 to max_bar_sources, or 0 in state None */
};
struct sf_r22_bindings {
    uint64_t transaction, connection_epoch, content_epoch, facts_generation, bindings_revision;
    uint32_t count;
    struct sf_r22_binding rows[SF_R22_MAX_BINDINGS];
};

/* The whole file, envelope included. `max_bar_sources` is the granted number, 1
 * to 3. Each returns 0, -1 for a value the contract refuses, or -4 for a bad
 * argument, and writes its output only on success. The caller compares
 * connection_epoch, facts_generation and bindings_revision with what it holds. */
int sf_r22_bindings_encode(void *dst, size_t capacity, uint32_t max_bar_sources,
                           const struct sf_r22_bindings *bindings, size_t *written);
int sf_r22_bindings_decode(const void *src, size_t bytes, uint32_t max_bar_sources,
                           struct sf_r22_bindings *out);
/* One whole ObjectPublished event of any object kind, also of OutputBindings, which
 * the older codec does not know. Returns 0, or -1. */
int sf_r22_published_decode(const void *src, size_t bytes, struct sophia_sf_record *out);
#endif
