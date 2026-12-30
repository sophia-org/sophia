/* Linux test only. The issuer supplies an admitted stream on stdin and
 * a private endpoint directory. No launch, display or fallback. */
#define _GNU_SOURCE
#include "sophia_application_client.h"
#include "sophia_image_producer.h"
#include "shared_memory/producer.h"
#include <fcntl.h>
#include <inttypes.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

static struct sophia_9p_client wire;
static struct sophia_app_client app;
static unsigned char storage[17 * 8192];
static struct sm_px_producer a, b, reused;
static struct sm_px_kept kept;
static uint64_t window;
static int image = -1;

static void fail(const char *reason)
{
    fprintf(stderr, "C joined rings: %s\n", reason);
    exit(1);
}

#define CHECK(test) do { if (!(test)) fail(#test); } while (0)

static void service(void)
{
    struct pollfd p = {wire.fd, POLLIN | (sophia_9p_wants_write(&wire) ? POLLOUT : 0), 0};
    CHECK(poll(&p, 1, 100) >= 0);
    CHECK(!sophia_9p_service(&wire, 65536));
}

static void handshake(uint8_t kind)
{
    int status;
    struct sophia_9p_reply r;
    while ((status = sophia_9p_peek(&wire, &r)) == SOPHIA_9P_AGAIN)
        service();
    CHECK(!status && r.type == kind);
    CHECK(!sophia_9p_consume(&wire, r.handle));
}

static struct sophia_app_result wait_for(enum sophia_app_file file, enum sophia_app_op op)
{
    struct sophia_app_result r;
    int status;
    while ((status = sophia_app_next(&app, &r)) == SOPHIA_9P_AGAIN)
        service();
    CHECK(!status && r.file == file && r.op == op);
    return r;
}

static void open_file(enum sophia_app_file file)
{
    CHECK(!sophia_app_open(&app, file, window));
    wait_for(file, SOPHIA_APP_OPEN);
}

static struct sophia_app_result pixel(enum sophia_app_file file)
{
    CHECK(!sophia_app_read_pixel(&app, file, window));
    return wait_for(file, SOPHIA_APP_READ);
}

static void send_pixel(enum sophia_app_file file, const unsigned char *bytes, size_t n)
{
    CHECK(!sophia_app_write_pixel(&app, file, window, bytes, n));
    wait_for(file, SOPHIA_APP_WRITE);
}

static void no_source(void)
{
    struct pollfd p = {image, POLLIN, 0};
    CHECK(poll(&p, 1, 0) == 0);
}

static void bind_fresh(struct sm_px_producer *p, struct sophia_app_result grant)
{
    struct pollfd fd = {image, POLLIN, 0};
    CHECK(poll(&fd, 1, 2000) == 1 && fd.revents == POLLIN);
    unsigned char source[72], mapped[56];
    struct iovec iov = {source, sizeof source};
    union { struct cmsghdr align; unsigned char bytes[CMSG_SPACE(sizeof(int))]; } ctrl;
    struct msghdr msg = {.msg_iov = &iov, .msg_iovlen = 1, .msg_control = ctrl.bytes,
                         .msg_controllen = sizeof ctrl.bytes};
    CHECK(recvmsg(image, &msg, MSG_CMSG_CLOEXEC | MSG_DONTWAIT) == 72);
    CHECK(!(msg.msg_flags & (MSG_TRUNC | MSG_CTRUNC)));
    struct cmsghdr *c = CMSG_FIRSTHDR(&msg);
    CHECK(c && c->cmsg_level == SOL_SOCKET && c->cmsg_type == SCM_RIGHTS);
    CHECK(c->cmsg_len == CMSG_LEN(sizeof(int)) && !CMSG_NXTHDR(&msg, c));
    int handle;
    memcpy(&handle, CMSG_DATA(c), sizeof handle);
    CHECK(!sm_px_bind_fd(p, grant.data, grant.bytes, source, sizeof source, handle, mapped));
    send_pixel(SOPHIA_APP_PIXEL_RING, mapped, sizeof mapped);
    struct sophia_app_result ready = pixel(SOPHIA_APP_PIXEL_RING);
    CHECK(!sm_px_ready(p, ready.data, ready.bytes));
}

