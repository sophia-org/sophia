/* The launcher's side of one shared source. The bar's loan does the wire work;
 * this keeps it to the current allocation and hands pictures to the ns. */
#include "internal.h"
#include "../shell_files/session_internal.h"
#include "../shell_session/internal.h"
#include <stddef.h>

/* A loan is cast to its launcher. */
typedef char loan_comes_first[offsetof(struct sophia_ns_pull, loan) == 0 ? 1 : -1];

static struct sophia_ns_pull *pull(const struct sophia_ns *n)
{
    struct sophia_ns_pull *p = n && n->ss ? sf_launcher_pull(&n->ss->files) : NULL;
    return p && p->ns == n ? p : NULL;
}

static int gate(struct sophia_ns *n)
{
    int r = ns_gate(n);
    if (r)
        return r;
    return n->ss->files.terminal ? n->ss->files.terminal : 0;
}

static int same_allocation(const struct sophia_sf_allocation_result *a,
                           const struct sophia_sf_allocation_result *b)
{
    return a->allocation_id == b->allocation_id &&
           a->allocation_generation == b->allocation_generation;
}

static int same_place(const struct sophia_ss_panel *l, const struct sophia_sf_allocation_result *a,
                      uint64_t topology)
{
    return l->topology == topology && l->bar.output_id == a->output_id &&
           l->bar.output_generation == a->output_generation &&
           l->bar.scale_generation == a->scale_generation &&
           l->bar.scale_numerator == a->scale_numerator &&
           l->bar.scale_denominator == a->scale_denominator;
}

/* The loan was checked against exactly what is granted now. */
static int current(const struct sophia_ns_pull *p)
{
    const struct sophia_sf_allocation_result *a = sophia_ns_allocation(p->ns);
    return a && p->loan.panel.wire && same_allocation(a, &p->loan.panel.site[0]);
}

struct sophia_sf_negotiate sophia_launcher_hello(void)
{
    return (struct sophia_sf_negotiate){19, 19, SOPHIA_LAUNCHER_CAPABILITIES};
}

int sophia_ns_pull_bind(struct sophia_ns *n, struct sophia_ns_pull *p, void *source, size_t bytes)
{
    const struct sophia_sf_allocation_result *a;
    int r = gate(n);
    if (r)
        return r;
    if (!p || !source || bytes != SOPHIA_PANEL_BYTES)
        return SOPHIA_9P_ARGUMENT;
    if (!sf_session_launcher(&n->ss->files) || n->ss->files.panel || !(a = sophia_ns_allocation(n)))
        return SOPHIA_9P_INVALID;
    if (!n->facts_installed || n->facts_installed != n->facts_announced)
        return SOPHIA_9P_BUSY;
    p->ns = n;
    sf_panel_begin(n->ss, &p->loan, a, n->facts_installed, source);
    (void)ss_pump(n->ss, 0);
    return 0;
}

int sophia_ns_pull_rebind(struct sophia_ns *n)
{
    const struct sophia_sf_allocation_result *a;
    struct sophia_ns_pull *p;
    struct sophia_ss_panel *l;
    int r = gate(n);
    if (r)
        return r;
    p = pull(n);
    a = sophia_ns_allocation(n);
    if (!p || !a || p->loan.panel.filling || same_allocation(a, &p->loan.bar))
        return SOPHIA_9P_INVALID;
    if (!n->facts_installed || n->facts_installed != n->facts_announced)
        return SOPHIA_9P_BUSY;
    l = &p->loan;
    if (!same_place(l, a, n->facts_installed))
        return SOPHIA_LAUNCHER_PLACE_CHANGED;
    /* Before the first discovery is read, only the allocation has to change. */
    if (l->panel.wire) {
        if (!sophia_panel_ready(&l->panel))
            return SOPHIA_9P_BUSY;
        r = sf_panel_discover(&l->panel, a);
        if (r)
            return r == SOPHIA_9P_BUSY ? r : SOPHIA_9P_INVALID;
    }
    l->bar = *a;
    (void)ss_pump(n->ss, 0);
    return 0;
}

int sophia_ns_pull_ready(const struct sophia_ns *n)
{
    const struct sophia_ns_pull *p = pull(n);
    return p && !ss_final(n->ss) && !n->ss->files.terminal && current(p) &&
           sophia_panel_ready(&p->loan.panel);
}

uint8_t *sophia_ns_pull_fill(struct sophia_ns *n, size_t bytes)
{
    const struct sophia_sf_allocation_result *a;
    if (!sophia_ns_pull_ready(n))
        return NULL;
    a = sophia_ns_allocation(n);
    return sophia_panel_fill(&pull(n)->loan.panel, a->allocation_id, a->allocation_generation, bytes);
}

void sophia_ns_pull_abort(struct sophia_ns *n)
{
    struct sophia_ns_pull *p = pull(n);
    if (p)
        sophia_panel_abort(&p->loan.panel);
}

int sophia_ns_pull_offer(struct sophia_ns *n, uint64_t id, uint64_t generation)
{
    struct sophia_ns_pull *p;
    unsigned free = 0;
    int r = gate(n);
    if (r)
        return r;
    p = pull(n);
    /* Settlement needs a free place, and only offers take one. */
    while (free < SOPHIA_NS_RESOURCES && n->resources[free].state != SOPHIA_NS_RESOURCE_FREE)
        free++;
    if (!p || free == SOPHIA_NS_RESOURCES || !current(p) || !p->loan.panel.filling ||
        n->facts_installed != p->loan.topology || n->facts_announced != p->loan.topology)
        return SOPHIA_9P_INVALID;
    r = sophia_panel_offer(&p->loan.panel, id, generation);
    if (r)
        return r == SOPHIA_9P_BUSY ? r : SOPHIA_9P_INVALID;
    (void)ss_pump(n->ss, 0);
    return 0;
}

int sf_launcher_waits(const struct sophia_ss_panel *l)
{
    const struct sophia_ns_pull *p = (const struct sophia_ns_pull *)l;
    const struct sophia_sf_allocation_result *a = sophia_ns_allocation(p->ns);
    return !a || !same_allocation(a, &l->bar);
}

int sf_launcher_settled(struct sophia_ss_panel *l, const struct sophia_panel_resource *r)
{
    struct sophia_ns *n = ((struct sophia_ns_pull *)l)->ns;
    if (!r || l->panel.active || !r->admitted)
        return 0;
    return ns_adopt(n, r->id, r->generation, l->panel.loan.frame) ? SOPHIA_9P_INVALID : 0;
}

void sf_launcher_released(struct sophia_ss_panel *l, uint64_t id, uint64_t generation)
{
    unsigned i;
    for (i = 0; i < SOPHIA_LAUNCHER_IDS && l->panel.resources[i].id; ++i) {
        struct sophia_panel_resource *r = &l->panel.resources[i];
        if (r->id == id && r->generation == generation) {
            r->admitted = 0;
            r->retiring = 1;
        }
    }
}
