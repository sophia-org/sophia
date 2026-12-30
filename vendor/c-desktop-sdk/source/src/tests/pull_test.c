/* Compare private profile records against the independent Sophia fixtures. */
#define _GNU_SOURCE
#include "st1/producer.h"
#include "pull_source.h"
#include "panel_vector.h"
#include <assert.h>
#include <errno.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static void protected_session(void)
{
    static const char *invalid[] = {NULL, "", "0", "1", "2", "-3", "+3", " 3",
                                    "03", "3 ", "3x", "2147483648", "99999999999999999999"};
    int role[2], relay[2], packet[2], idle;
    char decimal[32], byte;
    size_t i;
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, role));
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, relay));
    assert(!socketpair(AF_UNIX, SOCK_SEQPACKET, 0, packet));
    idle = socket(AF_UNIX, SOCK_STREAM, 0);
    assert(idle >= 3);
    for (i = 0; i < sizeof invalid / sizeof *invalid; ++i)
        assert(pull_relay(invalid[i], idle) == -1);
    snprintf(decimal, sizeof decimal, "%d", relay[0]);
    assert(pull_relay(decimal, idle) == relay[0]);
    assert(pull_relay(decimal, relay[0]) == -1);
    assert(!pull_session(role[0], role[0]));
    assert(!pull_session(role[0], idle));
    assert(!pull_session(role[0], packet[0]));
    assert(!pull_session(packet[0], relay[0]));
#ifdef SO_PEERPIDFD
    {
        struct pollfd pins[2] = {{-1, POLLIN, 0}, {-1, POLLIN, 0}};
        struct ucred who[2];
        int sockets[] = {role[0], relay[0]};
        assert(pull_session(role[0], relay[0]));
        for (i = 0; i < 2; ++i) {
            socklen_t n = sizeof(int);
            assert(!getsockopt(sockets[i], SOL_SOCKET, SO_PEERPIDFD, &pins[i].fd, &n));
            n = sizeof who[i];
            assert(!getsockopt(sockets[i], SOL_SOCKET, SO_PEERCRED, &who[i], &n));
        }
        assert(pull_identity(who, pins));
        who[1].pid ^= 1;
        assert(!pull_identity(who, pins));
        who[1] = who[0];
        who[1].gid ^= 1;
        assert(!pull_identity(who, pins));
        who[1] = who[0];
        who[1].uid ^= 1;
        assert(!pull_identity(who, pins));
        who[0].uid = who[1].uid;
        assert(!pull_identity(who, pins));
        who[0].uid = who[1].uid = geteuid();
        who[0].pid = who[1].pid = -1;
        assert(!pull_identity(who, pins));
        /* Supply hidden PID values, but keep the real socket pidfds. */
        who[0].pid = who[1].pid = 0;
#ifdef PID_FS_MAGIC
        {
            struct statfs fs;
            assert(!fstatfs(pins[0].fd, &fs));
            assert(pull_identity(who, pins) == (fs.f_type == PID_FS_MAGIC));
        }
#else
        assert(!pull_identity(who, pins));
#endif
        assert(!close(pins[0].fd) && !close(pins[1].fd));
        pins[0].fd = pins[1].fd = idle;
        assert(!pull_identity(who, pins));
    }
#else
    assert(!pull_session(role[0], relay[0]));
#endif
    assert(recv(relay[1], &byte, 1, MSG_DONTWAIT) == -1 && errno == EAGAIN);
    assert(recv(role[1], &byte, 1, MSG_DONTWAIT) == -1 && errno == EAGAIN);
    assert(!close(relay[1]) && !pull_session(role[0], relay[0]));
    assert(!close(relay[0]) && pull_relay(decimal, idle) == -1);
    assert(!close(role[0]) && !close(role[1]) && !close(idle));
    assert(!close(packet[0]) && !close(packet[1]));
}

