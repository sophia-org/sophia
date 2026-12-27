/* Joined test only. A test owner supplies an admitted 9P stream on stdin.
 * Stdout carries software readback, or a second socket in --reconnect. */
#include "sophia_application_client.h"
#include <assert.h>
#include <poll.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static struct sophia_9p_client wire;
static struct sophia_app_client app;
static uint8_t storage[17 * 8192];

static void step(void)
{
    struct pollfd fd = {wire.fd, POLLIN | (sophia_9p_wants_write(&wire) ? POLLOUT : 0), 0};
    assert(poll(&fd, 1, 100) > -1);
    assert(!sophia_9p_service(&wire, 65536));
}

static void handshake(uint8_t kind)
{
    struct sophia_9p_reply r;
    int status;
    while ((status = sophia_9p_peek(&wire, &r)) == SOPHIA_9P_AGAIN)
        step();
    assert(!status && r.type == kind);
    assert(!sophia_9p_consume(&wire, r.handle));
}

static struct sophia_app_result wait_for(enum sophia_app_op op)
{
    struct sophia_app_result r;
    int status;
    while ((status = sophia_app_next(&app, &r)) == SOPHIA_9P_AGAIN)
        step();
    assert(!status && r.op == op);
    return r;
}

static struct sophia_app_record read_record(uint64_t w)
{
    assert(!sophia_app_read(&app, w));
    return wait_for(SOPHIA_APP_READ).record;
}

static void draw(uint32_t width, uint32_t height, unsigned colour)
{
    static const uint8_t palette[][4] = {
        {0x21, 0x48, 0xa5, 255}, {0xce, 0x85, 0x17, 255}, {0x91, 0xbf, 0x38, 255}};
    uint8_t image[40 * 30][4];
    assert(width && height && width <= 40 && height <= 30 && colour < 3);
    for (unsigned i = 0; i < width * height; i++)
        memcpy(image[i], palette[colour], 4);
    assert(fwrite(image, 4, width * height, stdout) == width * height);
}

static void start(int fd)
{
    struct sophia_9p_handle tag;
    uint32_t root;
    assert(!sophia_9p_init(&wire, fd, 8192, 8, 16, storage, sizeof(storage)));
    assert(!sophia_9p_version(&wire, &tag));
    handshake(101);
    assert(!sophia_9p_attach(&wire, "", "", &tag, &root));
    handshake(105);
    assert(!sophia_app_init(&app, &wire, root));
    assert(!sophia_app_open(&app, SOPHIA_APP_MAIN, 0));
    wait_for(SOPHIA_APP_OPEN);
}

/* Drop the original connection with events open and without Retire.
 * The next connection has a fresh admission and no proved image path. */
static void reconnect(uint64_t old)
{
    sophia_app_cancel(&app);
    assert(close(STDIN_FILENO) == 0);
    start(STDOUT_FILENO);
    assert(!sophia_app_open(&app, SOPHIA_APP_EVENTS, old));
    assert(wait_for(SOPHIA_APP_PARTIAL_WALK).walked == 1);
    for (unsigned request = 1; request <= 2; ++request) {
        assert(!sophia_app_create(&app, request, 32, 24));
        wait_for(SOPHIA_APP_WRITE);
        struct sophia_app_record r = read_record(0);
        assert(r.kind == SOPHIA_APP_REFUSED && r.request == request && r.serial == request);
        assert(r.cause == SOPHIA_APP_NO_PIXEL_PATH);
    }
    sophia_app_cancel(&app);
    assert(close(STDOUT_FILENO) == 0);
}

int main(int argc, char **argv)
{
    assert(argc == 1 || (argc == 2 && !strcmp(argv[1], "--reconnect")));
    alarm(15);
    start(STDIN_FILENO);
    assert(!sophia_app_create(&app, 1, 32, 24));
    wait_for(SOPHIA_APP_WRITE);
    struct sophia_app_record first = read_record(0);
    assert(first.kind == SOPHIA_APP_CREATED && first.request == 1);
    uint64_t w = first.window;
    assert(!sophia_app_open(&app, SOPHIA_APP_EVENTS, w));
    wait_for(SOPHIA_APP_OPEN);
    if (argc == 2) {
        reconnect(w);
        return 0;
    }
    /* The owner fixture has only one window. Missing siblings never
     * acquire a fid or disturb the real event file. */
    assert(!sophia_app_open(&app, SOPHIA_APP_LABEL, w + 1));
    assert(wait_for(SOPHIA_APP_PARTIAL_WALK).walked == 1);
    assert(!sophia_app_open(&app, SOPHIA_APP_LABEL, w));
    wait_for(SOPHIA_APP_OPEN);
    assert(!sophia_app_label(&app, w, "colour", "DEMO"));
    wait_for(SOPHIA_APP_WRITE);
    uint32_t width = 0, height = 0;
    unsigned colour = 0;
    uint64_t keyboard = 0, pointer = 0;
    for (;;) {
        struct sophia_app_record e = read_record(w);
        int redraw = 0;
        if (e.kind == SOPHIA_APP_CONFIGURE) {
            assert(e.scale == 120);
            width = e.width;
            height = e.height;
            redraw = 1;
        } else if (e.kind == SOPHIA_APP_FOCUS) {
            keyboard = e.lease;
            assert(!sophia_app_open(&app, SOPHIA_APP_KEYMAP, 0));
            wait_for(SOPHIA_APP_OPEN);
            assert(!sophia_app_pin(&app));
            struct sophia_app_result pin = wait_for(SOPHIA_APP_PIN);
            assert(pin.generation == e.keymap && pin.length == 3);
            assert(!sophia_app_chunk(&app, pin.generation, 0));
            struct sophia_app_result chunk = wait_for(SOPHIA_APP_CHUNK);
            assert(chunk.bytes == 3 && !memcmp(chunk.data, "map", 3));
        } else if (e.kind == SOPHIA_APP_INPUT) {
            if (e.input == SOPHIA_APP_ENTER)
                pointer = e.lease;
            if (e.input == SOPHIA_APP_KEY && e.down && !e.repeat && e.lease == keyboard &&
                e.code == 57)
                colour = 1, redraw = 1;
            if (e.input == SOPHIA_APP_BUTTON && e.down && e.lease == pointer && e.code == 272)
                colour = 2, redraw = 1;
        } else
            assert(e.kind == SOPHIA_APP_CLOSE_REQUESTED);
        if (redraw)
            draw(width, height, colour);
        if (sophia_app_needs_ack(&e)) {
            assert(!sophia_app_ack(&app, w, e.serial));
            wait_for(SOPHIA_APP_WRITE);
        }
        if (e.kind == SOPHIA_APP_CLOSE_REQUESTED)
            break;
    }
    assert(!sophia_app_retire(&app, w));
    wait_for(SOPHIA_APP_WRITE);
    struct sophia_app_record retired = read_record(0);
    assert(retired.kind == SOPHIA_APP_RETIRED && retired.window == w && retired.cause == 1);
    assert(read_record(w).kind == SOPHIA_APP_END);
    sophia_app_cancel(&app);
    return fflush(stdout) == 0 ? 0 : 1;
}
