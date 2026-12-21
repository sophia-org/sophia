/* Native-application witness for the disposable operator check. No X and no
 * input injection: it creates two fills and checks what the owner delivers. */
#define _POSIX_C_SOURCE 200809L
#include "sophia_9p_client.h"
#include <errno.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <time.h>

enum { CREATE = 1, FOCUSED, ACK, INPUT, END, RECORD = 24 };
enum { A = 1, B = 2 };
/* 9P reply types. */
enum { RLOPEN = 13, RVERSION = 101, RATTACH = 105, RWALK = 111, RREAD = 117, RWRITE = 119 };

static struct sophia_9p_client wire;
static uint32_t file, serial;
static uint64_t end_ms;

/* Keep typed content and positions out of the log: static reasons only. */
static void die(const char *reason) {
    fprintf(stderr, "\noperator_window_driver status=fail reason=%s\n", reason);
    exit(1);
}

static uint64_t now_ms(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t))
        die("clock");
    return (uint64_t)t.tv_sec * 1000 + (uint64_t)t.tv_nsec / 1000000;
}

static uint32_t le32(const uint8_t *p) {
    return p[0] | (uint32_t)p[1] << 8 | (uint32_t)p[2] << 16 | (uint32_t)p[3] << 24;
}

static void put32(uint8_t *p, uint32_t v) {
    p[0] = (uint8_t)v, p[1] = (uint8_t)(v >> 8), p[2] = (uint8_t)(v >> 16), p[3] = (uint8_t)(v >> 24);
}

/* Wait at most two seconds for one reply. Copies a full record to out. */
static uint32_t settle(struct sophia_9p_handle tag, int type, uint8_t *out) {
    struct sophia_9p_reply r;
    uint64_t limit = now_ms() + 2000;
    uint32_t count;
    int rc;
    if (limit > end_ms)
        limit = end_ms;
    while ((rc = sophia_9p_peek(&wire, &r)) == SOPHIA_9P_AGAIN) {
        struct pollfd p = {wire.fd, POLLIN, 0};
        uint64_t at = now_ms();
        if (at >= limit)
            die("timeout");
        if (sophia_9p_wants_write(&wire))
            p.events |= POLLOUT;
        if (poll(&p, 1, (int)(limit - at)) < 0 && errno != EINTR)
            die("transport");
        if (sophia_9p_service(&wire, 65536))
            die("transport");
    }
    if (rc || r.handle.serial != tag.serial || r.type != type)
        die("reply");
    count = r.count;
    if (out && count == RECORD)
        memcpy(out, r.data, RECORD);
    if (sophia_9p_consume(&wire, tag))
        die("transport");
    return count;
}

static void send_record(uint8_t kind, uint8_t slot, uint32_t at, uint32_t value) {
    uint8_t record[RECORD] = {kind, slot};
    struct sophia_9p_handle tag;
    put32(record + 4, at);
    put32(record + 8, value);
    if (sophia_9p_write(&wire, file, 0, record, RECORD, &tag))
        die("transport");
    if (settle(tag, RWRITE, NULL) != RECORD)
        die("write");
}

/* One owner record. The caller checks the payload, then acknowledges. */
static void event(uint8_t kind, uint8_t slot, uint8_t payload[16]) {
    uint8_t record[RECORD];
    struct sophia_9p_handle tag;
    if (sophia_9p_read(&wire, file, 0, RECORD, &tag))
        die("transport");
    if (settle(tag, RREAD, record) != RECORD)
        die("length");
    serial++;
    if (record[0] != kind)
        die("kind");
    if (record[1] != slot)
        die("slot");
    if (record[2] || record[3])
        die("reserved");
    if (le32(record + 4) != serial)
        die("serial");
    memcpy(payload, record + 8, 16);
}

static void window(uint8_t slot, uint32_t color, const char *name) {
    uint8_t p[16];
    send_record(CREATE, slot, 0, color);
    event(FOCUSED, slot, p);
    if (!le32(p) || !le32(p + 4) || le32(p + 8) || le32(p + 12))
        die("focused");
    /* Session can write a diagnostic and its newline separately. */
    fprintf(stderr, "\noperator_window %s\n", name);
    send_record(ACK, slot, serial, 0);
}

