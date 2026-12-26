/* Literal wire numbers. A zero Rlerror and an invalid reply are distinct. */
#include "lock_files/client_internal.h"
#include "shell_files/session_internal.h"
#include "sophia_9p_local.h"
#include "sophia_namespace.h"
#include <assert.h>
#include <errno.h>
#include <stdio.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

enum step { REFUSE_WALK, REFUSE_OPEN, EMPTY_WALK, OPENED };

static void exchange(int fd, uint8_t request, uint8_t response, const uint8_t *body, size_t n)
{
    uint8_t in[128], out[24] = {0};
    size_t length;
    assert(recv(fd, in, 7, MSG_WAITALL) == 7 && in[4] == request);
    length = in[0];
    assert(!in[1] && !in[2] && !in[3] && length > 7 && length <= sizeof in);
    assert(recv(fd, in + 7, length - 7, MSG_WAITALL) == (ssize_t)(length - 7));
    assert(n <= sizeof out - 7);
    out[0] = (uint8_t)(7 + n);
    out[4] = response;
    out[5] = in[5];
    out[6] = in[6];
    memcpy(out + 7, body, n);
    assert(write(fd, out, 7 + n) == (ssize_t)(7 + n));
}

static void peer(int fd, enum step step, uint32_t code)
{
    uint8_t number[4], walk[15] = {1}, zero[17] = {0};
    unsigned i;
    for (i = 0; i < 4; ++i)
        number[i] = (uint8_t)(code >> (8 * i));
    if (step == REFUSE_WALK)
        exchange(fd, 110, 7, number, sizeof number);
    else if (step == EMPTY_WALK)
        exchange(fd, 110, 111, zero, 2);
    else {
        exchange(fd, 110, 111, walk, sizeof walk);
        if (step == REFUSE_OPEN)
            exchange(fd, 12, 7, number, sizeof number);
        else
            exchange(fd, 12, 13, zero, sizeof zero);
    }
    /* No retry on refusal, and no transport discovery with only two fids. */
    assert(read(fd, zero, 1) == 0);
}

static void opener(int portal, enum step step, uint32_t code)
{
    struct sophia_9p_client c;
    struct sophia_9p_local local = {0};
    uint8_t storage[3 * 4096];
    uint32_t fid = 0, remote = 42;
    int pair[2], rc, status;
    pid_t child;
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, pair));
    child = fork();
    assert(child >= 0);
    if (!child) {
        close(pair[0]);
        peer(pair[1], step, code);
        _exit(0);
    }
    close(pair[1]);
    /* One attached root. The opener borrows the socket on every return. */
    assert(!sophia_9p_init(&c, pair[0], 4096, 1, 2, storage, sizeof storage));
    c.phase = 2;
    c.fid_count = 1;
    c.fids[0] = 1;
    c.next_fid = 2;
    errno = EACCES;
    rc = portal ? sophia_ns_portal_open_with_error(0, &c, 1, &local, &fid, &remote)
                : sophia_ns_inspection_open_with_error(0, &c, 1, &local, &fid, &remote);
    if (step == OPENED)
        assert(!rc && !remote && fid != SOPHIA_9P_NOFID);
    else if (step == EMPTY_WALK)
        assert(rc == SOPHIA_9P_INVALID && !remote && fid == SOPHIA_9P_NOFID);
    else
        assert(rc == SOPHIA_9P_REMOTE && remote == code && !errno && fid == SOPHIA_9P_NOFID);
    assert(!local.wire);
    sophia_9p_close(&c);
    assert(!close(pair[0]));
    assert(waitpid(child, &status, 0) == child && WIFEXITED(status) && !WEXITSTATUS(status));
}

/* Give both image readers the same replies and one byte of storage. No
 * discovery result is visible while the opened fid still needs a clunk. */
static void reads(int oversized, uint32_t code)
{
    struct sophia_sf_client shell = {0};
    struct sophia_lc_client lock = {0};
    struct sophia_9p_reply r = {.type = 111, .count = 1};
    uint8_t a, b, bytes[2] = {1, 2};
    uint32_t error;
    size_t n;
    int want = oversized ? SOPHIA_9P_INVALID : code == 11 ? SOPHIA_9P_AGAIN : SOPHIA_9P_REMOTE;
    shell.negotiated = lock.negotiated = 1;
    assert(!sf_session_file_read(&shell, "image-channel", &a, 1));
    assert(!sophia_lc_internal_file_read(&lock, "image-channel", &b, 1));
    assert(!sf_session_file_reply(&shell, &r) && !sophia_lc_internal_file_reply(&lock, &r));
    r.type = 13;
    assert(!sf_session_file_reply(&shell, &r) && !sophia_lc_internal_file_reply(&lock, &r));
    r.type = 117;
    r.data = bytes;
    assert(!sf_session_file_reply(&shell, &r) && !sophia_lc_internal_file_reply(&lock, &r));
    assert(a == 1 && b == 1);
    r.type = oversized ? 117 : 7;
    r.error = code;
    r.data = bytes + 1;
    assert(!sf_session_file_reply(&shell, &r) && !sophia_lc_internal_file_reply(&lock, &r));
    assert(sf_session_file_result(&shell, &n, &error) == SOPHIA_9P_BUSY);
    assert(sophia_lc_internal_file_result(&lock, &n, &error) == SOPHIA_9P_BUSY);
    r.type = 121;
    assert(!sf_session_file_reply(&shell, &r) && !sophia_lc_internal_file_reply(&lock, &r));
    assert(sf_session_file_result(&shell, &n, &error) == want && error == code && n == 1);
    assert(sophia_lc_internal_file_result(&lock, &n, &error) == want && error == code && n == 1);
    assert(a == 1 && b == 1);
}

int main(void)
{
    static const uint32_t codes[] = {0, 2, 11, 13, 35, 71, UINT32_MAX};
    size_t i;
    int portal;
    alarm(30);
    for (portal = 0; portal < 2; ++portal) {
        opener(portal, OPENED, 0);
        opener(portal, EMPTY_WALK, 0);
        for (i = 0; i < sizeof codes / sizeof codes[0]; ++i) {
            opener(portal, REFUSE_WALK, codes[i]);
            opener(portal, REFUSE_OPEN, codes[i]);
        }
    }
    reads(1, 0);
    for (i = 0; i < sizeof codes / sizeof codes[0]; ++i)
        reads(0, codes[i]);
    puts("wire refusals: both namespace openers and both image readers passed");
    return 0;
}
