#define _GNU_SOURCE
#include "restrict.h"
#include <errno.h>
#include <limits.h>
#include <linux/capability.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <unistd.h>

static unsigned number(const char *text)
{
    char *end;
    errno = 0;
    unsigned long value = strtoul(text, &end, 10);
    if (errno || !*text || *end || *text < '0' || *text > '9' ||
        value == 0 || value > INT_MAX) {
        fprintf(stderr, "development sandbox: invalid numeric identity\n");
        exit(2);
    }
    return value;
}

/* PID 1 owns the whole tree. It never runs user code or keeps a copy
 * of the admission pipe while waiting for the auditor and its children. */
static int collect(pid_t child)
{
    struct __user_cap_header_struct header = {_LINUX_CAPABILITY_VERSION_3, 0};
    struct __user_cap_data_struct empty[2] = {{0}};
    if (syscall(SYS_close_range, 3u, ~0u, 0u) || prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) ||
        syscall(SYS_capset, &header, empty)) return 125;
    for (;;) {
        int status;
        pid_t pid = wait(&status);
        if (pid < 0 && errno == EINTR) continue;
        if (pid < 0) return 125;
        if (pid == child)
            return WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
    }
}

int main(int argc, char **argv)
{
    /* Ordinary, non-setuid helper from the root-owned bundle. No host
     * file descriptor or executable is selected by the development user. */
    if (argc < 11 || getpid() != 1 || getuid() || geteuid()) return 2;
    uid_t uid = number(argv[1]);
    gid_t gid = number(argv[2]);
    int end = 8;
    while (end < argc && strcmp(argv[end], "--")) {
        if (!strchr(argv[end], '=')) return 2;
        ++end;
    }
    if (end == 8 || end + 1 >= argc || argv[end + 1][0] != '/') return 2;
    argv[end] = NULL;
    if (development_root(argv[3], argv[4], argv[5], argv[6], argv[7], uid)) {
        perror("development sandbox: private root refused");
        return 2;
    }
    pid_t child = fork();
    if (child < 0) return 125;
    if (child) return collect(child);

    if (setsid() < 0 || development_drop(uid, gid, 1)) {
        perror("development sandbox: credential drop refused");
        return 2;
    }
    if (development_scope() || development_socket_filter()) {
        perror("development sandbox: confinement refused");
        return 2;
    }
    execve(argv[end + 1], argv + end + 1, argv + 8);
    perror("development sandbox: exec failed");
    return 2;
}
