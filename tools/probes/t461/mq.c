/* Linux t461 lab. Only synthetic data and private, immediately unlinked
 * queues. The synchronization socket carries test barriers only. */
#define _GNU_SOURCE
#include <endian.h>
#include <errno.h>
#include <fcntl.h>
#include <mqueue.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/random.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define CHECK(e) do { if (!(e)) { \
    fprintf(stderr, "line %d failed %s (errno %d)\n", __LINE__, #e, errno); \
    exit(1); } } while (0)

enum { DEPTH = 2, CHUNK = 8192, WIDTH = 1920, HEADER = 16 };
struct lane {
    mqd_t rx;
    int barrier;
    pid_t pid;
};

static long depth(mqd_t fd)
{
    struct mq_attr a;
    CHECK(mq_getattr(fd, &a) == 0);
    CHECK(a.mq_maxmsg == DEPTH && a.mq_msgsize == CHUNK);
    CHECK(a.mq_flags & O_NONBLOCK);
    return a.mq_curmsgs;
}

static void ready(int fd, short events)
{
    struct pollfd p = { .fd = fd, .events = events };
    CHECK(poll(&p, 1, 5000) == 1 && (p.revents & events));
}

static void signal_peer(int fd, char mark)
{
    CHECK(send(fd, &mark, 1, MSG_NOSIGNAL) == 1);
}

static char next_signal(int fd)
{
    char got;
    ready(fd, POLLIN);
    CHECK(recv(fd, &got, 1, 0) == 1);
    return got;
}

static void expect(int fd, char mark)
{
    CHECK(next_signal(fd) == mark);
}

static struct lane launch(const char *mode)
{
    uint64_t nonce;
    char name[64];
    CHECK(getrandom(&nonce, sizeof nonce, 0) == sizeof nonce);
    snprintf(name, sizeof name, "/sophia-t461-%016llx", (unsigned long long)nonce);
    struct mq_attr a = { .mq_maxmsg = DEPTH, .mq_msgsize = CHUNK };
    mqd_t rx = mq_open(name, O_CREAT | O_EXCL | O_RDONLY | O_CLOEXEC | O_NONBLOCK,
                       0600, &a);
    CHECK(rx != (mqd_t)-1);
    mqd_t tx = mq_open(name, O_WRONLY | O_CLOEXEC | O_NONBLOCK);
    CHECK(mq_unlink(name) == 0);
    CHECK(tx != (mqd_t)-1);
    CHECK(mq_open(name, O_RDONLY | O_NONBLOCK) == (mqd_t)-1 && errno == ENOENT);
    CHECK(depth(rx) == 0 && depth(tx) == 0);
    CHECK(mq_send(rx, "x", 1, 0) == -1 && errno == EBADF);
    int pair[2];
    CHECK(socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, pair) == 0);
    pid_t pid = fork();
    CHECK(pid >= 0);
    if (pid == 0) {
        char writer[24], barrier[24];
        snprintf(writer, sizeof writer, "%d", tx);
        snprintf(barrier, sizeof barrier, "%d", pair[1]);
        CHECK(fcntl(tx, F_SETFD, 0) == 0 && fcntl(pair[1], F_SETFD, 0) == 0);
        execl("/proc/self/exe", "t461-mq", "child", mode, writer, barrier, (char *)NULL);
        _exit(2);
    }
    CHECK(mq_close(tx) == 0 && close(pair[1]) == 0);
    return (struct lane){ rx, pair[0], pid };
}

static void reap(struct lane lane)
{
    int status;
    CHECK(close(lane.barrier) == 0);
    CHECK(waitpid(lane.pid, &status, 0) == lane.pid);
    CHECK(WIFEXITED(status) && WEXITSTATUS(status) == 0);
}

/* Only the writer changes blocking mode. A third send can wait with
 * two messages already queued. No reader drains this queue until T. */