/* Fixed US layout, no modifier held. Only the rows this trial can name. */
static char us_unmodified(uint32_t code) {
    switch (code) {
    case 30: return 'a';
    case 31: return 's';
    case 32: return 'd';
    case 16: return 'q';
    case 44: return 'z';
    default: return 0;
    }
}

int main(int argc, char **argv) {
    static const char *const reason[] = {"key_press", "key_release", "button_press",
                                         "drag_motion", "button_release"};
    const char *stop = getenv("TRIAL_STOP");
    struct sockaddr_un address = {.sun_family = AF_UNIX, .sun_path = "/run/fixture/owner"};
    struct sophia_9p_handle tag;
    const char *name = "surface-v1";
    uint32_t root, held_key = 0;
    uint8_t p[16];
    size_t bytes = sophia_9p_storage_bytes(8192, 4);
    void *storage = malloc(bytes);
    int fd, stop_key, stop_drag, button = 0;
    (void)argv;
    if (!stop)
        stop = "";
    stop_key = !strcmp(stop, "key"), stop_drag = !strcmp(stop, "drag");
    if (*stop && !stop_key && !stop_drag)
        die("stop_mode");
    if (argc > 1)
        die("arguments");
    /* A stop before key up leaves only the cleanup release. A stop before the
     * drag skips the motion and releases at the press, never at -1,0. */
    int last = stop_key ? 2 : 5, up_x = stop_drag ? 12 : -1, up_y = stop_drag ? 34 : 0;
    end_ms = now_ms() + 10000;
    fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (!storage || fd < 0 || connect(fd, (struct sockaddr *)&address, sizeof address))
        die("connect");
    if (sophia_9p_init(&wire, fd, 8192, 4, 4, storage, bytes) || sophia_9p_version(&wire, &tag))
        die("transport");
    settle(tag, RVERSION, NULL);
    if (sophia_9p_attach(&wire, "", "", &tag, &root))
        die("transport");
    settle(tag, RATTACH, NULL);
    if (sophia_9p_walk(&wire, root, &name, 1, &tag, &file))
        die("transport");
    settle(tag, RWALK, NULL);
    if (sophia_9p_lopen(&wire, file, 2, &tag))
        die("transport");
    settle(tag, RLOPEN, NULL);
    window(A, 0xFFC62828u, "A");
    window(B, 0xFFF9A825u, "B");
    /* 0 key down, 1 key up, 2 button down, 3 drag, 4 button up */
    for (int step = 0; step < last; step++) {
        if (stop_drag && step == 3)
            continue; /* Skip motion. The only permitted next event is release. */
        event(INPUT, B, p);
        uint32_t code = le32(p + 4);
        int32_t x = (int32_t)le32(p + 8), y = (int32_t)le32(p + 12);
        int kind = p[2], press = p[3], ok = p[0] == 16 && !p[1];
        switch (step) {
        case 0: /* No earlier key exists, so no modifier can be held. */
            ok = ok && kind == 1 && press == 1 && !x && !y && !held_key && !button &&
                 us_unmodified(code) == 'a';
            held_key = code;
            break;
        case 1:
            ok = ok && kind == 1 && press == 0 && !x && !y && held_key == code;
            held_key = 0;
            break;
        case 2:
            ok = ok && kind == 2 && press == 1 && code == 272 && x == 12 && y == 34 &&
                 !held_key && !button;
            button = 1;
            break;
        case 3: /* The drag must stay with the press even outside the window. */
            ok = ok && kind == 3 && press == 0 && code == 0 && x == -1 && y == 0 && button;
            break;
        case 4:
            ok = ok && kind == 2 && press == 0 && code == 272 && x == up_x && y == up_y && button;
            button = 0;
            break;
        }
        if (!ok)
            die(reason[step]);
        send_record(ACK, B, serial, 0);
    }
    /* Anything but End here is an extra event and fails on its kind. */
    event(END, B, p);
    for (int i = 0; i < 16; i++)
        if (p[i])
            die("end");
    if (held_key || button)
        die("held_at_end");
    send_record(ACK, B, serial, 0);
    fprintf(stderr, "\noperator_window_driver status=pass%s\n",
            stop_key ? " revoked=key" : stop_drag ? " revoked=drag" : "");
    return 0;
}
