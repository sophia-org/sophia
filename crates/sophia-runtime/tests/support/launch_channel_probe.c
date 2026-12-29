/* Independent descriptor-custody probe, not an authentication protocol peer. */
#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

static int channel = -1;

static int fail(const char *message) {
    fprintf(stderr, "launch probe: %s\n", message);
    /* Keep a failed probe alive long enough for the supervisor to record the
       spawn, so the parent can discriminate its descriptor observation. */
    if (channel >= 0) {
        (void)write(channel, "FAIL!\n", 6);
        struct pollfd pending = { .fd = channel, .events = POLLIN };
        if (poll(&pending, 1, 5000) > 0) {
            char byte;
            (void)read(channel, &byte, 1);
        }
    }
    return 1;
}

int main(int argc, char **argv) {
    if ((argc == 3 || argc == 4) && strcmp(argv[1], "--after-exec") == 0) {
        for (int i = 2; i < argc; i++) {
            if (fcntl(atoi(argv[i]), F_GETFD) != -1 || errno != EBADF)
                return fail("channel survived ordinary exec");
        }
        return 0;
    }
    const char *text = getenv("SOPHIA_LAUNCH_AUTH_FD");
    if (!text || !*text) return fail("missing channel");
    char *end = NULL;
    long number = strtol(text, &end, 10);
    if (*end || number < 3 || number > 0x7fffffff) return fail("invalid channel number");
    int fd = (int)number;
    int type = 0;
    socklen_t length = sizeof(type);
    if (getsockopt(fd, SOL_SOCKET, SO_TYPE, &type, &length) || type != SOCK_STREAM)
        return fail("not a stream");
    struct sockaddr address;
    length = sizeof(address);
    if (getpeername(fd, &address, &length) || address.sa_family != AF_UNIX)
        return fail("not a connected Unix channel");
    channel = fd;
    int issuer = -1;
    const char *issuer_text = getenv("SOPHIA_GRANT_ISSUER_FD");
    if (argc == 2 && strcmp(argv[1], "--issuer") == 0) {
        if (!issuer_text || !*issuer_text) return fail("issuer missing");
        long n = strtol(issuer_text, &end, 10);
        if (*end || n < 3 || n > 0x7fffffff || n == fd) return fail("invalid issuer fd");
        issuer = (int)n;
        length = sizeof(type);
        if (getsockopt(issuer, SOL_SOCKET, SO_TYPE, &type, &length) || type != SOCK_SEQPACKET)
            return fail("issuer not seqpacket");
        length = sizeof(address);
        if (getpeername(issuer, &address, &length) || address.sa_family != AF_UNIX)
            return fail("issuer not a connected Unix socket");
        if (send(issuer, "one", 3, MSG_NOSIGNAL) != 3 ||
            send(issuer, "four", 4, MSG_NOSIGNAL) != 4) return fail("issuer send");
    } else if (issuer_text) return fail("unexpected issuer");
    if (fcntl(fd, F_GETFD) != 0) return fail("handoff was not inheritable");
    if (argc == 2 && (strcmp(argv[1], "--host") == 0 || strcmp(argv[1], "--host-options") == 0)) {
        const char *marker = getenv("SOPHIA_HOST_PROBE");
        if (!marker || strcmp(marker, "preserved") != 0)
            return fail("host launch environment lost");
    } else if (getenv("HOME") || getenv("DISPLAY") || getenv("LD_PRELOAD")) {
        return fail("ambient environment");
    }

    if (argc == 2 && (strcmp(argv[1], "--options") == 0 || strcmp(argv[1], "--host-options") == 0)) {
        char cwd[4096];
        struct stat input, null_device;
        if (!getcwd(cwd, sizeof(cwd)) || strcmp(cwd, "/usr/bin") != 0)
            return fail("working directory lost");
        if (getenv("SOPHIA_REMOVED") || getenv("CARGO_MANIFEST_DIR"))
            return fail("removed environment survived");
        const char *restored = getenv("SOPHIA_RESTORED");
        if (!restored || strcmp(restored, "last") != 0)
            return fail("last environment selection lost");
        if (fstat(0, &input) || stat("/dev/null", &null_device) ||
            !S_ISCHR(input.st_mode) || input.st_rdev != null_device.st_rdev)
            return fail("stdin must be null");
    }

#ifdef SOPHIA_PROBE_NO_PROCFS
    /* Only the standalone trial can request a second, private stream.
       No role protocol or SDK adopts this test-only environment name. */
    int role = -1;
    const char *role_text = getenv("PROBE_ROLE_FD");
    if (role_text) {
        long n = strtol(role_text, &end, 10);
        if (*end || n < 3 || n > 0x7fffffff || n == fd || issuer >= 0)
            return fail("invalid role fd");
        role = (int)n;
        length = sizeof(type);
        if (getsockopt(role, SOL_SOCKET, SO_TYPE, &type, &length) || type != SOCK_STREAM)
            return fail("role not a stream");
        length = sizeof(address);
        if (getpeername(role, &address, &length) || address.sa_family != AF_UNIX)
            return fail("role not a connected Unix socket");
        if (fcntl(role, F_GETFD) != 0 || fcntl(role, F_SETFD, FD_CLOEXEC)
            || fcntl(role, F_GETFD) != FD_CLOEXEC)
            return fail("role CLOEXEC");
    }
    /* The portable trial has no procfs grant. Inspect the descriptor table
       directly under the inherited, unchanged descriptor limit. */
    int limit = getdtablesize();
    if (limit <= fd || limit <= role) return fail("fd limit");
    for (int i = 3; i < limit; i++) {
        if (i == fd || i == issuer || i == role) continue;
        if (fcntl(i, F_GETFD) != -1 || errno != EBADF)
            return fail("unrelated inherited descriptor");
    }
#else
    DIR *directory = opendir("/proc/self/fd");
    if (!directory) return fail("fd inventory");
    struct dirent *entry;
    while ((entry = readdir(directory))) {
        char *tail = NULL;
        long n = strtol(entry->d_name, &tail, 10);
        if (!*entry->d_name || *tail) continue;
        if (n > 2 && n != fd && n != issuer && n != dirfd(directory)) {
            closedir(directory);
            return fail("unrelated inherited descriptor");
        }
    }
    closedir(directory);
#endif
    /* What SDK adoption must do; this C observation does not qualify the SDK. */
    if (fcntl(fd, F_SETFD, FD_CLOEXEC) || (issuer >= 0 && fcntl(issuer, F_SETFD, FD_CLOEXEC))) return fail("set CLOEXEC");
#ifdef SOPHIA_PROBE_SINGLE_PROCESS
    /* The portable trial runs with process creation denied. */
    extern int check_wm_resources(void);
    if (fcntl(fd, F_GETFD) != FD_CLOEXEC) return fail("check CLOEXEC");
#ifdef SOPHIA_PROBE_NO_PROCFS
    if (role >= 0) {
        struct pollfd incoming = { .fd = role, .events = POLLIN };
        char byte;
        if (poll(&incoming, 1, 5000) <= 0 || read(role, &byte, 1) != 1
            || byte != 'R' || write(role, "ROLE", 4) != 4)
            return fail("role round trip");
    }
#endif
    if (check_wm_resources()) return fail("WM resource check");
#else
    pid_t child = fork();
    if (child < 0) return fail("fork");
    if (child == 0) {
        execl(argv[0], argv[0], "--after-exec", text, issuer_text, (char *)NULL);
        _exit(127);
    }
    int status;
    if (waitpid(child, &status, 0) != child || !WIFEXITED(status) || WEXITSTATUS(status))
        return fail("ordinary exec exclusion");
#endif
    if (write(fd, "READY\n", 6) != 6) return fail("write");
    struct pollfd pending = { .fd = fd, .events = POLLIN };
    if (poll(&pending, 1, 5000) <= 0) return fail("owner deadline");
    char byte;
    if (read(fd, &byte, 1) != 1 || byte != 'Q') return fail("owner answer");
    return 0;
}
