#include "../image_producer/internal.h"
#if SOPHIA_CONTROL_RING
static void final_slots_before_hangup(void)
{
    struct sophia_9p_ring tx = {0}, rx = {0};
    int f = p9_ring_create(&tx), g = p9_ring_create(&rx), bell[2];
    char out[4];
    assert(f >= 0 && g >= 0 && !p9_ring_connect(&tx, g) && !p9_ring_connect(&rx, f));
    close(f);
    close(g);
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, bell));
    assert(p9_ring_send(&tx, bell[0], "last", 4) == 4);
    assert(p9_ring_send(&tx, bell[0], "tail", 4) == 4);
    assert(p9_ring_wait(&tx, 1) == 1);
    assert(send(bell[1], "w", 1, 0) == 1); /* Unread hint makes close report ECONNRESET. */
    close(bell[0]);
    p9_ring_close(&tx);
    assert(p9_ring_hint(&rx, bell[1]) == 0);
    assert(p9_ring_recv(&rx, bell[1], out, sizeof out) == 4 && !memcmp(out, "last", 4));
    assert(p9_ring_recv(&rx, bell[1], out, 1) == 1 && out[0] == 't');
    assert(p9_ring_hint(&rx, bell[1]) == 0);
    assert(p9_ring_recv(&rx, bell[1], out, sizeof out) == 3 && !memcmp(out, "ail", 3));
    assert(p9_ring_hint(&rx, bell[1]) == 1);
    close(bell[1]);
    p9_ring_close(&rx);
}
static void control_ring_fragments(void)
{
    struct sophia_9p_ring tx = {0}, rx = {0};
    uint8_t input[16 * 4096 + 13], out[4098];
    int f = p9_ring_create(&tx), g = p9_ring_create(&rx);
    assert(f >= 0 && g >= 0 && !p9_ring_connect(&tx, g) && !p9_ring_connect(&rx, f));
    close(f);
    close(g);
    for (size_t i = 0; i < sizeof input; i++)
        input[i] = (uint8_t)(i % 251);
    assert(p9_ring_send(&tx, -1, input, sizeof input) == 16 * 4096);
    assert(p9_ring_send(&tx, -1, input, 1) < 0 && errno == EAGAIN);
    assert(p9_ring_recv(&rx, -1, out, 4) == 4 && !memcmp(out, input, 4));
    assert(p9_ring_send(&tx, -1, input + 16 * 4096, 13) == 13);
    assert(p9_ring_recv(&rx, -1, out, sizeof out) == 4092 && !memcmp(out, input + 4, 4092));
    for (size_t i = 1; i < 16; i++) {
        assert(p9_ring_recv(&rx, -1, out + 1, 4096) == 4096);
        assert(!memcmp(out + 1, input + i * 4096, 4096));
    }
    memset(out, 0xa5, sizeof out);
    assert(p9_ring_recv(&rx, -1, out + 1, 13) == 13 && !memcmp(out + 1, input + 16 * 4096, 13));
    assert(out[0] == 0xa5 && out[14] == 0xa5);
    assert(!memcmp(rx.snapshot, input, 4096));
    p9_ring_close(&rx);
    p9_ring_close(&tx);
}
static void control_ring_revision(uint16_t revision)
{
    unsigned mode;
    for (mode = 1; mode <= 5; mode++) {
        struct image_rig t;
        struct sophia_9p_ring server = {0};
        uint8_t packet[48], expected[48] = { 48,0,0,0,'Q','1','O','F',
            17,0,0,0,0,0,0,0,3,0,0,0,0,0,0,0,22,0,0,0,0,0,0,0,
            1,0,0,0,0,0,0,0,1,0,0,0,0,0,0,0 };
        int pix, local, remote;
        ring_start_revision(&t, SOPHIA_SF_BAR, revision == SOPHIA_SFT_REVISION ? 2 : 1, 0, revision);
        t.r.p.control_mode = mode;
        pix = ring_ready(&t);
        ring_steps(&t, 10);
        if (mode == 5) {
            assert(!sophia_ss_image_uses_control_ring(&t.img) && t.r.p.control_clunks == 1);
            assert(sophia_ss_state(&t.r.s) == SOPHIA_SS_READY);
            ring_close(&t, pix);
            continue;
        }
        assert(owner_receive(&t, packet, sizeof packet, &remote) == 48 && remote >= 0);
        assert(!memcmp(packet, expected, sizeof packet));
        local = p9_ring_create(&server);
        assert(local >= 0 && !p9_ring_connect(&server, remote));
        close(remote);
        t.r.p.prepared_ring = &server;
        memcpy(packet + 4, "Q1RD", 4);
        if (mode == 4)
            packet[16]++;
        assert(ip_send_packet(t.owner, packet, sizeof packet, local) == 1);
        close(local);
        ring_steps(&t, 12);
        if (mode == 1) {
            assert(sophia_ss_image_uses_control_ring(&t.img) && t.r.p.control_clunks == 1);
            uint16_t kinds[1];
            peer_app_event(&t.r.p);
            ring_steps(&t, 4);
            assert(app_events(&t, kinds, 1) == 1);
            ring_steps(&t, 4);
            assert(t.r.p.event_held);
            peer_app_event(&t.r.p);
            peer_answer_events(&t.r.p);
            assert(!t.r.p.event_held && p9_ring_wait(&server, 1) == 1);
            peer_close(&t.r.p);
            assert(!sophia_ss_dispatch(&t.r.s, POLLHUP, 65536, t.r.now));
            assert(app_events(&t, kinds, 1) == 1);
            assert(sophia_ss_dispatch(&t.r.s, POLLHUP, 65536, t.r.now) != 0);
        } else {
            assert(!sophia_ss_image_uses_control_ring(&t.img));
            assert(sophia_ss_state(&t.r.s) > SOPHIA_SS_READY);
        }
        ring_close(&t, pix);
        p9_ring_close(&server);
    }
}
#endif
static void control_ring_session(void)
{
#if SOPHIA_CONTROL_RING
    control_ring_fragments();
    final_slots_before_hangup();
    control_ring_revision(SOPHIA_SF_REVISION_OWNED_RING);
    control_ring_revision(SOPHIA_SFT_REVISION);
#endif
}
