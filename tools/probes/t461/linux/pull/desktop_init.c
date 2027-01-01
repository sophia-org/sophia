/* Stock diskless KVM guest. Reuse the stock guest's checks and bounded drain. */
#define main single_launcher_init
#include "launcher_init.c"
#undef main

#define BASE "/sys/fs/cgroup/sophia-pull"
#define LOGIN BASE "/u1000"
#define OWNER LOGIN "/owner"
#define SESSION OWNER "/session"
#define INTAKE OWNER "/intake"
#define NATIVE LOGIN "/native"
#define SHELL LOGIN "/shell"
#define APP LOGIN "/app"

/* As the login does, mib 0 leaves memory and swap to the host. */
static void scope(const char *path, int mib, int tasks, int tree, int migrate)
{
    char count[16], memory[24];
    snprintf(count, sizeof count, "%d", tasks);
    snprintf(memory, sizeof memory, "%lu", (unsigned long)mib << 20);
    group(path, count, mib ? memory : "max");
    if (!mib) put("memory.swap.max", "max");
    CHECK(!chown("cgroup.procs", migrate ? 1000 : 0, 0));
    if (tree) put("cgroup.subtree_control", "+memory +pids");
}

static void leaves(const char *path, int count, int mib)
{
    char leaf[128];
    for (int i = 1; i <= count; i++) {
        snprintf(leaf, sizeof leaf, "%s/p%d", path, i);
        scope(leaf, mib, 24, 0, 1);
    }
}

#include <sys/mman.h>

static void ballast(void)
{
    pid_t pid = fork();
    CHECK(pid >= 0);
    if (!pid) {
        put(INTAKE "/cgroup.procs", "0");
        size_t len = 8 << 20;
        volatile char *buf = mmap(NULL, len, PROT_READ | PROT_WRITE,
                                  MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        CHECK(buf != MAP_FAILED);
        for (size_t i = 0; i < len; i += 4096) buf[i] = 1;
        raise(SIGSTOP);
        _exit(0);
    }
    int status;
    CHECK(waitpid(pid, &status, WUNTRACED) == pid && WIFSTOPPED(status));
    FILE *handle = fopen("/ballast", "w");
    CHECK(handle && fprintf(handle, "%d\n", pid) > 0 && !fclose(handle));
}

int main(int argc, char **argv)
{
    if (getpid() != 1) return 2;
    if (argc != 2 || strcmp(argv[1], "mounted")) {
        execl("/reroot", "/reroot", "/newroot", "/init", "mounted", NULL);
        CHECK(0);
    }
    CHECK(!mount("proc", "/proc", "proc", 0, NULL));
    char cmd[512];
    FILE *f = fopen("/proc/cmdline", "r");
    CHECK(f && fgets(cmd, sizeof cmd, f) && !fclose(f) && strstr(cmd, "sophia.t461=disposable"));
    CHECK(!mount("devtmpfs", "/dev", "devtmpfs", 0, NULL));
    CHECK(!mount("sysfs", "/sys", "sysfs", 0, NULL));
    CHECK(!mount("none", "/sys/fs/cgroup", "cgroup2", 0, NULL));
    CHECK(!mount("tmpfs", "/tmp", "tmpfs", 0, "mode=1777"));
    put("/sys/fs/cgroup/cgroup.subtree_control", "+memory +pids");
    CHECK(!mkdir(BASE, 0755));
    put(BASE "/cgroup.subtree_control", "+memory +pids");
    scope(LOGIN,0,5632,1,1);
    scope(OWNER,4096,2048,1,1);
    scope(SESSION,3072,1536,0,0);
    scope(INTAKE,1024,512,0,1);
    scope(NATIVE,3072,1536,1,0);
    leaves(NATIVE,64,256);
    scope(SHELL,1024,512,1,0);
    leaves(SHELL,32,128);
    scope(APP,0,1536,0,1);
    char target[32];
    f = fopen("/target", "r");
    CHECK(f && fgets(target, sizeof target, f) && !fclose(f));
    if (!strcmp(target, "boot-intake\n")) ballast();
    CHECK(!chdir("/") && !system("/bin/sh /prep"));
    // Keep fixture children with PID 1. Only Session descendants can reach this subreaper.
    pid_t monitor = fork();
    CHECK(monitor >= 0);
    int status;
    if (monitor) {
        pid_t gone;
        while ((gone = wait(&status)) != monitor) CHECK(gone > 0);
        CHECK(WIFEXITED(status) && !WEXITSTATUS(status));
        CHECK(!tcdrain(1));
        reboot(RB_POWER_OFF);
        return 1;
    }
    CHECK(!prctl(PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0));
    pid_t child = fork();
    CHECK(child >= 0);
    if (!child) {
        put(SESSION "/cgroup.procs", "0");
        struct rlimit lock = {1280UL<<20, 1280UL<<20};
        CHECK(!setrlimit(RLIMIT_MEMLOCK, &lock));
        CHECK(!setgroups(0,NULL) && !setgid(1000) && !setuid(1000));
        CHECK(!prctl(PR_SET_NO_NEW_PRIVS,1,0,0,0));
        CHECK(freopen("/dev/null","r",stdin));
        CHECK(!setenv("SOPHIA_NATIVE_CGROUP_ROOT",NATIVE,1));
        CHECK(!setenv("SOPHIA_SHELL_CGROUP_ROOT",SHELL,1));
        CHECK(!setenv("SOPHIA_INTAKE_CGROUP_ROOT",INTAKE,1));
        CHECK(!setenv("SOPHIA_APPLICATION_CGROUP_ROOT",APP,1));
        execl("/bin/sh","sh","/launch",NULL);
        CHECK(0);
    }
    CHECK(waitpid(child, &status, 0) == child);
    dprintf(1,"desktop exit=%d\n",status);
    empty(LOGIN);
    dprintf(1,"desktop drained\n");
    CHECK(WIFEXITED(status) && !WEXITSTATUS(status));
    pid_t extra = waitpid(-1, &status, WNOHANG);
    if (extra >= 0) dprintf(1,"teardown orphan=%d\n",extra);
    CHECK(extra == -1 && errno == ECHILD);
    dprintf(1,"desktop subreaper children=none\n");
    _exit(0);
}
