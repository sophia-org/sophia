/* Private t112 fixture peer for t364 step 3. One connected 9P stream on
 * standard input, one mode argument. Prints no wire contents. */
#define _POSIX_C_SOURCE 200809L
#include "sophia_9p_client.h"
#include <errno.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>

enum { SNAPSHOT = 1, ACTIVATE, COMPLETE, RECORD = 24, LEASE = 1 };
/* 9P reply types. */
enum { RLERROR = 7, RLOPEN = 13, RVERSION = 101, RATTACH = 105, RWALK = 111, RREAD = 117, RWRITE = 119 };
enum { E_AGAIN = 11, E_ACCES = 13, E_STALE = 116 };

struct record {
    int kind, checked, can_activate;
    uint64_t revision;
};

static struct sophia_9p_client wire;
static uint32_t file;
static uint64_t end_ms;

static void die(const char *reason) {
    fprintf(stderr, "semantic_peer fail reason=%s\n", reason);
    exit(1);
}

static uint64_t now_ms(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t))
        die("clock");
    return (uint64_t)t.tv_sec * 1000 + (uint64_t)t.tv_nsec / 1000000;
}

static uint64_t le64(const uint8_t *p) {
    uint64_t v = 0;
    for (int i = 7; i >= 0; i--)
        v = v << 8 | p[i];
    return v;
}

static void put64(uint8_t *p, uint64_t v) {
    for (int i = 0; i < 8; i++)
        p[i] = (uint8_t)(v >> (8 * i));
}

/* Zero for the expected reply with a full record where one is due, or the
 * server's error number. Waits at most two seconds. */
static uint32_t settle(struct sophia_9p_handle tag, int type, uint8_t *out) {
    struct sophia_9p_reply r;
    uint64_t limit = now_ms() + 2000;
    uint32_t error = 0;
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
    if (rc || r.handle.serial != tag.serial)
        die("reply");
    if (r.type == RLERROR && r.error)
        error = r.error;
    else if (r.type != type || ((type == RREAD || type == RWRITE) && r.count != RECORD))
        die("reply");
    else if (out)
        memcpy(out, r.data, RECORD);
    if (sophia_9p_consume(&wire, tag))
        die("transport");
    return error;
}

static void must(struct sophia_9p_handle tag, int type, const char *why) {
    if (settle(tag, type, NULL))
        die(why);
}

/* Zero for a full Rwrite, otherwise the server's error number. */
static uint32_t put(int kind, int checked, int can_activate, uint64_t lease, uint64_t revision) {
    uint8_t record[RECORD] = {(uint8_t)kind, (uint8_t)checked, (uint8_t)can_activate};
    struct sophia_9p_handle tag;
    put64(record + 8, lease);
    put64(record + 16, revision);
    if (sophia_9p_write(&wire, file, 0, record, RECORD, &tag))
        die("transport");
    return settle(tag, RWRITE, NULL);
}

static void accepted(int kind, int checked, int can_activate, uint64_t revision, const char *why) {
    if (put(kind, checked, can_activate, LEASE, revision))
        die(why);
}

static void refused(int kind, uint64_t lease, uint64_t revision, int checked, uint32_t error,
                    const char *why) {
    if (put(kind, checked, checked, lease, revision) != error)
        die(why);
}

/* One whole record, or 0 while the server answers EAGAIN. */
static int get(struct record *out) {
    uint8_t record[RECORD];
    struct sophia_9p_handle tag;
    uint32_t error;
    if (sophia_9p_read(&wire, file, 0, RECORD, &tag))
        die("transport");
    error = settle(tag, RREAD, record);
    if (error == E_AGAIN)
        return 0;
    if (error)
        die("read_reply");
    if (record[1] > 1 || record[2] > 1 || record[3] || record[4] || record[5] || record[6] ||
        record[7])
        die("malformed");
    if (le64(record + 8) != LEASE)
        die("lease");
    *out = (struct record){record[0], record[1], record[2], le64(record + 16)};
    return 1;
}

static void pause_briefly(void) {
    struct timespec t = {0, 5000000};
    if (now_ms() + 5 >= end_ms)
        die("timeout");
    nanosleep(&t, NULL);
}