static void held_writer(mqd_t tx, int barrier)
{
    char block[CHUNK + 1] = {0};
    CHECK(mq_send(tx, block, sizeof block, 0) == -1 && errno == EMSGSIZE);
    for (int i = 0; i < DEPTH; i++) {
        memset(block, i + 1, CHUNK);
        CHECK(mq_send(tx, block, CHUNK, 0) == 0);
    }
    CHECK(mq_send(tx, block, 1, 0) == -1 && errno == EAGAIN);
    int alias = dup(tx);
    CHECK(alias >= 0);
    CHECK(mq_setattr(alias, &(struct mq_attr){ .mq_flags = 0 }, NULL) == 0);
    struct mq_attr after;
    CHECK(mq_getattr(tx, &after) == 0 && !(after.mq_flags & O_NONBLOCK));
    CHECK(mq_close(tx) == 0);
    signal_peer(barrier, 'F');
    expect(barrier, 'G');
    struct timespec deadline;
    CHECK(clock_gettime(CLOCK_REALTIME, &deadline) == 0);
    deadline.tv_nsec += 200000000;
    if (deadline.tv_nsec >= 1000000000) {
        deadline.tv_nsec -= 1000000000;
        deadline.tv_sec++;
    }
    CHECK(mq_timedsend(alias, block, CHUNK, 0, &deadline) == -1 && errno == ETIMEDOUT);
    CHECK(mq_setattr(alias, &(struct mq_attr){ .mq_flags = O_NONBLOCK }, NULL) == 0);
    CHECK(depth(alias) == DEPTH);
    signal_peer(barrier, 'T');
    expect(barrier, 'C');
    CHECK(depth(alias) == 0);
    CHECK(mq_send(alias, block, CHUNK, 0) == 0 && depth(alias) == 1);
    signal_peer(barrier, 'W');
    expect(barrier, 'X');
    CHECK(mq_close(alias) == 0);
}

static size_t length(unsigned frame)
{
    return (size_t)WIDTH * (frame == 2 ? 512 : 24) * 4;
}

static unsigned char pixel_byte(unsigned frame, size_t offset)
{
    if ((offset & 3) == 3)
        return 255;
    return (unsigned char)(frame + offset / 4 + offset / (4 * WIDTH) + (offset & 3) * 31);
}

/* The first two frames are complete. Leave the third one a byte short. */
static void pictures(mqd_t tx, int barrier, const char *mode)
{
    for (unsigned frame = 1; frame <= 3; frame++) {
        char command = next_signal(barrier);
        if (command == 'X') {
            CHECK(mq_close(tx) == 0);
            return;
        }
        CHECK(command == 'G');
        const size_t bytes = length(frame);
        uint64_t header[] = { htole64(frame), htole64(bytes) };
        if (frame == 2 && !strcmp(mode, "bad-prefix"))
            header[1] = htole64(bytes - 1);
        size_t end = HEADER + bytes - (frame == 3);
        for (size_t at = 0; at < end;) {
            unsigned char block[CHUNK];
            size_t n = end - at < CHUNK ? end - at : CHUNK;
            for (size_t i = 0; i < n; i++) {
                size_t pos = at + i;
                block[i] = pos < HEADER ? ((unsigned char *)header)[pos]
                                        : pixel_byte(frame, pos - HEADER);
            }
            if (frame == 2 && at + n == end && !strcmp(mode, "bad-pixel"))
                block[n - 1] ^= 1;
            ready(tx, POLLOUT);
            CHECK(mq_send(tx, (char *)block, n, 0) == 0);
            at += n;
        }
        signal_peer(barrier, 'D');
    }
    expect(barrier, 'X');
    CHECK(mq_close(tx) == 0);
}

static size_t receive_one(mqd_t rx, unsigned char *dest, size_t room)
{
    char scratch[CHUNK];
    unsigned priority;
    ssize_t n = mq_receive(rx, scratch, sizeof scratch, &priority);
    CHECK(n > 0 && (size_t)n <= room && priority == 0);
    memcpy(dest, scratch, (size_t)n);
    return (size_t)n;
}

