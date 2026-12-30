/* Disposable diskless guest only. One fresh owner + descendant budget per SDK. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <grp.h>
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
    dprintf(2, "pull shell failed line=%d errno=%d %s\n", __LINE__, errno, #x); \
    if (getpid() == 1) reboot(RB_POWER_OFF); \
    _exit(70); } } while (0)

static void put(const char *file, const char *val)
{
    int fd = open(file, O_WRONLY | O_CLOEXEC);
    CHECK(fd >= 0 && write(fd, val, strlen(val)) == (ssize_t)strlen(val));
    CHECK(close(fd) == 0);
}

static unsigned long count(const char *file)
{
    FILE *f = fopen(file, "r");
    unsigned long n;
    CHECK(f && fscanf(f, "%lu", &n) == 1 && fclose(f) == 0);
    return n;
}

static void no_events(const char *file)
{
    FILE *f = fopen(file, "r");
    unsigned long n;
    int rows = 0;
    CHECK(f);
    while (fscanf(f, "%*s %lu", &n) == 1) {
        CHECK(n == 0);
        ++rows;
    }
    CHECK(rows && feof(f) && fclose(f) == 0);
}

static void run(const char *sdk, const char *peer)
{
    CHECK(chdir("/cg") == 0 && mkdir(sdk, 0755) == 0 && chdir(sdk) == 0);
    put("pids.max", "32");
    put("memory.max", "268435456");
    put("memory.swap.max", "0");
    CHECK(count("pids.max") == 32 && count("memory.max") == 268435456);
    CHECK(count("memory.swap.max") == 0 && count("pids.current") == 0);
    CHECK(mount("tmpfs", "/tmp", "tmpfs", 0, "mode=1777") == 0);
    CHECK(chown("cgroup.procs", 1000, 1000) == 0);
    put("cgroup.subtree_control", "+memory +pids");
    CHECK(mkdir("owner", 0755) == 0);
    for (int i = 1; i <= 5; ++i) {
        char leaf[16];
        snprintf(leaf, sizeof leaf, "s%d", i);
        CHECK(mkdir(leaf, 0755) == 0 && chdir(leaf) == 0);
        put("pids.max", "6");
        put("memory.max", "33554432");
        put("memory.swap.max", "0");
        CHECK(chown("cgroup.procs", 1000, 1000) == 0 && chdir("..") == 0);
    }
    pid_t pid = fork();
    CHECK(pid >= 0);
    if (!pid) {
        CHECK(chdir("owner") == 0);
        put("cgroup.procs", "0");
        CHECK(count("cgroup.procs") == (unsigned long)getpid());
        struct rlimit files = {256, 256};
        struct rlimit lock = {64 * 1024 * 1024, 64 * 1024 * 1024};
        CHECK(setrlimit(RLIMIT_NOFILE, &files) == 0);
        CHECK(setrlimit(RLIMIT_MEMLOCK, &lock) == 0);
        CHECK(chdir("/") == 0 && freopen("/dev/null", "r", stdin));
        CHECK(setgroups(0, NULL) == 0 && setgid(1000) == 0 && setuid(1000) == 0);
        CHECK(prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0);
        CHECK(clearenv() == 0 && setenv("SOPHIA_PRIVATE_PANEL_PEER", peer, 1) == 0);
        CHECK(setenv("SOPHIA_PULL_PARENT", sdk, 1) == 0);
        CHECK(setenv("SOPHIA_PULL_GUEST", "1", 1) == 0);
        dprintf(1, "pull shell start=%s uid=%u gid=%u peer=%s\n", sdk, getuid(), getgid(), peer);
        execl("/owner", "/owner", "--exact",
              "shell_component_connections::panel::tests::progress::peers::sdk_pull_frames",
              "--ignored", "--nocapture", "--test-threads=1", (char *)NULL);
        CHECK(0);
    }
    int status;
    CHECK(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && WEXITSTATUS(status) == 0);
    CHECK(count("pids.current") == 0 && count("memory.swap.current") == 0);
    no_events("cgroup.events");
    no_events("pids.events");
    no_events("memory.events");
    unsigned long peak = count("pids.peak"), bytes = count("memory.peak");
    CHECK(peak >= 3 && peak <= 32 && bytes > 0 && bytes <= 268435456);
    CHECK(umount("/tmp") == 0);
    dprintf(1, "pull shell done=%s tasks=%lu bytes=%lu empty=1 events=0\n", sdk, peak, bytes);
}

int main(int argc, char **argv)
{
    if (getpid() != 1) return 2;
    if (argc != 2 || strcmp(argv[1], "mounted")) {
        execl("/reroot", "/reroot", "/newroot", "/init", "mounted", NULL);
        CHECK(0);
    }
    struct utsname host;
    CHECK(uname(&host) == 0 && !strcmp(host.release, "6.18.71_1"));
    CHECK(mount("proc", "/proc", "proc", 0, NULL) == 0);
    FILE *f = fopen("/proc/cmdline", "r");
    char cmd[256];
    CHECK(f && fgets(cmd, sizeof cmd, f) && fclose(f) == 0);
    CHECK(strstr(cmd, "sophia.t461=disposable"));
    CHECK(mount("devtmpfs", "/dev", "devtmpfs", 0, NULL) == 0);
    CHECK(mount("none", "/cg", "cgroup2", 0, NULL) == 0);
    put("/cg/cgroup.subtree_control", "+memory +pids");
    dprintf(1, "pull shell guest=%s\n", host.release);
    run("c", "/usr/bin/pull-c");
    run("rs", "/usr/bin/pull-rs");
    dprintf(1, "pull shell complete\n");
    /* Finish the serial transcript before the kernel prints its shutdown line. */
    CHECK(tcdrain(STDOUT_FILENO) == 0);
    reboot(RB_POWER_OFF);
    return 1;
}
