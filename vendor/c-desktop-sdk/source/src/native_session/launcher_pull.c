#define _GNU_SOURCE
#include "internal.h"
#ifdef SOPHIA_LAUNCHER_PULL
#include "../shell_files/session_internal.h"
#include "../st1/source.h"

int sophia_launcher_source(const char *decimal, int relay)
{
    int fd = pull_relay(decimal, relay);
    if (relay < 3 || fd < 0 || fcntl(fd, F_SETFD, FD_CLOEXEC))
        return -1;
    return fd;
}

void *sophia_launcher_map(int fd)
{
    void *p = pull_map(fd, SOPHIA_LAUNCHER_BYTES);
    return p == MAP_FAILED ? NULL : p;
}

int sophia_launcher_peers(int role, int relay)
{
    return pull_session(role, relay);
}

int sophia_launcher_bind(struct sophia_ns *n, struct sophia_launcher_pull *p, uint64_t topology)
{
    const struct sophia_sf_allocation_result *a = sophia_ns_allocation(n);
    struct sophia_sf_client *c;
    if (!a || !p || !topology || n->facts_installed != topology || !a->allocation_request_id ||
        !n->open || n->opening.opening != n->allocation.opening ||
        n->opening.output_id != a->output_id || n->opening.output_generation != a->output_generation ||
        !ns_grant(n, a->grant_connection_epoch, a->grant_content_epoch) ||
        !a->pixel_width || !a->pixel_height || a->pixel_width > n->limits.max_width_px ||
        a->pixel_height > n->limits.max_height_px ||
        a->pixel_width > (SOPHIA_LAUNCHER_BYTES / 4) / a->pixel_height ||
        a->pixel_width * a->pixel_height * 4 > n->limits.max_resource_bytes)
        return SOPHIA_9P_INVALID;
    c = &n->ss->files;
    if (c->profile != SOPHIA_SF_LAUNCHER || c->welcome.selected_revision != 19 ||
        c->welcome.capabilities != SOPHIA_LAUNCHER_PULL_MASK || c->epoch != a->grant_connection_epoch ||
        c->terminal || c->ctl_stage || c->ctl_ready)
        return SOPHIA_9P_INVALID;
    if (c->pull) {
        if (c->pull != p || !c->ctl_open || p->loan.epoch != c->epoch ||
            p->grant != a->grant_content_epoch || p->request >= a->allocation_request_id ||
            p->loan.phase != AVAILABLE || p->id)
            return SOPHIA_9P_INVALID;
    } else if (c->ctl_open) {
        return SOPHIA_9P_INVALID;
    }
    if (sf_session_file_read(c, TRANSFER_FILE, p->discovery, sizeof p->discovery))
        return SOPHIA_9P_INVALID;
    if (!c->pull)
        memset(p, 0, sizeof(*p));
    /* Offer numbers and both resource generations belong to the connection. */
    p->request = a->allocation_request_id;
    p->loan.phase = DISCOVERY;
    p->loan.epoch = c->epoch;
    p->grant = a->grant_content_epoch;
    p->allocation = a->allocation_id;
    p->generation = a->allocation_generation;
    p->output = a->output_id;
    p->output_generation = a->output_generation;
    p->width = a->pixel_width;
    p->height = a->pixel_height;
    p->topology = topology;
    c->pull = p;
    return 0;
}
#endif
