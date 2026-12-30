/* Opt-in, one-shot Session conformance peer. One bounded RPC at a time. */
#define _GNU_SOURCE
#include "st1/producer.h"
#include "shell_files/internal.h"
#include "sophia_9p_client.h"
#include <errno.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

static struct st1 panel;
static struct sophia_9p_client wire;
static struct sophia_9p_handle handle;
static struct sophia_sf_record event;
static uint8_t storage[65536 * 3], journal[65536];
static uint32_t root, events, submit, ack, control;
static uint64_t offset, sequence;
static size_t cursor, end;
#ifdef SOPHIA_TEST_PULL
#include "pull_source.h"
static uint8_t *source;
static int relay = -1;
#else
static int pixels;
#endif

static void fail(const char *why, int line)
{
    fprintf(stderr, TRANSFER_MAGIC " line %d frame %llu sequence %llu: %s\n", line,
            (unsigned long long)panel.frame, (unsigned long long)sequence, why);
    st1_cancel(&panel);
    exit(1); /* Drop all handles. Never reconnect or reuse a failed loan. */
}
#define CHECK(x) do { if (!(x)) fail(#x, __LINE__); } while (0)

static int connect_path(const char *path)
{
    struct sockaddr_un addr = {.sun_family = AF_UNIX};
    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC | SOCK_NONBLOCK, 0);
    CHECK(fd >= 0 && strlen(path) < sizeof addr.sun_path);
    strcpy(addr.sun_path, path);
    CHECK(!connect(fd, (struct sockaddr *)&addr, sizeof addr));
    return fd;
}

static struct ucred peer(int fd)
{
    struct ucred id;
    socklen_t size = sizeof id;
    CHECK(!getsockopt(fd, SOL_SOCKET, SO_PEERCRED, &id, &size) && size == sizeof id);
    CHECK(id.uid == geteuid() && id.pid > 0);
    return id;
}

static void wait_io(int fd, short mask)
{
    struct pollfd p = {fd, mask, 0};
    CHECK(poll(&p, 1, 5000) == 1 && (p.revents & mask));
}

static uint32_t rpc(int queued, uint8_t type)
{
    struct sophia_9p_reply r;
    int result;
    CHECK(!queued);
    for (;;) {
        CHECK(!sophia_9p_service(&wire, 65536));
        result = sophia_9p_peek(&wire, &r);
        if (result != SOPHIA_9P_AGAIN)
            break;
        wait_io(wire.fd, POLLIN | (sophia_9p_wants_write(&wire) ? POLLOUT : 0));
    }
    CHECK(!result && r.handle.serial == handle.serial && r.handle.slot == handle.slot);
    if (r.type == 7)
        fprintf(stderr, "9P error %u expecting %u\n", r.error, type);
    CHECK(r.type == type);
    if (type == 117) {
        CHECK(cursor == end && r.count && r.count <= sizeof journal);
        memcpy(journal, r.data, r.count);
        end = r.count;
        cursor = 0;
    }
    CHECK(!sophia_9p_consume(&wire, handle));
    return r.count;
}

static uint32_t open_file(const char *name, uint32_t flags)
{
    uint32_t fid;
    CHECK(rpc(sophia_9p_walk(&wire, root, &name, 1, &handle, &fid), 111) == 1);
    rpc(sophia_9p_lopen(&wire, fid, flags, &handle), 13);
    return fid;
}

static void put(uint32_t fid, const uint8_t *bytes, size_t length)
{
    CHECK(rpc(sophia_9p_write(&wire, fid, 0, bytes, length, &handle), 119) == length);
}

/* ST1 shares the ordinary journal sequence and cumulative ACK. Preserve
 * unread records across writes, including returns for an older frame. */
