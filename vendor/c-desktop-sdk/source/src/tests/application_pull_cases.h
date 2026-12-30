/* The same scripted 9P root as the ordinary application client tests. */
#include "application_pull/pull.h"
#include <fcntl.h>
#include <sys/mman.h>

static void read_pixel(uint64_t window, const uint8_t *bytes, size_t n)
{
    enum sophia_app_file file = window ? SOPHIA_APP_PULL : SOPHIA_APP_PIXEL_CHANNEL;
    assert(!sophia_app_read_pixel(&app, file, window));
    take(116);
    assert(!get(request + 11, 8) && get(request + 19, 4) == (window ? 96 : 160));
    data(bytes, n);
    complete(SOPHIA_APP_READ);
    assert(out.bytes == n && !memcmp(out.data, bytes, n));
}

static void configure(unsigned serial, unsigned width)
{
    uint8_t event[48] = {'S','A','W','1',1,[36]=2,[40]=120};
    event[8] = serial;
    event[32] = width;
    record(0xab, event);
    assert(!sophia_app_ack(&app, 0xab, serial));
    take(118);
    assert(sophia_app_open(&app, SOPHIA_APP_PULL, 0xab));
    written(48);
}

static void packet(int side, const uint8_t *d, int fd, unsigned count, size_t bytes)
{
    int rights[2] = {fd, fd};
    union { struct cmsghdr align; char b[CMSG_SPACE(sizeof rights)]; } space;
    struct iovec v = {(void *)d, bytes};
    struct msghdr msg = {.msg_iov = &v, .msg_iovlen = 1};
    if (count) {
        msg.msg_control = space.b;
        msg.msg_controllen = CMSG_SPACE(sizeof(int) * count);
        struct cmsghdr *h = CMSG_FIRSTHDR(&msg);
        h->cmsg_level = SOL_SOCKET;
        h->cmsg_type = SCM_RIGHTS;
        h->cmsg_len = CMSG_LEN(sizeof(int) * count);
        memcpy(CMSG_DATA(h), rights, sizeof(int) * count);
    }
    assert(sendmsg(side, &msg, 0) == (ssize_t)bytes);
}

static int fill(void *arg, unsigned char *pixels, size_t bytes)
{
    memset(pixels, *(unsigned *)arg, bytes);
    return 1;
}

static void frame(struct sophia_pull *p, int fd, unsigned n, int skip_q)
{
    uint8_t q[96] = {'S','P','1','Q',96,[8]=41,[16]=42,[24]=43,[48]=1,[76]=2};
    uint8_t status[88] = {88,[4]=1,[6]=33,[8]=41,[40]=41,[48]=42,[56]=1};
    uint8_t r[96] = {'S','P','1','R',96,[8]=41,[16]=42,[24]=43,[48]=1};
    struct sm_px_configure c = {0xab,n,5-n,2,120};
    unsigned char pixels[32];
    unsigned bytes = c.width * 8;
    assert(!sophia_pull_draw(p, c, fill, &n));
    take(118);
    const uint8_t *o = request + 23;
    assert(!memcmp(o, "SP1O", 4) && get(o + 4, 4) == 128);
    assert(get(o + 32, 8) == n && get(o + 40, 8) == 1 && get(o + 48, 8) == n);
    assert(get(o + 56, 8) == 0xab && get(o + 88, 8) == n);
    assert(get(o + 96, 4) == c.width && get(o + 104, 4) == 4*c.width);
    assert(pread(fd, pixels, bytes, 0) == (ssize_t)bytes);
    for (unsigned i = 0; i < bytes; ++i)
        assert(pixels[i] == n);
    written(128);
    unsigned seq = p->loan.sequence;
    if (!skip_q)
        q[32] = ++seq;
    status[24] = ++seq;
    r[32] = ++seq;
    q[40] = q[56] = status[32] = status[64] = r[40] = r[56] = n;
    q[72] = c.width;
    q[80] = bytes;
    if (!skip_q) {
        read_pixel(0xab, q, sizeof q);
        assert(!sophia_pull_event(p, &out));
    } else {
        struct st1_window bad = p->loan;
        status[72] = 2;
        status[80] = bytes;
        assert(st1_window_event(&bad, status, sizeof status));
        status[80] = 0;
    }
    if (n == 1) {
        configure(2, 3);
        status[72] = 4;
        status[74] = r[88] = 11;
    } else {
        status[72] = 2;
        status[80] = bytes;
    }
    if (skip_q) {
        const unsigned fields[] = {8, 16, 24, 32, 40, 48, 56, 64, 72, 74, 76, 80};
        for (size_t i = 0; i < sizeof fields / sizeof fields[0]; ++i) {
            struct st1_window bad = p->loan;
            status[fields[i]] ^= 1;
            assert(st1_window_event(&bad, status, sizeof status));
            status[fields[i]] ^= 1;
        }
    }
    read_pixel(0xab, status, sizeof status);
    assert(!sophia_pull_event(p, &out));
    assert(sophia_pull_draw(p, (struct sm_px_configure){0xab,2,3,2,120}, fill, &n));
    read_pixel(0xab, r, sizeof r);
    struct st1_window bad = p->loan;
    r[88] ^= 11;
    assert(st1_window_event(&bad, r, sizeof r));
    assert(!sophia_pull_event(p, &out) && p->loan.state.phase == AVAILABLE);
}

