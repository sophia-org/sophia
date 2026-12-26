#include "session_internal.h"
#include <stdio.h>

int sophia_sf_client_request_status(struct sophia_sf_client *c)
{
    int r;
    if (!c)
        return SOPHIA_9P_ARGUMENT;
    if (c->terminal)
        return c->terminal;
    if (c->status_pending || c->status_ready)
        return SOPHIA_9P_BUSY;
    /* The file reader is shared with image discovery: BUSY while it runs. */
    r = sf_session_file_read(c, "status", c->status_bytes, sizeof(c->status_bytes));
    if (!r)
        c->status_pending = 1;
    return r;
}
/* Unsigned decimal without a leading zero, at most limit. */
static int status_number(const uint8_t **at, const uint8_t *end, uint32_t limit, uint32_t *out)
{
    const uint8_t *p = *at;
    uint32_t v = 0;
    if (p == end || *p < '0' || *p > '9' || (*p == '0' && p + 1 < end && p[1] >= '0' && p[1] <= '9'))
        return -1;
    for (; p < end && *p >= '0' && *p <= '9'; p++) {
        v = v * 10u + (uint32_t)(*p - '0');
        if (v > limit)
            return -1;
    }
    *at = p;
    *out = v;
    return 0;
}
/* Called by service once the shared reader has a result for a status read:
 * frees the reader at once and validates here, so a refused line is terminal
 * whether or not anyone takes it. */
int sf_session_status_finish(struct sophia_sf_client *c)
{
    static const char mid[] = " journal_bytes=";
    char head[128];
    const uint8_t *p, *end;
    uint32_t error, records, bytes;
    size_t n;
    int r, h, walk_refused = c->file_walk_refused;
    r = sf_session_file_result(c, &n, &error);
    if (r == SOPHIA_9P_BUSY)
        return 0;
    c->status_pending = 0;
    memset(&c->status, 0, sizeof(c->status));
    /* Only a walk that finds no such name is an older server. */
    if (r == SOPHIA_9P_REMOTE && walk_refused && error == SOPHIA_9P_ENOENT) {
        c->status_ready = 1;
        return 0;
    }
    if (r)
        return SOPHIA_9P_INVALID;
    /* The line must be exactly what this connection negotiated. */
    h = snprintf(head, sizeof(head),
                 "sophia-shell-status version=1 epoch=%llu selected=%llu journal_records=",
                 (unsigned long long)c->epoch, (unsigned long long)c->welcome.capabilities);
    p = c->status_bytes;
    end = p + n;
    if (h <= 0 || (size_t)h >= sizeof(head) || n < (size_t)h || memcmp(p, head, (size_t)h))
        return SOPHIA_9P_INVALID;
    p += h;
    if (status_number(&p, end, 256, &records) || (size_t)(end - p) < sizeof(mid) - 1 ||
        memcmp(p, mid, sizeof(mid) - 1))
        return SOPHIA_9P_INVALID;
    p += sizeof(mid) - 1;
    /* Counts are within the journal's bounds and agree with each other:
     * every record carries at least its 32-byte header. */
    if (status_number(&p, end, 1u << 20, &bytes) || end - p != 1 || *p != '\n' ||
        !records != !bytes || bytes < records * 32u)
        return SOPHIA_9P_INVALID;
    c->status.epoch = c->epoch;
    c->status.selected_capabilities = c->welcome.capabilities;
    c->status.journal_records = records;
    c->status.journal_bytes = bytes;
    c->status.available = 1;
    c->status_ready = 1;
    return 0;
}
int sophia_sf_client_take_status(struct sophia_sf_client *c, struct sophia_sf_status *out)
{
    if (!c || !out)
        return SOPHIA_9P_ARGUMENT;
    if (c->terminal)
        return c->terminal;
    if (c->status_pending)
        return SOPHIA_9P_AGAIN;
    if (!c->status_ready)
        return SOPHIA_9P_ARGUMENT;
    c->status_ready = 0;
    *out = c->status;
    return 0;
}
