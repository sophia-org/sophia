/* Window driver contract peer for t364. One connected 9P stream on standard
 * input. Arguments: a window in another namespace, then after a reconnect the
 * retired window too. Prints no wire contents. */
#define _POSIX_C_SOURCE 200809L
#include "sophia_9p_client.h"
#include <errno.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

enum { RECORD = 16, NAME = 16 };
/* 9P reply types. */
enum { RLERROR = 7, RLOPEN = 13, RREADDIR = 41, RVERSION = 101, RATTACH = 105, RWALK = 111,
       RREAD = 117, RWRITE = 119 };
enum { E_NOENT = 2, E_STALE = 116 };

static struct sophia_9p_client wire;
static uint32_t root, inject;
static uint64_t end_ms;

static void die(const char *reason) {
    fprintf(stderr, "driver_contract_peer fail reason=%s\n", reason);
    exit(1);
}

static uint64_t now_ms(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t))
        die("clock");
    return (uint64_t)t.tv_sec * 1000 + (uint64_t)t.tv_nsec / 1000000;
}

/* The expected reply, or the server's error number. The caller consumes it. */
static uint32_t settle(struct sophia_9p_handle tag, int type, struct sophia_9p_reply *r) {
    int rc;
    while ((rc = sophia_9p_peek(&wire, r)) == SOPHIA_9P_AGAIN) {
        struct pollfd p = {wire.fd, POLLIN, 0};
        uint64_t at = now_ms();
        if (at >= end_ms)
            die("timeout");
        if (sophia_9p_wants_write(&wire))
            p.events |= POLLOUT;
        if (poll(&p, 1, (int)(end_ms - at)) < 0 && errno != EINTR)
            die("transport");
        if (sophia_9p_service(&wire, 65536))
            die("transport");
    }
    if (rc || r->handle.serial != tag.serial)
        die("reply");
    if (r->type == RLERROR && r->error)
        return r->error;
    if (r->type != type)
        die("reply");
    return 0;
}

static uint32_t finish(struct sophia_9p_handle tag, int type) {
    struct sophia_9p_reply r;
    uint32_t error = settle(tag, type, &r);
    if (!error && type == RWRITE && r.count != RECORD)
        die("short_write");
    if (sophia_9p_consume(&wire, tag))
        die("transport");
    return error;
}

static uint32_t walk(uint32_t from, const char *const *names, size_t count, uint32_t *fid) {
    struct sophia_9p_handle tag;
    struct sophia_9p_reply r;
    if (sophia_9p_walk(&wire, from, names, count, &tag, fid))
        die("transport");
    uint32_t error = settle(tag, RWALK, &r);
    if (!error && r.count != count)
        die("short_walk");
    if (sophia_9p_consume(&wire, tag))
        die("transport");
    return error;
}

static void lopen(uint32_t fid, uint32_t flags) {
    struct sophia_9p_handle tag;
    if (sophia_9p_lopen(&wire, fid, flags, &tag))
        die("transport");
    if (finish(tag, RLOPEN))
        die("open");
}

static void refused(const char *name, const char *why) {
    uint32_t fid;
    if (walk(inject, &name, 1, &fid) != E_NOENT)
        die(why);
}

/* The only window this grant lists. */
static void only(char name[NAME + 1]) {
    const char *directory = "inject";
    struct sophia_9p_handle tag;
    struct sophia_9p_reply r;
    struct sophia_9p_dirent entry;
    size_t position = 0;
    uint32_t fid;
    if (walk(root, &directory, 1, &fid))
        die("walk");
    lopen(fid, 0);
    if (sophia_9p_readdir(&wire, fid, 0, 4096, &tag))
        die("transport");
    if (settle(tag, RREADDIR, &r) || sophia_9p_dirent_next(&r, &position, &entry) ||
        entry.name_bytes != NAME)
        die("listing");
    memcpy(name, entry.name, NAME);
    name[NAME] = 0;
    if (sophia_9p_dirent_next(&r, &position, &entry) != SOPHIA_9P_AGAIN ||
        sophia_9p_consume(&wire, tag))
        die("listing");
}

static uint32_t input(const char *window) {
    const char *names[] = {window, "input"};
    uint32_t fid;
    if (walk(inject, names, 2, &fid))
        die("walk");
    lopen(fid, 2);
    return fid;
}

/* evdev 30 down or up. */
static uint32_t submit(uint32_t fid, int press) {
    uint8_t record[RECORD] = {RECORD, 0, 1, (uint8_t)press, 30};
    struct sophia_9p_handle tag;
    if (sophia_9p_write(&wire, fid, 0, record, RECORD, &tag))
        die("transport");
    return finish(tag, RWRITE);
}

/* An applied result with this sequence, or 0 for an open with no request. */
static uint32_t result(uint32_t fid, uint8_t sequence) {
    const uint8_t applied[RECORD] = {sequence, 0, 0, 0, 0, 0, 0, 0, 1};
    struct sophia_9p_handle tag;
    struct sophia_9p_reply r;
    if (sophia_9p_read(&wire, fid, 0, RECORD, &tag))
        die("transport");
    uint32_t error = settle(tag, RREAD, &r);
    if (!error && (sequence ? r.count != RECORD || memcmp(r.data, applied, RECORD) : r.count != 0))
        die("result");
    if (sophia_9p_consume(&wire, tag))
        die("transport");
    return error;
}

static void applied(uint32_t fid, int press, uint8_t sequence) {
    if (submit(fid, press) || result(fid, sequence))
        die("applied");
}

int main(int argc, char **argv) {
    const char *directory = "inject";
    char window[NAME + 1], next[NAME + 1];
    struct sophia_9p_handle tag;
    size_t bytes = sophia_9p_storage_bytes(8192, 4);
    void *storage = malloc(bytes);
    if (argc != 2 && argc != 3)
        die("arguments");
    end_ms = now_ms() + 6000;
    if (!storage || sophia_9p_init(&wire, 0, 8192, 4, 8, storage, bytes) ||
        sophia_9p_version(&wire, &tag) || finish(tag, RVERSION))
        die("version");
    if (sophia_9p_attach(&wire, "", "", &tag, &root) || finish(tag, RATTACH))
        die("attach");
    if (walk(root, &directory, 1, &inject))
        die("walk");
    only(window);
    refused(argv[1], "foreign");
    uint32_t file = input(window);
    if (argc == 3) {
        refused(argv[2], "retired");
        if (result(file, 0))
            die("inherited");
        applied(file, 1, 1);
        applied(file, 0, 2);
    } else {
        applied(file, 1, 1);
        /* The owner replaces the window while this release is pending. */
        if (submit(file, 0))
            die("release");
        if (result(file, 2) != E_STALE)
            die("stale_result");
        if (submit(file, 1) != E_STALE)
            die("stale_write");
        refused(window, "stale_name");
        refused(argv[1], "foreign_again");
        only(next);
        if (!strcmp(next, window))
            die("reused_name");
        file = input(next);
        applied(file, 1, 3);
        /* Leave without this release's result. */
        if (submit(file, 0))
            die("release");
    }
    if (printf("driver_contract_peer %s pass\n", argc == 3 ? "reconnect" : "replace") < 0 ||
        fflush(stdout))
        die("stdout");
    return 0;
}
