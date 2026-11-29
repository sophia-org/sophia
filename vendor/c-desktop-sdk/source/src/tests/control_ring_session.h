#include "../image_producer/internal.h"
static void control_ring_session(void)
{
#if SOPHIA_CONTROL_RING
    unsigned mode;
    for (mode = 1; mode <= 5; mode++) {
        struct image_rig t;
        struct sophia_9p_ring server = {0};
        uint8_t packet[48], expected[48] = { 48,0,0,0,'Q','1','O','F',
            17,0,0,0,0,0,0,0,3,0,0,0,0,0,0,0,22,0,0,0,0,0,0,0,
            1,0,0,0,0,0,0,0,1,0,0,0,0,0,0,0 };
        int pix, local, remote;
        ring_start(&t, 1, 0);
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
        } else {
            assert(!sophia_ss_image_uses_control_ring(&t.img));
            assert(sophia_ss_state(&t.r.s) > SOPHIA_SS_READY);
        }
        ring_close(&t, pix);
        p9_ring_close(&server);
    }
#endif
}
