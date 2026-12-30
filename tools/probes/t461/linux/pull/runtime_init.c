/* PID 1 of the stock t461 guest only. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <grp.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/prctl.h>
#include <sys/reboot.h>
#include <sys/resource.h>
#include <sys/stat.h>

#include <sys/utsname.h>
#include <sys/wait.h>
#include <termios.h>
#include <unistd.h>

#define CHECK(x) do { if (!(x)) { \
    dprintf(2, "pull init failed at %d errno=%d %s\n", __LINE__, errno, #x); \
    if (getpid() == 1) reboot(RB_POWER_OFF); \
    _exit(70); } } while (0)

static void put(const char *file, const char *val)
{
    int fd = open(file, O_WRONLY | O_CLOEXEC);
    CHECK(fd >= 0 && write(fd, val, strlen(val)) == (ssize_t)strlen(val));
    CHECK(close(fd) == 0);
}

static void group(const char *path, const char *count, const char *memory)
{
    CHECK(mkdir(path, 0755) == 0 && chdir(path) == 0);
    put("pids.max", count);
    put("memory.max", memory);
    put("memory.swap.max", "0");
    CHECK(chown("cgroup.procs", 1000, 1000) == 0);
}

int main(int argc, char **argv)
{
    if (getpid() != 1) return 2;
    /* Bubblewrap needs a pivotable root. Keep PID 1 across the bind. */
    if (argc != 2 || strcmp(argv[1], "mounted")) {
        execl("/reroot", "/reroot", "/newroot", "/init", "mounted", NULL);
        CHECK(0);
    }
    CHECK(mount("proc", "/proc", "proc", 0, NULL) == 0);
    FILE *file = fopen("/proc/cmdline", "r");
    char cmd[256];
    CHECK(file && fgets(cmd, sizeof cmd, file) && fclose(file) == 0);
    CHECK(strstr(cmd, "sophia.t461=disposable"));
    struct utsname host;
    CHECK(uname(&host) == 0 && !strcmp(host.release, "6.18.71_1"));
    CHECK(mount("devtmpfs", "/dev", "devtmpfs", 0, NULL) == 0);
    CHECK(mount("none", "/cg", "cgroup2", 0, NULL) == 0);
    CHECK(mount("tmpfs", "/tmp", "tmpfs", 0, "mode=1777") == 0);
    put("/cg/cgroup.subtree_control", "+memory +pids");
    group("/cg/lab", "32", "335544320");
    put("cgroup.subtree_control", "+memory +pids");
    group("/cg/lab/helpers", "4", "33554432");
    bool placed = access("/placed", F_OK) == 0;
    if (placed) {
        /* Built below, inside the owner envelope. */
    } else if (access("/pressed", F_OK) == 0) {
        /* Any new charge here sleeps in the kernel for up to two seconds.
           One group per attempt. A used group keeps precharged pages per CPU
           that can satisfy the next helper without a new charge. */
        for (int i = 0; i < 32; ++i) {
            char leaf[32];
            snprintf(leaf, sizeof leaf, "/cg/lab/pressed%d", i);
            group(leaf, "2", "33554432");
            put("memory.high", "0");
        }
    } else if (access("/timing", F_OK) != 0 && access("/mixed", F_OK) != 0 && access("/workload", F_OK) != 0) {
        group("/cg/lab/load", "2", "33554432");
        put("memory.high", "8388608");
    }
    group("/cg/lab/owner", "24", "268435456");
    if (placed) {
        put("cgroup.subtree_control", "+memory +pids");
        group("/cg/lab/owner/intake", "4", "33554432");
        /* The trusted fixture turns pressure on after its first helper. */
        CHECK(chown("memory.high", 1000, 1000) == 0);
        group("/cg/lab/owner/session", "20", "234881024");
        CHECK(setenv("SOPHIA_INTAKE_CGROUP_ROOT", "/cg/lab/owner/intake", 1) == 0);
    }
    file = fopen("/proc/sys/kernel/io_uring_disabled", "r");
    CHECK(file && fgets(cmd, sizeof cmd, file) && fclose(file) == 0);
    CHECK(!strcmp(cmd, "0\n"));
    pid_t owner = fork();
    CHECK(owner >= 0);
    if (!owner) {
        put("cgroup.procs", "0");
        struct rlimit lock = {16777216, 16777216}, files = {128, 128};
        CHECK(setrlimit(RLIMIT_MEMLOCK, &lock) == 0);
        CHECK(setrlimit(RLIMIT_NOFILE, &files) == 0 && chdir("/") == 0);
        CHECK(setgroups(0, NULL) == 0 && setgid(1000) == 0 && setuid(1000) == 0);
        CHECK(prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0);
        dprintf(1, "pull guest=%s uid=%d lock=%lu\n", host.release, getuid(),
                (unsigned long)lock.rlim_cur);
        if (access("/mixed", F_OK) == 0) {
            execl("/owner", "/owner", "--exact",
                  "shell_transport::files::panel_trial::slow::pull_mixed::mixed_loans",
                  "--ignored", "--nocapture", "--test-threads=1", (char *)NULL);
            CHECK(0);
        }
        if (access("/workload", X_OK) == 0) {
            pid_t test = fork();
            CHECK(test >= 0);
            if (!test) {
                execl("/workload", "/workload", "--nocapture", "--test-threads=1", NULL);
                CHECK(0);
            }
            int result;
            CHECK(waitpid(test, &result, 0) == test && WIFEXITED(result) && WEXITSTATUS(result) == 0);
            execl("/owner", "/owner", "--ignored", "--nocapture", "--test-threads=1", NULL);
            CHECK(0);
        }
        execl("/owner", "/owner", NULL);
        CHECK(0);
    }
    int status;
    CHECK(waitpid(owner, &status, 0) == owner);
    CHECK(WIFEXITED(status) && WEXITSTATUS(status) == 0);
    CHECK(waitpid(-1, &status, WNOHANG) < 0 && errno == ECHILD);
    file = fopen("/cg/lab/cgroup.events", "r");
    CHECK(file && fgets(cmd, sizeof cmd, file) && fclose(file) == 0);
    CHECK(!strcmp(cmd, "populated 0\n"));
    dprintf(1, "pull guest complete\n");
    /* Finish the serial transcript before the kernel prints its shutdown line. */
    CHECK(tcdrain(STDOUT_FILENO) == 0);
    reboot(RB_POWER_OFF);
    return 1;
}
