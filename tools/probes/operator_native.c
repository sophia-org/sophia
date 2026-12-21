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
static const char *witness = "operator_window_driver";

/* Keep typed content and positions out of the log: static reasons only. */
static void die(const char *reason) {
    fprintf(stderr, "\n%s status=fail reason=%s\n", witness, reason);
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

/* The next input record for B, decoded. Zero when its length is wrong. */
static int input(int *kind, int *press, uint32_t *code, int32_t *x, int32_t *y) {
    uint8_t p[16];
    event(INPUT, B, p);
    *kind = p[2], *press = p[3], *code = le32(p + 4);
    *x = (int32_t)le32(p + 8), *y = (int32_t)le32(p + 12);
    return p[0] == 16 && !p[1];
}

/* TRIAL_EDIT fixture: a small editor whose state comes only from delivered
 * records. Keys append on press, a release where the button went down
 * toggles, and a drag moves the marker by what was delivered. */
static struct {
    char text[8];
    size_t length;
    uint32_t key;
    int button, moved, toggled, clicks, drags;
    int32_t press_x, press_y, last_x, last_y, marker_x, marker_y;
} editor;

static void exercise(int editing, int stop_key, int stop_drag) {
    static const struct {
        int kind, press;
        uint32_t code;
        int32_t x, y;
    } want[] = {{1, 1, 30, 0, 0},    {1, 0, 30, 0, 0},    {1, 1, 31, 0, 0},  {1, 0, 31, 0, 0},
                {1, 1, 32, 0, 0},    {1, 0, 32, 0, 0},    {2, 1, 272, 12, 34}, {2, 0, 272, 12, 34},
                {2, 1, 272, 12, 34}, {3, 0, 0, -1, 0},    {2, 0, 272, -1, 0}};
    for (size_t i = 0; i < sizeof want / sizeof *want; i++) {
        /* A stopped drag ends with a cleanup release at the press point. */
        if (!editing && i >= 2) {
            if (stop_key || (stop_drag && i >= 8))
                break;
            if (i < (stop_drag ? 6u : 8u))
                continue;
        }
        int kind, press;
        uint32_t code;
        int32_t x, y;
        if (!input(&kind, &press, &code, &x, &y) || kind != want[i].kind ||
            press != want[i].press || code != want[i].code || x != want[i].x || y != want[i].y)
            die(want[i].kind == 3   ? "drag_motion"
                : want[i].kind == 1 ? (want[i].press ? "key_press" : "key_release")
                                    : (want[i].press ? "button_press" : "button_release"));
        if (kind == 1 && press) {
            char mapped = us_unmodified(code);
            if (editor.key || editor.button || !mapped)
                die("key_state");
            if (editor.length == sizeof editor.text)
                die("editor_full");
            editor.text[editor.length++] = mapped;
            editor.key = code;
        } else if (kind == 1) {
            if (editor.key != code)
                die("key_state");
            editor.key = 0;
        } else if (kind == 2 && press) {
            if (editor.key || editor.button)
                die("button_state");
            editor.button = 1, editor.moved = 0;
            editor.press_x = editor.last_x = x, editor.press_y = editor.last_y = y;
        } else {
            if (!editor.button)
                die("button_state");
            editor.marker_x += x - editor.last_x, editor.marker_y += y - editor.last_y;
            editor.last_x = x, editor.last_y = y;
            if (kind == 3) {
                editor.moved = 1;
            } else {
                editor.button = 0;
                if (editor.moved)
                    editor.drags++;
                else if (x == editor.press_x && y == editor.press_y)
                    editor.toggled = !editor.toggled, editor.clicks++;
            }
        }
        send_record(ACK, B, serial, 0);
    }
    if (!editing) {
        if (editor.length != 1 || editor.text[0] != 'a')
            die("buffer");
        return;
    }
    if (editor.length != 3 || memcmp(editor.text, "asd", 3))
        die("buffer");
    if (!editor.toggled || editor.clicks != 1)
        die("clicks");
    if (editor.drags != 1 || editor.marker_x != -13 || editor.marker_y != -34)
        die("marker");
}

int main(int argc, char **argv) {
    const char *stop = getenv("TRIAL_STOP"), *mode = getenv("TRIAL_EDIT");
    struct sockaddr_un address = {.sun_family = AF_UNIX, .sun_path = "/run/fixture/owner"};
    struct sophia_9p_handle tag;
    const char *name = "surface-v1";
    uint32_t root;
    uint8_t p[16];
    size_t bytes = sophia_9p_storage_bytes(8192, 4);
    void *storage = malloc(bytes);
    int fd, stop_key, stop_drag, editing = mode && *mode;
    (void)argv;
    if (!stop)
        stop = "";
    if (editing) {
        const char *toggle = getenv("TRIAL_WINDOW_RIGHT");
        witness = "operator_edit_witness";
        /* The edit fixture is its own mode. It never combines with another. */
        if (strcmp(mode, "1") || *stop || (toggle && *toggle))
            die("edit_mode");
    }
    stop_key = !strcmp(stop, "key"), stop_drag = !strcmp(stop, "drag");
    if (*stop && !stop_key && !stop_drag)
        die("stop_mode");
    if (argc > 1)
        die("arguments");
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
    exercise(editing, stop_key, stop_drag);
    event(END, B, p);
    for (int i = 0; i < 16; i++)
        if (p[i])
            die("end");
    if (editor.key || editor.button)
        die("held_at_end");
    send_record(ACK, B, serial, 0);
    if (editing)
        fprintf(stderr, "\n%s status=pass target=B source=keys length=%zu clicks=%d drags=%d\n",
                witness, editor.length, editor.clicks, editor.drags);
    else
        fprintf(stderr, "\noperator_window_driver status=pass%s\n",
                stop_key ? " revoked=key" : stop_drag ? " revoked=drag" : "");
    return 0;
}
