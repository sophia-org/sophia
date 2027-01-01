#ifndef SOPHIA_R22_RECORD_H
#define SOPHIA_R22_RECORD_H
/* Draft shell revision 22: one SP2D record, accepted or refused as a whole. Only an
 * accepted record gives rows that may be used. Pure state: no I/O, and no session calls
 * it yet. Private like selection.h. */
#include "matching.h"

enum sf_r22_verdict {
    SF_R22_RECORD_UNJUDGED,
    SF_R22_RECORD_ACCEPTED,
    SF_R22_RECORD_MALFORMED,  /* does not decode */
    SF_R22_RECORD_FOREIGN,    /* another connection, grant or channel */
    SF_R22_RECORD_CONTRADICTS /* a row is a mismatch, or its source is above max_bar_sources */
};
/* SDK-owned fields. */
struct sf_r22_record {
    enum sf_r22_verdict verdict;
    uint32_t sources;
    struct sf_r22_discovery discovery;
    struct sf_r22_match match; /* what the matching said of each row, also of a refused record */
    uint32_t usable;           /* bit i: discovery.rows[i] is held, and the record is accepted */
};

/* Reads the bytes in place of the record before. Nothing is usable until the record is
 * judged. `sources` is max_bar_sources. Returns 0, -1 if malformed, or -4 for a bad
 * argument. */
int sf_r22_record_read(struct sf_r22_record *, const void *src, size_t bytes, int overlay,
                       uint32_t sources);
/* Judges every row against what the client knows now. Call it again after each Outputs,
 * OutputBindings, grant and end, and before an offer: a held row can have become a
 * retiring one. A newer, ungranted, stale or retiring row refuses nothing and is not usable.
 * No later fact explains a contradiction, so a refused record stays refused, also when the
 * allocation in question has ended. Only another read replaces it. Returns 0 if the
 * record is accepted, -1 if it is refused, or -4 for a bad argument. */
int sf_r22_record_judge(struct sf_r22_record *, const struct sf_r22_known *);
#endif