static int paint(void *context, unsigned char *pixels, size_t bytes)
{
    unsigned frame = *(const unsigned *)context;
    if (bytes != 810 * 528 * 4)
        return 0;
    for (unsigned y = 0; y < 528; ++y) {
        for (unsigned x = 0; x < 810; ++x) {
            *pixels++ = (unsigned char)(x + 17 * frame);
            *pixels++ = (unsigned char)(y + 31 * frame);
            *pixels++ = (unsigned char)(x + y + 47 * frame);
            *pixels++ = 255;
        }
    }
    return 1;
}

static struct sm_px_record receive_frame(struct sm_px_producer *p)
{
    struct sophia_app_result answer = pixel(SOPHIA_APP_FRAMES);
    struct sm_px_record r;
    CHECK(!sm_px_receipt(p, answer.data, answer.bytes, &r));
    return r;
}

static void show(struct sm_px_producer *p, unsigned number, unsigned generation)
{
    unsigned char offer[80];
    CHECK(!sm_px_draw_mapped(p, 1, number, paint, &number, offer));
    CHECK(p->slot[1].generation == generation);
    send_pixel(SOPHIA_APP_FRAMES, offer, sizeof offer);
    struct sm_px_record r = receive_frame(p);
    CHECK(r.kind == PX_OUTCOME && r.value[PX_FRAME] == number && r.value[PX_RESULT] == 4);
    r = receive_frame(p);
    CHECK(r.kind == PX_RELEASED && r.value[PX_RING] == p->ring &&
          r.value[PX_SLOT] == 1 && r.value[PX_SLOT_GENERATION] == generation);
    r = receive_frame(p);
    CHECK(r.kind == PX_PRESENTED && r.value[PX_FRAME] == number && r.value[PX_RESULT] == 1);
    fprintf(stderr, "DEMO frame %u ring %" PRIu64 " slot 1 generation %u Accepted Released Shown\n",
            number, p->ring, generation);
}

static struct sophia_app_result connect_channel(const char *dir)
{
    struct sophia_9p_handle tag;
    uint32_t root;
    CHECK(!sophia_9p_init(&wire, STDIN_FILENO, 8192, 8, 16, storage, sizeof storage));
    CHECK(!sophia_9p_version(&wire, &tag));
    handshake(101);
    CHECK(!sophia_9p_attach(&wire, "", "", &tag, &root));
    handshake(105);
    CHECK(!sophia_app_init(&app, &wire, root));
    CHECK(!sophia_app_accept_stall_and_session_loss_v2(&app));
    open_file(SOPHIA_APP_PIXEL_CHANNEL);
    struct sophia_app_result settings = pixel(SOPHIA_APP_PIXEL_CHANNEL);
    unsigned char hello[40];
    /* Two producers inherit the same settings. The connection sends one Hello. */
    CHECK(!sm_px_accept_stall_and_session_loss_v2(&a, settings.data, settings.bytes, hello));
    CHECK(!sm_px_accept_stall_and_session_loss_v2(&b, settings.data, settings.bytes, hello));
    char leaf[65] = {0};
    memcpy(leaf, a.channel.endpoint, a.channel.value[PX_ENDPOINT_LENGTH]);
    int fd = open(dir, O_DIRECTORY | O_CLOEXEC | O_RDONLY);
    CHECK(fd >= 0);
    CHECK(!sophia_ip_connect(fd, leaf, &image));
    close(fd);
    CHECK(send(image, hello, sizeof hello, MSG_DONTWAIT | MSG_NOSIGNAL) == 40);
    return pixel(SOPHIA_APP_PIXEL_CHANNEL);
}

static struct sm_px_configure create(void)
{
    open_file(SOPHIA_APP_MAIN);
    CHECK(!sophia_app_create(&app, 1, 540, 352));
    wait_for(SOPHIA_APP_MAIN, SOPHIA_APP_WRITE);
    CHECK(!sophia_app_read(&app, 0));
    struct sophia_app_record r = wait_for(SOPHIA_APP_MAIN, SOPHIA_APP_READ).record;
    CHECK(r.kind == SOPHIA_APP_CREATED && r.request == 1);
    window = r.window;
    open_file(SOPHIA_APP_LABEL);
    CHECK(!sophia_app_label(&app, window, "focus-demo", "DEMO"));
    wait_for(SOPHIA_APP_LABEL, SOPHIA_APP_WRITE);
    open_file(SOPHIA_APP_EVENTS);
    CHECK(!sophia_app_read(&app, window));
    r = wait_for(SOPHIA_APP_EVENTS, SOPHIA_APP_READ).record;
    CHECK(r.kind == SOPHIA_APP_CONFIGURE && r.width == 540 && r.height == 352 && r.scale == 180);
    CHECK(!sophia_app_ack(&app, window, r.serial));
    wait_for(SOPHIA_APP_EVENTS, SOPHIA_APP_WRITE);
    open_file(SOPHIA_APP_PIXEL_RING);
    open_file(SOPHIA_APP_FRAMES);
    return (struct sm_px_configure){window, r.serial, r.width, r.height, r.scale};
}

