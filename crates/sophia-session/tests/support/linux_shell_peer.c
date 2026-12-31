/* A disposable guest peer. Authenticate the real pull launcher without
 * opening a UI, writing report files or using a second control protocol. */
#define _GNU_SOURCE
#include "sophia_launch_auth.h"
#include "sophia_shell_launcher.h"
#include <poll.h>
#include <signal.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

static void done(int sig)
{
    _exit(sig == SIGTERM ? 0 : 1);
}

static uint64_t now(void)
{
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t))
        _exit(15);
    return (uint64_t)t.tv_sec * 1000 + (uint64_t)t.tv_nsec / 1000000;
}

int main(int argc, char **argv)
{
    struct sockaddr_un address = {.sun_family = AF_UNIX};
    struct sophia_9p_client wire, relay;
    struct sophia_la_client auth;
    struct sophia_ss shell;
    struct sophia_ss_config config = {sophia_launcher_hello(),
                                     SOPHIA_SF_LAUNCHER, 4096, 4, 8192, NULL, 0};
    struct sophia_session_pins pins;
    void *source;
    unsigned char wire_storage[69632], relay_storage[12288];
    const char *endpoint = getenv("SOPHIA_SHELL_9P_SOCKET");
    const char *channel = getenv("SOPHIA_LAUNCH_AUTH_FD");
    const char *pixels = getenv("SOPHIA_PIXEL_SOURCE_FD");
    if (argc != 2 || strcmp(argv[1], "--serve") || !endpoint || !channel ||
        strcmp(endpoint, "/t533.9p") || getenv("SOPHIA_SERVICE_9P_SOCKET") ||
        getenv("SOPHIA_SHELL_CONFIG") || getenv("SOPHIA_SHELL_BAR_THICKNESS"))
        return 2;
    int relay_fd = atoi(channel);
    if (!pixels || sophia_panel_source_map(atoi(pixels), &source))
        return 3;
    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    strcpy(address.sun_path, endpoint);
    if (fd < 0 || connect(fd, (struct sockaddr *)&address, sizeof address))
        return 4;
    if (sophia_session_pins_open(&pins, fd, relay_fd))
        return 5;
    if (sophia_9p_init(&wire, fd, 4096, 8, 32, wire_storage, sizeof wire_storage) ||
        sophia_9p_init(&relay, relay_fd, 4096, 1, 4, relay_storage, sizeof relay_storage) ||
        sophia_la_init(&auth, &wire, &relay, "shell", "launcher", now()))
        return 6;
    uint64_t deadline = now() + 10000;
    while (!sophia_la_ready(&auth)) {
        if (now() >= deadline || sophia_la_service(&auth, now(), 65536))
            return 7;
        usleep(1000);
    }
    size_t bytes = sophia_ss_storage_bytes(config.msize, config.queue_bytes);
    void *storage = malloc(bytes);
    if (!storage || sophia_ss_open_attached(&shell, &wire, sophia_la_root(&auth),
                                             &config, storage, bytes))
        return 8;
    while (sophia_ss_state(&shell) != SOPHIA_SS_READY) {
        if (now() >= deadline || sophia_ss_dispatch(&shell, POLLIN | POLLOUT, 65536, now()))
            return 9;
        usleep(1000);
    }
    /* The owner waits for this handler before it tests either signal.
     * A successful server negotiation can precede the client's last read. */
    if (signal(SIGTERM, done) == SIG_ERR)
        return 11;
    while (now() < deadline)
        usleep(10000);
    return 10;
}