static void next(uint16_t expected)
{
    for (;;) {
        uint8_t receipt[16], *b;
        size_t n;
        int transfer_event, done;
        if (cursor == end)
            offset += rpc(sophia_9p_read(&wire, events, offset, 65500, &handle), 117);
        CHECK(end - cursor >= 8);
        b = journal + cursor;
        transfer_event = !memcmp(b, TRANSFER_MAGIC, 3);
        n = sf_get(b + (transfer_event ? 4 : 0), 4);
        CHECK(n >= 8 && n <= end - cursor);
        sequence++;
        if (transfer_event) {
            CHECK(!expected && !st1_control(&panel, b, n, sequence));
            done = 1;
        } else {
            /* r13 selects only the SFT and extended receipt layouts. */
            uint16_t kind = (uint16_t)sf_get(b + 6, 2);
            int frame = panel.mode == ST1_FRAMES && panel.frame &&
                (kind == SOPHIA_SF_SUBMITTED ||
                 (kind >= SOPHIA_SFT_OPENED && kind <= SOPHIA_SFT_OUTCOME));
            CHECK(!sophia_sf_decode_revision(b, n, frame ? SOPHIA_SFT_REVISION : 8, &event));
            CHECK(event.header.epoch == panel.epoch && event.header.sequence == sequence);
            done = event.header.kind == expected;
            if (event.header.kind == SOPHIA_SF_RESOURCE_RELEASED)
                CHECK(!st1_return(&panel, &event.value.resource_released));
            else if (event.header.kind == SOPHIA_SF_RESOURCE_STATUS)
                CHECK(done && !st1_status(&panel, &event.value.resource_status));
            else if (frame && kind != SOPHIA_SF_SUBMITTED)
                CHECK(done && !st1_frame_event(&panel, &event));
            else
                CHECK(done || event.header.kind == SOPHIA_SF_OBJECT_PUBLISHED);
        }
        cursor += n;
        CHECK(!sophia_sf_ack_encode(receipt, panel.epoch, sequence));
        put(ack, receipt, sizeof receipt);
        if (done)
            return;
    }
}

static void candidate(struct sophia_sf_record *record, uint64_t id)
{
    uint8_t bytes[512], commit[24];
    size_t length;
    uint32_t fid;
    record->header.epoch = panel.epoch;
    record->header.submission = id;
    if (panel.mode == ST1_FRAMES && panel.frame) {
        CHECK(st1_frame_layout(record));
        CHECK(!sophia_sf_encode_revision(bytes, sizeof bytes, SOPHIA_SFT_REVISION, record, &length));
    } else
        CHECK(!sophia_sf_encode(bytes, sizeof bytes, record, &length));
    CHECK(!sophia_sf_submit_encode(commit, panel.epoch, id, (uint32_t)length));
    fid = open_file("transaction", 2);
    put(fid, bytes, length);
    put(submit, commit, sizeof commit);
    next(SOPHIA_SF_SUBMITTED);
    CHECK(event.value.submitted.submission_id == id &&
          event.value.submitted.candidate_kind == record->header.kind);
    rpc(sophia_9p_clunk(&wire, fid, &handle), 121);
}