static const char *inspect(const unsigned char *bytes, unsigned frame)
{
    uint64_t header[2];
    memcpy(header, bytes, HEADER);
    if (le64toh(header[0]) != frame || le64toh(header[1]) != length(frame))
        return "prefix";
    for (size_t i = 0; i < length(frame); i++)
        if (bytes[HEADER + i] != pixel_byte(frame, i))
            return "pixel";
    return NULL;
}

static const char *software_frames(struct lane lane)
{
    unsigned char *current = NULL;
    const char *fault = NULL;
    for (unsigned frame = 1; frame <= 3; frame++) {
        size_t size = HEADER + length(frame), received = 0, turns = 0;
        unsigned char *next = malloc(size);
        CHECK(next != NULL);
        signal_peer(lane.barrier, 'G');
        /* D is a producer-side test barrier, never a successful receipt.
         * Drain at most one message per turn, including after D. */
        int done = 0;
        for (;;) {
            struct pollfd fds[] = {
                { .fd = lane.rx, .events = POLLIN },
                { .fd = done ? -1 : lane.barrier, .events = POLLIN }
            };
            CHECK(poll(fds, 2, done ? 0 : 5000) >= 0);
            if (fds[0].revents & POLLIN) {
                received += receive_one(lane.rx, next + received, size - received);
                turns++;
            } else if (done) {
                break;
            } else {
                CHECK(fds[1].revents & POLLIN);
            }
            if (fds[1].revents & POLLIN) {
                expect(lane.barrier, 'D');
                done = 1;
            }
        }
        CHECK(depth(lane.rx) == 0);
        if (received == size) {
            CHECK(frame < 3);
            fault = inspect(next, frame);
            if (fault) {
                free(next);
                CHECK(frame == 2 && inspect(current, 1) == NULL);
                break;
            }
            free(current);
            current = next;
        } else {
            CHECK(frame == 3 && received + 1 == size);
            free(next);
            CHECK(inspect(current, 2) == NULL);
        }
        printf("software frame=%u received=%zu expected=%zu turns=%zu kept=%u\n",
               frame, received, size, turns, frame == 3 ? 2 : frame);
    }
    free(current);
    signal_peer(lane.barrier, 'X');
    CHECK(mq_close(lane.rx) == 0);
    reap(lane);
    return fault;
}

int main(int argc, char **argv)
{
    setbuf(stdout, NULL);
    if (argc == 5 && !strcmp(argv[1], "child")) {
        alarm(15);
        int tx = atoi(argv[3]), barrier = atoi(argv[4]);
        char buf[CHUNK];
        CHECK(mq_receive(tx, buf, sizeof buf, NULL) == -1 && errno == EBADF);
        if (!strcmp(argv[2], "hold"))
            held_writer(tx, barrier);
        else
            pictures(tx, barrier, argv[2]);
        return 0;
    }
    CHECK(argc == 2 && (!strcmp(argv[1], "normal") || !strcmp(argv[1], "bad-prefix")
                        || !strcmp(argv[1], "bad-pixel")));
    struct lane held = launch("hold");
    expect(held.barrier, 'F');
    CHECK(depth(held.rx) == DEPTH);
    struct lane other = launch(argv[1]);
    signal_peer(held.barrier, 'G');
    const char *fault = software_frames(other);
    expect(held.barrier, 'T');
    CHECK(depth(held.rx) == DEPTH);
    printf("depth=%d payload=%d third_send=ETIMEDOUT reader=nonblocking\n", DEPTH, DEPTH * CHUNK);
    unsigned char data[CHUNK];
    for (int i = 0; i < DEPTH; i++) {
        CHECK(receive_one(held.rx, data, sizeof data) == CHUNK);
        for (size_t j = 0; j < sizeof data; j++)
            CHECK(data[j] == i + 1);
    }
    CHECK(depth(held.rx) == 0 && mq_close(held.rx) == 0);
    signal_peer(held.barrier, 'C');
    expect(held.barrier, 'W');
    puts("owner_closed=1 writer_still_queues=8192");
    signal_peer(held.barrier, 'X');
    reap(held);
    if (fault) {
        printf("rejected=%s kept=1\n", fault);
        return 3;
    }
    puts("observations complete, no host qualification");
    return 0;
}