static void source_file(void)
{
    const int seals = F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_SEAL;
    int fd = memfd_create("pull-test", MFD_ALLOW_SEALING);
    uint8_t *p, value;
    char path[64];
    int ro;
    assert(fd >= 3 && !ftruncate(fd, ST1_BYTES));
    assert(pull_source(fd) == MAP_FAILED);
    assert(!fcntl(fd, F_ADD_SEALS, seals));
    snprintf(path, sizeof path, "/proc/self/fd/%d", fd);
    ro = open(path, O_RDONLY);
    assert(ro >= 3 && pull_source(ro) == MAP_FAILED && !close(ro));
    p = pull_source(fd);
    assert(p != MAP_FAILED);
    p[0] = 31;
    p[ST1_BYTES - 1] = 47;
    assert(pread(fd, &value, 1, 0) == 1 && value == 31);
    assert(pread(fd, &value, 1, ST1_BYTES - 1) == 1 && value == 47);
    assert(!munmap(p, ST1_BYTES) && !close(fd));
    fd = memfd_create("short", MFD_ALLOW_SEALING);
    assert(fd >= 3 && !ftruncate(fd, ST1_BYTES - 1) && !fcntl(fd, F_ADD_SEALS, seals));
    assert(pull_source(fd) == MAP_FAILED && !close(fd));
}

static void profile(enum st1_mode mode, uint64_t mask)
{
    struct st1 p = {.epoch = 41, .mode = mode}, bad;
    struct sophia_sf_negotiate hello = st1_hello(&p);
    struct sophia_sf_negotiated w = {
        .connection_epoch = 41, .selected_revision = 19, .capabilities = mask | 2
    };
    uint8_t discovery[88] = {
        'S','P','1','D',88, [8]=41, [16]=41, [24]=41, [32]=1, [40]=1,
        [48]=1, [56]=1, [64]=1, [72]=0x80,7, [80]=24
    };
    uint8_t offer[128], q[96] = {
        'S','P','1','Q',96,[8]=41,[16]=41,[24]=41,[32]=9,[40]=1,[48]=1,
        [56]=1,[72]=0x80,7,[76]=24,[80]=0,0xd0,2
    };
    uint8_t r[96] = {
        'S','P','1','R',96,[8]=41,[16]=41,[24]=41,[32]=11,[40]=1,[48]=1,[56]=1
    };
    const struct sophia_sf_resource_status status = {1,41,41,1,1,2,0,0,184320};
    unsigned bit;
    assert(hello.minimum_revision == 19 && hello.maximum_revision == 19);
    assert(hello.required_capabilities == mask);
    bad = p;
    w.selected_revision = 18;
    assert(st1_welcome(&bad, &w));
    w.selected_revision = 19;
    for (bit = 0; bit < 64; ++bit) {
        bad = p;
        w.capabilities ^= UINT64_C(1) << bit;
        assert(st1_welcome(&bad, &w));
        w.capabilities ^= UINT64_C(1) << bit;
        assert(st1_welcome(&bad, &w));
    }
    assert(!st1_welcome(&p, &w));
    bad = p;
    discovery[1] = 'T';
    assert(st1_discover(&bad, discovery, sizeof discovery));
    discovery[1] = 'P';
    assert(!st1_discover(&p, discovery, sizeof discovery));
    assert(!st1_offer(&p, offer) && !memcmp(offer, "SP1O", 4));
    bad = p;
    {
        FILE *file = fopen("spec/golden/sophia-shell-pull-v1.tsv", "rb");
        assert(file);
        vector(file, discovery, sizeof discovery);
        vector(file, offer, sizeof offer);
        vector(file, q, sizeof q);
        vector(file, r, sizeof r);
        assert(fgetc(file) == EOF && !ferror(file));
        assert(!fclose(file));
    }
    q[95] = 1;
    assert(st1_control(&bad, q, sizeof q, 9));
    q[95] = 0;
    bad = p;
    assert(st1_control(&bad, q, sizeof q, 10));
    assert(!st1_control(&p, q, sizeof q, 9) && p.phase == STATUS);
    bad = p;
    assert(st1_control(&bad, r, sizeof r, 11));
    assert(!st1_status(&p, &status));
    bad = p;
    assert(st1_offer(&bad, offer));
    bad = p;
    r[1] = 'T';
    assert(st1_control(&bad, r, sizeof r, 11));
    r[1] = 'P';
    assert(!st1_control(&p, r, sizeof r, 11));
    assert(p.phase == (mode == ST1_FRAMES ? OPEN : RETIRE));
    if (mode == ST1_TRANSFER)
        assert(!st1_retired(&p) && !st1_offer(&p, offer) && p.frame == 2);
}