static void start(char *path)
{
    uint32_t auth;
#ifndef SOPHIA_TEST_PULL
    char *base = strrchr(path, '/');
    struct ucred b;
#endif
    struct sophia_sf_record record = {0};
    const struct sophia_sf_allocation_result *r = &event.value.allocation_result;
    int fd = connect_path(path);
#ifdef SOPHIA_TEST_PULL
    if (relay >= 0)
        CHECK(pull_session(fd, relay));
    else
        (void)peer(fd);
#else
    struct ucred a = peer(fd);
#endif
    CHECK(!sophia_9p_init(&wire, fd, 65536, 1, 10, storage, sizeof storage));
    rpc(sophia_9p_version(&wire, &handle), 101);
    rpc(sophia_9p_auth(&wire, "", "", &handle, &auth), 103);
    rpc(sophia_9p_attach_with_afid(&wire, auth, "", "", &handle, &root), 105);
    events = open_file("events", 0);
    submit = open_file("submit", 1);
    ack = open_file("ack", 1);
    record.header.kind = SOPHIA_SF_NEGOTIATE;
    record.value.negotiate = st1_hello(&panel);
    candidate(&record, 1);
    next(SOPHIA_SF_NEGOTIATED);
    CHECK(!st1_welcome(&panel, &event.value.negotiated));
#ifndef SOPHIA_TEST_PULL
    CHECK(base && (size_t)(base + 1 - path) + sizeof "pixel-v1.sock" <= sizeof(((struct sockaddr_un *)0)->sun_path));
    strcpy(base + 1, "pixel-v1.sock");
    pixels = connect_path(path);
    b = peer(pixels);
    CHECK(a.pid == b.pid && a.uid == b.uid && a.gid == b.gid);
#endif
    record.header.kind = SOPHIA_SF_ALLOCATION_REQUEST;
    record.value.allocation_request = (struct sophia_sf_allocation_request){
        .transaction = 1000002, .grant_connection_epoch = panel.epoch,
        .grant_content_epoch = panel.epoch, .output_id = 1, .output_generation = 1,
        .allocation_request_id = 1, .operation = 1, .role = 1, .edge = 1,
        .desired_width = ST1_WIDTH, .desired_height = ST1_HEIGHT};
    candidate(&record, 2);
    next(SOPHIA_SF_ALLOCATION_RESULT);
    CHECK(r->transaction == 1000002 && r->grant_connection_epoch == panel.epoch &&
          r->grant_content_epoch == panel.epoch && r->allocation_request_id == 1 &&
          r->status == 1 && !r->reason && r->output_id == 1 && r->output_generation == 1 &&
          r->allocation_id == 1 && r->allocation_generation == 1 && r->scale_generation == 1 &&
          r->scale_numerator == 1 && r->scale_denominator == 1 &&
          !r->pixel_x && !r->pixel_y && r->pixel_width == ST1_WIDTH && r->pixel_height == ST1_HEIGHT);
    control = open_file(TRANSFER_FILE, 2);
    rpc(sophia_9p_read(&wire, control, 0, 65500, &handle), 117);
    CHECK(!st1_discover(&panel, journal, end));
    cursor = end;
}

static void frame_transaction(uint16_t expected)
{
    struct sophia_sf_record record;
    CHECK(!st1_frame_request(&panel, &record));
    candidate(&record, record.header.submission);
    next(expected);
    if (expected == SOPHIA_SFT_OUTCOME)
        next(expected);
}

static void paint(uint8_t *image)
{
    size_t i;
    for (i = 0; i < ST1_BYTES / 4; i++) {
        uint64_t m = ((panel.frame << 32) | i) * UINT64_C(0x9e3779b97f4a7c15);
        sf_put(image + 4*i, (m ^ (m >> 29)) | 0xff000000u, 4);
    }
}

static void draw(void)
{
    struct sophia_sf_record record = {0};
    uint8_t offer[128];
#ifndef SOPHIA_TEST_PULL
    static uint8_t stream[16 + ST1_BYTES];
    size_t i;
#endif
    CHECK(!st1_offer(&panel, offer));
#ifdef SOPHIA_TEST_PULL
    paint(source);
#endif
    put(control, offer, sizeof offer);
    next(0);
#ifdef SOPHIA_TEST_PULL
    CHECK(panel.phase == STATUS);
#else
    CHECK(panel.phase == SENDING);
    sf_put(stream, panel.frame, 8);
    sf_put(stream + 8, ST1_BYTES, 8);
    paint(stream + 16);
    i = 0;
    while (i < sizeof stream) {
        ssize_t sent = send(pixels, stream + i, sizeof stream - i, MSG_NOSIGNAL);
        if (sent < 0 && (errno == EAGAIN || errno == EWOULDBLOCK))
            wait_io(pixels, POLLOUT);
        else {
            CHECK(sent > 0);
            i += (size_t)sent;
        }
    }
    CHECK(!st1_sent(&panel, i - 16));
#endif
    next(SOPHIA_SF_RESOURCE_STATUS);
    next(0);
    if (panel.mode == ST1_FRAMES) {
        if (panel.frame == 1)
            frame_transaction(SOPHIA_SFT_OPENED);
        frame_transaction(SOPHIA_SFT_OUTCOME);
        return;
    }
    CHECK(panel.phase == RETIRE);
    record.header.kind = SOPHIA_SF_RESOURCE_RETIRE;
    record.value.resource_retire = (struct sophia_sf_resource_retire){
        1000002 + panel.frame, panel.epoch, panel.epoch, panel.frame, 1};
    candidate(&record, panel.frame + 2);
    CHECK(!st1_retired(&panel));
}

