/* Stock Linux, disposable guest only. Runs the two-window failure tests. */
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
#include <sys/wait.h>
#include <termios.h>
#include <unistd.h>

#define CHECK(x) do { if (!(x)) { \
    dprintf(2, "window failure init failed at %d errno=%d %s\n", __LINE__, errno, #x); \
    if (getpid() == 1) { tcdrain(2); reboot(RB_POWER_OFF); } \
    _exit(70); } } while (0)

#define TESTS "namespace_launch::tests::window_dispatch::window_failure::"
#define PRESSURE TESTS "measured_pressure_cancels_before_a_read"

static void put(const char *file, const char *val)
{
    int fd = open(file, O_WRONLY | O_CLOEXEC);
    CHECK(fd >= 0 && write(fd, val, strlen(val)) == (ssize_t)strlen(val) && close(fd) == 0);
}

static void group(const char *path, const char *memory)
{
    CHECK(mkdir(path, 0755) == 0 && chdir(path) == 0);
    put("memory.max", memory);
    put("memory.swap.max", "0");
}

static void owner(bool pressure)
{
    pid_t pid = fork();
    CHECK(pid >= 0);
    if (!pid) {
        if (pressure) {
            put("/cg/lab/owner/session/cgroup.procs", "0");
            CHECK(setenv("SOPHIA_INTAKE_CGROUP_ROOT", "/cg/lab/owner/intake", 1) == 0);
        }
        CHECK(chdir("/") == 0);
        struct rlimit files = {256, 256}, lock = {64 << 20, 64 << 20};
        CHECK(setrlimit(RLIMIT_NOFILE, &files) == 0 && setrlimit(RLIMIT_MEMLOCK, &lock) == 0);
        CHECK(setgroups(0, NULL) == 0 && setgid(1000) == 0 && setuid(1000) == 0);
        CHECK(prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0);
        CHECK(freopen("/dev/null", "r", stdin) != NULL);
        /* One thread: each test finds its helpers among this process's children. */
        if (pressure)
            execl("/owner", "/owner", "--exact", PRESSURE, "--ignored", "--nocapture",
                  "--test-threads=1", NULL);
        else
            execl("/owner", "/owner", TESTS, "--skip", PRESSURE, "--ignored", "--nocapture",
                  "--test-threads=1", NULL);
        CHECK(0);
    }
    int status;
    CHECK(waitpid(pid, &status, 0) == pid);
    CHECK(WIFEXITED(status) && WEXITSTATUS(status) == 0);
    /* PID 1 inherits any helper that outlived its owner. */
    while ((pid = waitpid(-1, &status, 0)) > 0) dprintf(1, "orphan pid=%d\n", pid);
    CHECK(errno == ECHILD);
}

int main(void)
{
    if (getpid() != 1) return 2;
    CHECK(mount("proc", "/proc", "proc", 0, NULL) == 0);
    char cmd[256];
    FILE *file = fopen("/proc/cmdline", "r");
    CHECK(file && fgets(cmd, sizeof cmd, file) && fclose(file) == 0);
    CHECK(strstr(cmd, "sophia.t461=disposable"));
    CHECK(mount("devtmpfs", "/dev", "devtmpfs", 0, NULL) == 0);
    CHECK(mount("tmpfs", "/tmp", "tmpfs", 0, "mode=1777") == 0);
    owner(false);
    /* Only the pressure case has groups and the monitor. */
    CHECK(mount("none", "/cg", "cgroup2", 0, NULL) == 0);
    put("/cg/cgroup.subtree_control", "+memory");
    group("/cg/lab", "1610612736");
    put("cgroup.subtree_control", "+memory");
    group("/cg/lab/owner", "1342177280");
    put("cgroup.subtree_control", "+memory");
    CHECK(chown("cgroup.procs", 1000, 1000) == 0);
    group("/cg/lab/owner/session", "1073741824");
    group("/cg/lab/owner/intake", "134217728");
    CHECK(chown("cgroup.procs", 1000, 1000) == 0 && chown("memory.high", 1000, 1000) == 0);
    owner(true);
    dprintf(1, "window failure guest complete\n");
    CHECK(tcdrain(STDOUT_FILENO) == 0);
    reboot(RB_POWER_OFF);
    return 1;
}