static void window_profile(void)
{
    struct st1_window w = {
        .state = {.epoch = 41}, .grant = 42, .channel = 43, .name = 7,
        .width = 1920, .height = 512
    }, bad;
    struct st1 panel = {.epoch = 41, .phase = DISCOVERY};
    uint8_t discovery[88] = {
        'S','P','1','D',88,[8]=41,[16]=42,[24]=43,[32]=1,[40]=7,[48]=1,
        [56]=43,[64]=42,[72]=0x80,7,[80]=0,2
    };
    uint8_t offer[128], q[96] = {
        'S','P','1','Q',96,[8]=41,[16]=42,[24]=43,[48]=1,
        [72]=0x80,7,[76]=0,2,[82]=0x3c
    };
    uint8_t r[96] = {'S','P','1','R',96,[8]=41,[16]=42,[24]=43,[48]=1};
    uint8_t status[88] = {
        88,[4]=1,[6]=33,[8]=41,[40]=41,[48]=42,[56]=1,[72]=2,[82]=0x3c
    };
    FILE *file = fopen("spec/golden/sophia-window-pull-v1.tsv", "rb");
    unsigned i, n;
    assert(file);
    vector(file, discovery, sizeof discovery);
    assert(st1_discover(&panel, discovery, sizeof discovery));
    for (i = 8; i < sizeof discovery; i += 8) {
        bad = w;
        discovery[i] ^= 1;
        assert(st1_window_discover(&bad, discovery, sizeof discovery));
        discovery[i] ^= 1;
    }
    assert(!st1_window_discover(&w, discovery, sizeof discovery));
    bad = w;
    bad.state.phase = NEGOTIATING;
    bad.width = UINT32_MAX;
    memset(discovery + 72, 0xff, 4);
    assert(st1_window_discover(&bad, discovery, sizeof discovery));

    for (n = 1; n <= 2; ++n) {
        q[32] = 3 * n - 2;
        status[24] = 3 * n - 1;
        r[32] = 3 * n;
        q[40] = q[56] = r[40] = r[56] = status[32] = status[64] = n;
        assert(!st1_window_offer(&w, n == 1 ? 1 : 4, offer));
        if (n == 2) {
            vector(file, offer, sizeof offer);
            vector(file, q, sizeof q);
            vector(file, r, sizeof r);
        }
        for (i = 0; i < 3; ++i) {
            uint8_t *record = i == 0 ? q : i == 1 ? status : r;
            size_t length = i == 1 ? sizeof status : sizeof q;
            size_t j;
            for (j = 0; j < length; ++j) {
                bad = w;
                record[j] ^= 1;
                assert(st1_window_event(&bad, record, length) && bad.state.phase == FAILED);
                record[j] ^= 1;
            }
            bad = w;
            assert(st1_window_event(&bad, record, length - 1));
            bad = w;
            assert(st1_window_offer(&bad, 4, offer));
            if (i == 1) {
                bad = w;
                assert(st1_window_event(&bad, r, sizeof r));
            }
            assert(!st1_window_event(&w, record, length));
        }
        assert(w.state.phase == AVAILABLE);
    }
    assert(st1_window_offer(&w, 3, offer));
    assert(fgetc(file) == EOF && !ferror(file));
    assert(!fclose(file));
}

int main(void)
{
    protected_session();
    source_file();
    window_profile();
    profile(ST1_TRANSFER, 0x10000781);
    profile(ST1_FRAMES, 0x10040781);
    puts("SP1 protected relay, window and shell vectors, mapped source, exact negotiation, status and release controls OK");
    return 0;
}
