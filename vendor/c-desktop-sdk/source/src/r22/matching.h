#ifndef SOPHIA_R22_MATCHING_H
#define SOPHIA_R22_MATCHING_H
/* Draft shell revision 22: what each row of an SP2D record is to a client, given
 * what it has read. A pure comparison: it decides nothing, and no session calls
 * it yet. Private like selection.h. */
#include "../sophia_shell_files.h"
#include "bindings.h"
#include "discovery.h"

enum sf_r22_pair {
    SF_R22_PAIR_SAME,
    SF_R22_PAIR_DIFFERS, /* other facts: ask for no new bar yet, held work goes on */
    SF_R22_PAIR_MISMATCH /* the same facts, but other outputs */
};
enum sf_r22_row {
    SF_R22_ROW_MISMATCH,  /* contradicts a held grant or a listed binding */
    SF_R22_ROW_NEWER,     /* of a binding that is not read yet */
    SF_R22_ROW_STALE,     /* of a retired binding, or an allocation that has ended or changed */
    SF_R22_ROW_RETIRING,
    SF_R22_ROW_UNGRANTED, /* its AllocationResult is not read yet */
    SF_R22_ROW_HELD       /* the only row that the client may use */
};

struct sf_r22_known {
    uint64_t connection_epoch, content_epoch, channel;
    uint64_t highest_binding;    /* the highest generation in any OutputBindings read */
    uint64_t highest_allocation; /* the highest id in any granted AllocationResult */
    const struct sophia_sf_outputs *outputs;
    const struct sf_r22_bindings *bindings; /* the highest revision read */
    /* Each granted allocation that has not ended, with its pixel size. `source`
     * is ignored, because no AllocationResult has one. */
    const struct sf_r22_target *held;
    uint32_t held_count; /* at most SF_R22_MAX_TARGETS */
};
struct sf_r22_match {
    int foreign; /* another connection, grant or channel: the rest is zero and says nothing */
    enum sf_r22_pair pair;
    enum sf_r22_row rows[SF_R22_MAX_TARGETS]; /* in the order of the record */
    uint32_t absent; /* bit i: no row has the allocation id of held[i], whatever its generation */
    uint32_t no_bar; /* bit i: bindings->rows[i] is Bound and has no bar, which is no error */
};

/* Takes values that are decoded already. Returns 0, or -4 for a bad argument. It
 * does not compare a source with max_bar_sources. */
int sf_r22_match(const struct sf_r22_known *, const struct sf_r22_discovery *,
                 struct sf_r22_match *out);
#endif
