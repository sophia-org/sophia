/* Only the disposable initramfs init opens the test device. */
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
#include <sys/syscall.h>
#include <sys/utsname.h>
#include <sys/wait.h>
#include <unistd.h>

#define CHECK(x) do { if (!(x)) { \
    dprintf(2, "slot init failed at %d errno=%d %s\n", __LINE__, errno, #x); \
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
    group("/cg/lab", "64", "536870912");
    put("cgroup.subtree_control", "+memory +pids");
    for (int i = 1; i <= 6; ++i) {
        char path[64];
        snprintf(path, sizeof path, "/cg/lab/p%d", i);
        group(path, "6", "33554432");
    }
    group("/cg/lab/owner", "24", "268435456");
    int module = open("/copy_lab.ko", O_RDONLY | O_CLOEXEC);
    CHECK(module >= 0 && syscall(SYS_finit_module, module, "", 0) == 0);
    CHECK(close(module) == 0);
    int device = open("/dev/t461-copy", O_RDWR);
    CHECK(device > 2);
    pid_t pid = fork();
    CHECK(pid >= 0);
    if (!pid) {
        put("cgroup.procs", "0");
        struct rlimit files = {256, 256};
        CHECK(setrlimit(RLIMIT_NOFILE, &files) == 0);
        struct rlimit lock = {16 * 1024 * 1024, 16 * 1024 * 1024};
        CHECK(setrlimit(RLIMIT_MEMLOCK, &lock) == 0 && chdir("/") == 0);
        CHECK(setgroups(0, NULL) == 0 && setgid(1000) == 0 && setuid(1000) == 0);
        CHECK(prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0);
        CHECK(dup2(device, 0) == 0 && close(device) == 0);
        dprintf(1, "slot guest=%s uid=%d lock=%lu\n", host.release, getuid(),
                (unsigned long)lock.rlim_cur);
#ifdef T461_DISPATCH
        execl("/owner", "/owner", "--exact",
              "namespace_launch::tests::window_dispatch::guest_fixed_slot_publication",
              "--ignored", "--nocapture", "--test-threads=1", NULL);
#else
        execl("/owner", "/owner", NULL);
#endif
        CHECK(0);
    }
    int status;
    CHECK(close(device) == 0);
    CHECK(waitpid(pid, &status, 0) == pid);
    CHECK(WIFEXITED(status) && WEXITSTATUS(status) == 0);
    file = fopen("/cg/lab/cgroup.events", "r");
    CHECK(file && fgets(cmd, sizeof cmd, file) && fclose(file) == 0);
    CHECK(!strcmp(cmd, "populated 0\n"));
    dprintf(1, "slot guest complete\n");
    reboot(RB_POWER_OFF);
    return 1;
}