/* Producer side: the pending request for exactly this revision. */
static void activation(uint64_t revision) {
    struct record r;
    while (!get(&r))
        pause_briefly();
    if (r.kind != ACTIVATE || r.checked || r.can_activate || r.revision != revision)
        die("activation");
}

/* Recipient side: poll until the snapshot reaches target. Revisions never
 * go back or pass the target. Revision 1 is the disabled opt-in. */
static void snapshot(uint64_t seen, uint64_t target, int checked, int actions) {
    for (;;) {
        struct record r;
        if (!get(&r)) {
            if (seen)
                die("snapshot_withdrawn");
            pause_briefly();
            continue;
        }
        if (r.kind != SNAPSHOT || r.revision < (seen ? seen : 1) || r.revision > target)
            die("snapshot_revision");
        seen = r.revision;
        int want_checked = seen == target ? checked : 0;
        int want_actions = seen == 1 && target != 1 ? 0 : actions;
        if (r.checked != want_checked || r.can_activate != want_actions)
            die("snapshot_state");
        if (seen == target)
            return;
        pause_briefly();
    }
}

int main(int argc, char **argv) {
    const char *mode = argc == 2 ? argv[1] : "", *name = "semantics-v1";
    int producer = !strcmp(mode, "producer"), recipient = !strcmp(mode, "recipient");
    struct sophia_9p_handle tag;
    uint32_t root;
    size_t bytes = sophia_9p_storage_bytes(8192, 4);
    void *storage = malloc(bytes);
    if (argc != 2)
        die("arguments");
    int publish = !strcmp(mode, "publish");
    if (!producer && !publish && !recipient && strcmp(mode, "observe"))
        die("mode");
    if (producer || publish)
        name = "offers-v1";
    end_ms = now_ms() + 10000;
    if (!storage || sophia_9p_init(&wire, 0, 8192, 4, 4, storage, bytes) ||
        sophia_9p_version(&wire, &tag))
        die("transport");
    must(tag, RVERSION, "version");
    if (sophia_9p_attach(&wire, "", "", &tag, &root))
        die("transport");
    must(tag, RATTACH, "attach");
    if (sophia_9p_walk(&wire, root, &name, 1, &tag, &file))
        die("transport");
    must(tag, RWALK, "walk");
    if (sophia_9p_lopen(&wire, file, 2, &tag))
        die("transport");
    must(tag, RLOPEN, "open");
    if (producer || publish) {
        accepted(SNAPSHOT, 0, 0, 1, "opt_in");
        for (uint64_t revision = 2; revision <= 64; revision++)
            accepted(SNAPSHOT, 0, 1, revision, "publish");
    }
    if (producer) {
        activation(64);
        /* An ordinary update cancels the uncommitted request. */
        accepted(SNAPSHOT, 0, 1, 65, "update");
        refused(COMPLETE, LEASE, 65, 1, E_STALE, "stale_complete");
        activation(65);
        accepted(COMPLETE, 1, 1, 66, "complete");
    } else if (recipient) {
        snapshot(0, 64, 0, 1);
        refused(ACTIVATE, LEASE + 1, 64, 0, E_STALE, "wrong_lease");
        refused(ACTIVATE, LEASE, 63, 0, E_STALE, "stale_activate");
        accepted(ACTIVATE, 0, 0, 64, "activate");
        snapshot(64, 65, 0, 1);
        accepted(ACTIVATE, 0, 0, 65, "activate");
        snapshot(65, 66, 1, 1);
    } else if (!publish) {
        snapshot(0, 64, 0, 0);
        refused(ACTIVATE, LEASE, 64, 0, E_ACCES, "observe_activate");
    }
    if (printf("semantic_peer %s pass\n", mode) < 0 || fflush(stdout))
        die("stdout");
    /* Hold the stream until the owner revokes. Only a clean EOF passes. */
    for (;;) {
        struct pollfd p = {0, POLLIN, 0};
        uint64_t at = now_ms();
        char byte;
        ssize_t n;
        if (at >= end_ms)
            die("no_eof");
        if (poll(&p, 1, (int)(end_ms - at)) < 0 && errno != EINTR)
            die("close");
        n = recv(0, &byte, 1, MSG_DONTWAIT);
        if (!n)
            return 0;
        if (n > 0 || (errno != EAGAIN && errno != EWOULDBLOCK && errno != EINTR))
            die("close");
    }
}
