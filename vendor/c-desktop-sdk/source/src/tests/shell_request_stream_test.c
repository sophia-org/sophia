/* Sessions older than the panel profile must send the same bytes as before it
 * was added. The digests were recorded from 5f576a3, the commit before it. */
#include "shell_frames_peer.h"

static void sent(const struct rig *r, const char *name, size_t bytes, uint64_t digest)
{
    if (r->p.stream_bytes != bytes || r->p.stream_digest != digest)
        fprintf(stderr, "%s: {%zu, 0x%016llx}\n", name, r->p.stream_bytes,
                (unsigned long long)r->p.stream_digest);
    assert(r->p.stream_bytes == bytes && r->p.stream_digest == digest);
}

/* The same conversation for each: records, an event, objects and ACKs. */
static void converse(struct rig *r, int frames)
{
    struct sophia_sf_record request = rig_request(91), retire = {0}, stream = open_record();
    const struct sophia_sf_record *e;
    uint64_t ticket;
    unsigned i;
    retire.header.kind = SOPHIA_SF_RESOURCE_RETIRE;
    retire.value.resource_retire = (struct sophia_sf_resource_retire){5, PEER_EPOCH, 1, 1, 1};
    assert(!sophia_ss_submit(&r->s, &request, 1, &ticket));
    assert(rig_until(r, ticket, 64) == SOPHIA_SS_SUBMITTED);
    rig_ack(r);
    assert(!sophia_ss_submit(&r->s, &retire, 1, &ticket));
    for (i = 0; i < 2; ++i) {
        assert(rig_until(r, ticket, 64) == SOPHIA_SS_SUBMITTED);
        rig_ack(r);
        if (!frames)
            break;
        assert(!sophia_ss_submit(&r->s, &stream, 1, &ticket));
    }
    peer_app_event(&r->p);
    rig_run(r, 8);
    assert(!sophia_ss_event(&r->s, &e) && !sophia_ss_consume(&r->s));
    rig_ack(r);
    r->p.outputs_generation = 3;
    assert(!sophia_ss_object(&r->s, SOPHIA_SF_OUTPUTS, 0, 0));
    rig_run(r, 16);
    assert(!sophia_ss_object_result(&r->s, &e));
    rig_run(r, 4);
}

int main(void)
{
    struct rig r;
    rig_ready(&r, &rig_config);
    converse(&r, 0);
    sent(&r, "bar", 1460, UINT64_C(0x0f7cc421ce677770));
    rig_close(&r);
    ready(&r);
    converse(&r, 1);
    sent(&r, "frames", 1982, UINT64_C(0x1a98e401090d97e8));
    rig_close(&r);
    puts("older shell profiles: request bytes unchanged");
    return 0;
}
