/* Ordinary Linux pixel transfer between two cooperating processes (t444).
 * No Session, display or live grants. Run with check.py. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <linux/dma-buf.h>
#include <linux/udmabuf.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define REQUIRE(expr) do { if (!(expr)) { \
    fprintf(stderr, "line %d failed %s (errno %d)\n", __LINE__, #expr, errno); \
    exit(EXIT_FAILURE); } } while (0)

enum { FRAMES = 64 };
static const size_t sizes[] = {1920u * 1080 * 4, 3840u * 2160 * 4};

static uint64_t now(clockid_t clock)
{
    struct timespec t;
    REQUIRE(clock_gettime(clock, &t) == 0);
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static int make_source(size_t n, int fixture)
{
    int mem = memfd_create("sophia-ordinary", MFD_CLOEXEC | MFD_ALLOW_SEALING);
    REQUIRE(mem >= 0);
    REQUIRE(ftruncate(mem, (off_t)n) == 0);
    REQUIRE(fallocate(mem, 0, 0, (off_t)n) == 0);
    int seals = F_SEAL_SHRINK | F_SEAL_GROW;
    REQUIRE(fcntl(mem, F_ADD_SEALS, seals) == 0);
    REQUIRE(fcntl(mem, F_GET_SEALS) == seals);
    if (fixture)
        return mem;
    int device = open("/dev/udmabuf", O_RDWR | O_CLOEXEC);
    REQUIRE(device >= 0);
    struct udmabuf_create request = {
        .memfd = (uint32_t)mem, .flags = UDMABUF_FLAGS_CLOEXEC, .size = n
    };
    int buffer = ioctl(device, UDMABUF_CREATE, &request);
    REQUIRE(buffer >= 0);
    REQUIRE(close(device) == 0 && close(mem) == 0);
    return buffer;
}

static void transfer(int socket, int *fd, int sending)
{
    unsigned char token = 1;
    struct iovec iov = { .iov_base = &token, .iov_len = 1 };
    union { struct cmsghdr alignment; char bytes[CMSG_SPACE(sizeof(int))]; } control = {0};
    struct msghdr msg = { .msg_iov = &iov, .msg_iovlen = 1,
        .msg_control = control.bytes, .msg_controllen = sizeof control.bytes };
    if (sending) {
        struct cmsghdr *c = CMSG_FIRSTHDR(&msg);
        c->cmsg_level = SOL_SOCKET;
        c->cmsg_type = SCM_RIGHTS;
        c->cmsg_len = CMSG_LEN(sizeof *fd);
        memcpy(CMSG_DATA(c), fd, sizeof *fd);
        REQUIRE(sendmsg(socket, &msg, MSG_NOSIGNAL) == 1);
        return;
    }
    REQUIRE(recvmsg(socket, &msg, MSG_CMSG_CLOEXEC) == 1);
    REQUIRE(!(msg.msg_flags & (MSG_TRUNC | MSG_CTRUNC)));
    struct cmsghdr *c = CMSG_FIRSTHDR(&msg);
    REQUIRE(c && c->cmsg_level == SOL_SOCKET && c->cmsg_type == SCM_RIGHTS);
    REQUIRE(c->cmsg_len == CMSG_LEN(sizeof *fd) && msg.msg_controllen == CMSG_SPACE(sizeof *fd));
    memcpy(fd, CMSG_DATA(c), sizeof *fd);
    REQUIRE(fcntl(*fd, F_GETFD) == FD_CLOEXEC);
}

static void access_buffer(int fd, int fixture, uint64_t flags)
{
    if (fixture)
        return;
    struct dma_buf_sync sync = { .flags = flags };
    int result;
    do {
        result = ioctl(fd, DMA_BUF_IOCTL_SYNC, &sync);
    } while (result < 0 && errno == EINTR);
    REQUIRE(result == 0);
}

static void producer(int socket, size_t n, int fixture)
{
    int fd = -1;
    transfer(socket, &fd, 0);
    unsigned char *pixels = mmap(NULL, n, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    REQUIRE(pixels != MAP_FAILED);
    for (unsigned char frame = 1; frame <= FRAMES; ++frame) {
        access_buffer(fd, fixture, DMA_BUF_SYNC_START | DMA_BUF_SYNC_WRITE);
        memset(pixels, frame, n);
        access_buffer(fd, fixture, DMA_BUF_SYNC_END | DMA_BUF_SYNC_WRITE);
        REQUIRE(send(socket, &frame, 1, MSG_NOSIGNAL) == 1);
        unsigned char ack;
        REQUIRE(recv(socket, &ack, 1, 0) == 1 && ack == frame);
    }
    REQUIRE(munmap(pixels, n) == 0 && close(fd) == 0);
}

static void run(size_t n, int fixture)
{
    int sockets[2];
    REQUIRE(socketpair(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, sockets) == 0);
    pid_t child = fork();
    REQUIRE(child >= 0);
    if (child == 0) {
        alarm(25);
        REQUIRE(close(sockets[0]) == 0);
        producer(sockets[1], n, fixture);
        _exit(0);
    }
    REQUIRE(close(sockets[1]) == 0);
    int socket = sockets[0];
    int fd = make_source(n, fixture);
    const unsigned char *source = mmap(NULL, n, PROT_READ, MAP_SHARED, fd, 0);
    unsigned char *target = mmap(NULL, n, PROT_READ | PROT_WRITE,
                                 MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    REQUIRE(source != MAP_FAILED && target != MAP_FAILED);
    long page = sysconf(_SC_PAGESIZE);
    REQUIRE(page > 0 && n % (size_t)page == 0);
    access_buffer(fd, fixture, DMA_BUF_SYNC_START | DMA_BUF_SYNC_READ);
    for (size_t i = 0; i < n; i += (size_t)page)
        REQUIRE(source[i] == 0);
    access_buffer(fd, fixture, DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
    memset(target, 0, n);
    transfer(socket, &fd, 1);
    for (unsigned char frame = 1; frame <= FRAMES; ++frame) {
        unsigned char ready;
        REQUIRE(recv(socket, &ready, 1, 0) == 1 && ready == frame);
        uint64_t cpu = now(CLOCK_THREAD_CPUTIME_ID);
        uint64_t wall = now(CLOCK_MONOTONIC);
        access_buffer(fd, fixture, DMA_BUF_SYNC_START | DMA_BUF_SYNC_READ);
        memcpy(target, source, n);
        access_buffer(fd, fixture, DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
        wall = now(CLOCK_MONOTONIC) - wall;
        cpu = now(CLOCK_THREAD_CPUTIME_ID) - cpu;
        for (size_t i = 0; i < n; ++i)
            REQUIRE(target[i] == frame);
        REQUIRE(send(socket, &frame, 1, MSG_NOSIGNAL) == 1);
        printf("copy %zu %u %" PRIu64 " %" PRIu64 "\n", n, (unsigned)frame, wall, cpu);
    }
    int status;
    REQUIRE(waitpid(child, &status, 0) == child && WIFEXITED(status) && WEXITSTATUS(status) == 0);
    // The reader still sees the complete last frame after producer teardown.
    access_buffer(fd, fixture, DMA_BUF_SYNC_START | DMA_BUF_SYNC_READ);
    REQUIRE(memcmp(source, target, n) == 0);
    access_buffer(fd, fixture, DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
    REQUIRE(munmap(target, n) == 0 && munmap((void *)source, n) == 0);
    REQUIRE(close(fd) == 0 && close(socket) == 0);
    printf("complete %zu\n", n);
}

int main(int argc, char **argv)
{
    REQUIRE(argc == 2 && (!strcmp(argv[1], "fixture") || !strcmp(argv[1], "dmabuf")));
    alarm(55);
    setbuf(stdout, NULL);
    printf("route %s\n", argv[1]);
    for (size_t i = 0; i < sizeof sizes / sizeof sizes[0]; ++i)
        run(sizes[i], !strcmp(argv[1], "fixture"));
    return 0;
}
