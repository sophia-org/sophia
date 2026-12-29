/* Extra checks for the shared descriptor fixture, inside the ARM64 guest. */
#include <errno.h>
#include <fcntl.h>
#include <spawn.h>
#include <stdint.h>
#include <stdio.h>
#include <sys/wait.h>
#include <unistd.h>
#include "sandbox_profile.h"

extern int __mac_syscall(const char *, int, void *);
#define PROGRAM "/channel-probe"

static int creation_denied(void) {
    pid_t child = fork();
    if (child == 0) _exit(0);
    if (child > 0) {
        waitpid(child, NULL, 0);
        return 0;
    }
    if (errno != EPERM) return 0;
    char *args[] = {PROGRAM, "--after-exec", "-1", NULL};
    char *env[] = {NULL};
    int result = posix_spawn(&child, PROGRAM, NULL, NULL, args, env);
    if (result == 0) waitpid(child, NULL, 0);
    return result == EPERM;
}

/* The common launch fixture invokes this hook after the first role round trip. */
int check_wm_resources(void) {
    int fd = open(PROGRAM, O_RDONLY);
    if (fd < 0 || close(fd) || !creation_denied()) {
        fprintf(stderr, "expected one readable program and no process creation\n");
        return 1;
    }
    uint32_t ack = 0;
    if (__mac_syscall(SB_POLICY_NAME, SB_CALL_RETIRE_PROGRAM, &ack) || ack != SB_PROGRAM_ACK ||
        open(PROGRAM, O_RDONLY) != -1 || errno != EPERM || !creation_denied()) {
        fprintf(stderr, "expected retirement to remove reads and preserve process restrictions\n");
        return 1;
    }
    return 0;
}