static uint64_t number(char *s, char separator, char **after)
{
    char *p;
    unsigned long long n;
    errno = 0;
    CHECK(*s >= '1' && *s <= '9');
    n = strtoull(s, &p, 10);
    CHECK(!errno && *p == separator);
    *after = p + 1;
    return n;
}

static void gate(const char *state, const char *command)
{
    char line[16];
    CHECK(puts(state) >= 0 && !fflush(stdout));
    if (command)
        CHECK(fgets(line, sizeof line, stdin) && !strcmp(line, command));
}

int main(int argc, char **argv)
{
    char line[256], path[sizeof(((struct sockaddr_un *)0)->sun_path)], *start_path, *space, *tail;
    uint64_t frames;
#ifdef SOPHIA_TEST_PULL
    uint64_t fd;
    CHECK(argc >= 3 && argc <= 5 && !strcmp(argv[1], "--pull"));
    fd = number(argv[2], 0, &tail);
    CHECK(fd >= 3 && fd <= INT_MAX);
    if (argc >= 4 && !strcmp(argv[3], "--protected")) {
        relay = pull_relay(getenv("SOPHIA_LAUNCH_AUTH_FD"), (int)fd);
        CHECK(relay >= 3);
        --argc;
        ++argv;
    }
    source = pull_source((int)fd);
    CHECK(source != MAP_FAILED && !close((int)fd));
    argc -= 2;
    argv += 2;
#endif
    CHECK(argc == 1 || (argc == 2 && !strcmp(argv[1], "--frames")));
    panel.mode = argc == 2 ? ST1_FRAMES : ST1_TRANSFER;
    alarm(30);
    CHECK(fgets(line, sizeof line, stdin));
    panel.epoch = number(line, ' ', &start_path);
    space = strchr(start_path, ' ');
    CHECK(*start_path == '/' && space && (size_t)(space - start_path) < sizeof path);
    *space = 0;
    strcpy(path, start_path);
    frames = number(space + 1, '\n', &tail);
    CHECK(!*tail && frames <= UINT32_MAX);
    CHECK(panel.mode == ST1_TRANSFER || frames == 2);
    start(path);
    gate("ready", "go\n");
    while (panel.frame < frames)
        draw();
    if (panel.mode == ST1_FRAMES) {
        frame_transaction(SOPHIA_SFT_CLOSED);
        if (!panel.returned)
            next(SOPHIA_SF_RESOURCE_RELEASED);
        CHECK(panel.phase == CLOSED && panel.returned == 1);
    }
    gate("settled", NULL);
    while (panel.mode == ST1_TRANSFER && panel.returned < frames)
        next(SOPHIA_SF_RESOURCE_RELEASED);
    CHECK(cursor == end);
    gate("returned", "exit\n");
    sophia_9p_close(&wire);
#ifdef SOPHIA_TEST_PULL
    CHECK(!munmap(source, ST1_BYTES));
#else
    close(pixels);
#endif
    close(wire.fd);
    return 0;
}
