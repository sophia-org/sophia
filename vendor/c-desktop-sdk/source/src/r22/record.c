/* Draft shell revision 22: no row of SP2D is usable before the whole record is accepted. */
#include "record.h"
#include <string.h>

int sf_r22_record_read(struct sf_r22_record *r, const void *src, size_t bytes, int overlay,
                       uint32_t sources)
{
    int status;
    if (!r)
        return -4;
    memset(r, 0, sizeof(*r));
    if (!sources || sources > 3)
        return -4;
    status = sf_r22_discovery_decode(src, bytes, overlay, &r->discovery);
    if (!status)
        r->sources = sources;
    else if (status == -1)
        r->verdict = SF_R22_RECORD_MALFORMED;
    return status;
}

int sf_r22_record_judge(struct sf_r22_record *r, const struct sf_r22_known *k)
{
    struct sf_r22_match m;
    uint32_t i, held = 0;
    if (!r)
        return -4;
    r->usable = 0;
    if (r->verdict > SF_R22_RECORD_ACCEPTED)
        return -1;
    r->verdict = SF_R22_RECORD_UNJUDGED;
    if (!r->sources || sf_r22_match(k, &r->discovery, &m))
        return -4;
    r->match = m;
    r->verdict = m.foreign ? SF_R22_RECORD_FOREIGN : SF_R22_RECORD_ACCEPTED;
    for (i = 0; !m.foreign && i < r->discovery.count; i++) {
        if (m.rows[i] == SF_R22_ROW_MISMATCH || r->discovery.rows[i].source > r->sources)
            r->verdict = SF_R22_RECORD_CONTRADICTS;
        held |= (uint32_t)(m.rows[i] == SF_R22_ROW_HELD) << i;
    }
    if (r->verdict != SF_R22_RECORD_ACCEPTED)
        return -1;
    r->usable = held;
    return 0;
}