enum fault { CLEAN, MISSING, EXTRA, SHORT, UNSEALED, WRONG_LENGTH, CROSS, DIFFERENT };
static void exercise(enum fault fault, int skip_q)
{
    struct sophia_pull p = {0};
    int side[2];
    uint8_t hello[40], got[41], channel[160] = {
        'S','A','W','1',1,[8]=1,[16]=41,[24]=42,[32]=43,[40]=32,[48]=64,
        [56]=4,[60]=2,[64]=2,[68]=50,[72]=50,[76]=1,[80]='p'
    };
    uint8_t ready[160] = {'S','A','W','1',2,[8]=2,[16]=43};
    uint8_t created[48] = {'S','A','W','1',2,[8]=1,[16]=1};
    uint8_t d[88] = {'S','P','1','D',88,[8]=41,[16]=42,[24]=43,[32]=1,
                     [40]=0xab,[48]=1,[56]=43,[64]=42,[72]=4,[80]=2};
    start();
    assert(sophia_app_accept_stall_and_session_loss_v2(&app));
    assert(sophia_app_open(&app, SOPHIA_APP_FRAMES, 0xab));
    assert(sophia_app_open(&app, SOPHIA_APP_PIXEL_RING, 0xab));
    opened(SOPHIA_APP_PIXEL_CHANNEL, 0, "pixel-channel-pull-v1", 0);
    read_pixel(0, channel, sizeof channel);
    assert(!sophia_pull_hello(&p, &app, &out, hello));
    assert(!socketpair(AF_UNIX, SOCK_SEQPACKET, 0, side));
    assert(!sophia_pull_send(&p, side[0], hello));
    assert(recv(side[1], got, sizeof got, 0) == 40 && !memcmp(hello, got, 40));
    assert(got[4] == 19 && got[6] == 1 && got[8] == 3 &&
           get(got + 16, 8) == 41 && get(got + 24, 8) == 43);
    assert(sophia_app_create(&app, 1, 540, 352));
    read_pixel(0, ready, sizeof ready);
    create(1);
    memcpy(created + 24, "00000000000000ab", 16);
    record(0, created);
    opened(SOPHIA_APP_EVENTS, 0xab, "events", 2);
    configure(1, 4);
    int fd = memfd_create("app-pull", MFD_ALLOW_SEALING);
    assert(fd >= 0 && !ftruncate(fd, fault == WRONG_LENGTH ? 31 : 32));
    if (fault != UNSEALED)
        assert(!fcntl(fd, F_ADD_SEALS, F_SEAL_SHRINK | F_SEAL_GROW | F_SEAL_SEAL));
    if (fault == CROSS)
        d[40]++;
    packet(side[1], d, fd, fault == MISSING ? 0 : fault == EXTRA ? 2 : 1, fault == SHORT ? 87 : 88);
    int result = sophia_pull_receive(&p, 0xab);
    if (fault == CLEAN || fault == DIFFERENT) {
        assert(!result && !p.mapping);
        opened(SOPHIA_APP_PULL, 0xab, "pixel-pull-v1", 2);
        if (fault == DIFFERENT)
            d[16]++;
        read_pixel(0xab, d, sizeof d);
        result = sophia_pull_bind(&p, &out);
        if (fault == CLEAN) {
            assert(!result && p.mapping);
            frame(&p, fd, 1, skip_q);
            assert(!sophia_pull_fits(&p, (struct sm_px_configure){0xab,2,5,2,120}));
            frame(&p, fd, 2, 0);
        } else
            assert(result && !p.mapping);
    } else
        assert(result && !p.mapping);
    sophia_pull_drop(&p);
    assert(!close(side[0]) && !close(side[1]) && !close(fd));
    stop();
}

int main(void)
{
    alarm(10);
    for (int i = CLEAN; i <= DIFFERENT; ++i)
        exercise(i, 0);
    exercise(CLEAN, 1);
    puts("application pull: Hello19, ACK, sealed source, supersession, reuse and refusals passed");
    return 0;
}