static void reuse_a(struct sm_px_configure config)
{
    unsigned char command[96];
    unsigned char *old = a.mapping;
    CHECK(!sm_px_begin_return(&a, command));
    send_pixel(SOPHIA_APP_PIXEL_RING, command, 56);
    struct sophia_app_result r = pixel(SOPHIA_APP_PIXEL_RING);
    CHECK(!sm_px_finish_return(&a, r.data, r.bytes, &kept));
    CHECK(!a.mapping && kept.source.mapping == old);
    CHECK(!sm_px_claim(&kept, &b, config, 9, 810 * 528 * 4, command));
    send_pixel(SOPHIA_APP_PIXEL_RING, command, 96);
    r = pixel(SOPHIA_APP_PIXEL_RING);
    if (sm_px_claim_granted(&kept, r.data, r.bytes))
        fail("joined handoff: Stale");
    r = pixel(SOPHIA_APP_PIXEL_RING);
    CHECK(!sm_px_claim_ready(&kept, r.data, r.bytes, &reused));
    CHECK(reused.mapping == old && kept.source.mapping == NULL);
    no_source();
    CHECK(!sm_px_replace(&b, &reused));
    show(&reused, 4, 6);
}

int main(int argc, char **argv)
{
    CHECK(argc == 3);
    int budget = !strcmp(argv[1], "--joined-budget-v2");
    CHECK(budget || !strcmp(argv[1], "--joined-rings-v2"));
    alarm(15);
    struct sophia_app_result ready = connect_channel(argv[2]);
    struct sm_px_configure config = create();
    unsigned char request[96];
    CHECK(!sm_px_request(&a, ready.data, ready.bytes, config, 7, 3, request));
    send_pixel(SOPHIA_APP_PIXEL_RING, request, sizeof request);
    bind_fresh(&a, pixel(SOPHIA_APP_PIXEL_RING));
    show(&a, 1, 2);
    CHECK(!sm_px_request_growth(&b, ready.data, ready.bytes, config, 8, 3, request));
    send_pixel(SOPHIA_APP_PIXEL_RING, request, sizeof request);
    struct sophia_app_result r = pixel(SOPHIA_APP_PIXEL_RING);
    struct sm_px_record reply;
    CHECK(sm_px_decode_version(PX_V2, PX_APP, PX_EVENT, r.data, r.bytes, &reply));
    if (budget) {
        if (reply.kind != PX_REFUSED || reply.value[PX_REASON] != 1 || reply.value[PX_RING])
            fail("expected pre-grant RingRefused 1");
        int retry = 0;
        CHECK(!sm_px_retry_exact(&b, r.data, r.bytes, 9, &retry, request) && retry);
        no_source();
        fprintf(stderr, "DEMO request 8 RingRefused 1 before grant\n");
    } else {
        CHECK(reply.kind == PX_GRANTED && reply.value[PX_REQUEST_NUMBER] == 8 &&
              !reply.value[PX_REUSED]);
    }
    show(&a, 2, 4);
    if (budget) {
        send_pixel(SOPHIA_APP_PIXEL_RING, request, sizeof request);
        r = pixel(SOPHIA_APP_PIXEL_RING);
    }
    bind_fresh(&b, r);
    CHECK(!sm_px_replace(&a, &b));
    show(&b, 3, 2);
    if (!budget)
        reuse_a(config);
    no_source();
    CHECK(!sophia_app_retire(&app, window));
    wait_for(SOPHIA_APP_MAIN, SOPHIA_APP_WRITE);
    CHECK(!sophia_app_read(&app, 0));
    struct sophia_app_record end = wait_for(SOPHIA_APP_MAIN, SOPHIA_APP_READ).record;
    CHECK(end.kind == SOPHIA_APP_RETIRED && end.window == window && end.cause == 1);
    sm_px_drop(&reused);
    sm_px_drop_kept(&kept);
    sm_px_drop(&b);
    sm_px_drop(&a);
    sophia_app_cancel(&app);
    close(image);
    printf("DEMO joined %s 810x528 Accepted Released Shown Retired\n", budget ? "budget 3" : "rings 4");
    return 0;
}
