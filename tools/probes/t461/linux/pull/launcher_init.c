/* Stock Linux, disposable pull guest only. */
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
    dprintf(2, "launcher init failed at %d errno=%d %s\n", __LINE__, errno, #x); \
    if (getpid() == 1) reboot(RB_POWER_OFF); \
    _exit(70); } } while (0)

static void put(const char *file, const char *val)
{
    int fd = open(file, O_WRONLY | O_CLOEXEC);
    CHECK(fd >= 0 && write(fd, val, strlen(val)) == (ssize_t)strlen(val));
    CHECK(close(fd) == 0);
}

static unsigned long count(const char *path)
{
    unsigned long n;
    FILE *f = fopen(path, "r");
    CHECK(f && fscanf(f, "%lu", &n) == 1 && fclose(f) == 0);
    return n;
}

static void group(const char *path, const char *count, const char *memory)
{
    CHECK(mkdir(path, 0755) == 0 && chdir(path) == 0);
    put("pids.max", count);
    put("memory.max", memory);
    put("memory.swap.max", "0");
    if (strcmp(path, "/cg/lab/owner/session"))
        CHECK(chown("cgroup.procs", 1000, 1000) == 0);
}

static void admission(const char *path)
{
    CHECK(chdir(path) == 0);
    unsigned long warning = count("memory.max") * 85 / 100;
    CHECK(count("memory.current") + 13UL * 1024 * 1024 <= warning);
    CHECK(count("memory.swap.max") == 0);
    char high[32];
    FILE *f = fopen("memory.high", "r");
    CHECK(f && fgets(high, sizeof high, f) && !strcmp(high, "max\n") && fclose(f) == 0);
}

static void empty(const char *path)
{
    char line[128];
    CHECK(chdir(path) == 0);
    FILE *f;
    for (int i = 0; ; ++i) {
        f = fopen("pids.current", "r");
        CHECK(f && fgets(line, sizeof line, f) && fclose(f) == 0);
        if (!strcmp(line, "0\n")) break;
        if (!i || i == 200)
            dprintf(1, "teardown path=%s attempt=%d tasks=%s", path, i, line);
        CHECK(i < 200);
        int status;
        pid_t orphan;
        while ((orphan = waitpid(-1, &status, WNOHANG)) > 0)
            dprintf(1, "teardown orphan=%d status=%d\n", orphan, status);
        CHECK(orphan == 0 || errno == ECHILD);
        usleep(10000);
    }
    f = fopen("cgroup.procs", "r");
    CHECK(f && fgetc(f) == EOF && feof(f) && fclose(f) == 0);
    f = fopen("cgroup.events", "r");
    CHECK(f && fgets(line, sizeof line, f) && !strcmp(line, "populated 0\n") && fclose(f) == 0);
}

#define MENU_TEST "live_session::metadata_shell::content::native_service::native_launcher_guest::"
#define SHELL_TEST "shell_component_processes::authentication::tests::linux_shell_request::guest::"
#if defined(SOPHIA_DIRECT_PAIRED_MENU_TEST)
#define GUEST_TEST MENU_TEST "paired::menu_input_while_the_panel_is_drawing"
#elif defined(SOPHIA_DIRECT_BAR_TEST)
#define GUEST_TEST SHELL_TEST "panel_reads_services_and_presents_beside_the_launcher"
#elif defined(SOPHIA_DIRECT_MENU_TEST)
#define GUEST_TEST MENU_TEST "direct_pull_menu_opens_draws_and_exits"
#elif defined(SOPHIA_DIRECT_SHELL_PAIR_TEST)
#define GUEST_TEST SHELL_TEST "packaged_pull_pair_shares_session_but_has_separate_leaves"
#elif defined(SOPHIA_DIRECT_SHELL_TEST)
#define GUEST_TEST SHELL_TEST "direct_launcher_logs_out_then_a_fault_kills_its_replacement"
#elif defined(SOPHIA_NAMED_BAR_TEST)
#define GUEST_TEST "live_session::metadata_shell::component_session::reconnect_tests::" \
    "one_output::guest::guest_a_real_pull_bar_stays_on_its_connectors_output"
#define WRAPPED_GUEST
#elif defined(SOPHIA_AGENT_BAR)
#define GUEST_TEST "live_session::metadata_shell::component_session::reconnect_tests::" \
    "one_output::guest::guest_an_agent_asks_for_a_bar_on_two_outputs"
#define WRAPPED_GUEST
#elif defined(SOPHIA_BAR_MATRIX)
#define GUEST_TEST "live_session::metadata_shell::component_session::reconnect_tests::" \
    "one_output::matrix::guest_one_connection_serves_both_outputs"
#define WRAPPED_GUEST
#else
#define GUEST_TEST MENU_TEST "guest_bemenu_opens_draws_and_exits"
#define WRAPPED_GUEST
#endif

int main(int argc, char **argv)
{
    if (getpid() != 1) return 2;
#ifndef WRAPPED_GUEST
    (void)argc;
    (void)argv;
#else
    /* Move off initramfs without changing PID 1. */
    if (argc != 2 || strcmp(argv[1], "mounted")) {
        execl("/reroot", "/reroot", "/newroot", "/init", "mounted", NULL);
        CHECK(0);
    }
#endif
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
    group("/cg/lab", "4096", "8589934592");
    put("cgroup.subtree_control", "+memory +pids");
    group("/cg/lab/p1", "16", "134217728");
    group("/cg/lab/p2", "16", "134217728");
#if defined(SOPHIA_NAMED_BAR_TEST) || defined(SOPHIA_AGENT_BAR) || defined(SOPHIA_BAR_MATRIX)
    /* A leaf serves one launch. The named bar makes four, the agent's three, and
     * the matrix four when a bar loses its output. */
    group("/cg/lab/p3", "16", "134217728");
    group("/cg/lab/p4", "16", "134217728");
#endif
    group("/cg/lab/owner", "2048", "4294967296");
    put("cgroup.subtree_control", "+memory +pids");
    group("/cg/lab/owner/session", "1536", "3221225472");
    group("/cg/lab/owner/intake", "512", "1073741824");
    admission("/cg/lab");
    admission("/cg/lab/owner");
    admission("/cg/lab/owner/session");
    admission("/cg/lab/owner/intake");
    CHECK(count("pids.peak") == 0);
    // Pressure control before fork.
    pid_t pid = fork();
    CHECK(pid >= 0);
    if (!pid) {
        put("/cg/lab/owner/session/cgroup.procs", "0");
        CHECK(setenv("SOPHIA_INTAKE_CGROUP_ROOT", "/cg/lab/owner/intake", 1) == 0);
#ifdef SOPHIA_AGENT_BAR
        CHECK(setenv("SOPHIA_AGENT_BAR", SOPHIA_AGENT_BAR, 1) == 0);
#endif
#ifdef SOPHIA_BAR_MATRIX
        CHECK(setenv("SOPHIA_BAR_MATRIX", SOPHIA_BAR_MATRIX, 1) == 0);
#endif
        struct rlimit files = {256, 256};
        CHECK(setrlimit(RLIMIT_NOFILE, &files) == 0);
        struct rlimit lock = {64 * 1024 * 1024, 64 * 1024 * 1024};
        CHECK(setrlimit(RLIMIT_MEMLOCK, &lock) == 0 && chdir("/") == 0);
        CHECK(setgroups(0, NULL) == 0 && setgid(1000) == 0 && setuid(1000) == 0);
        CHECK(prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0);
        CHECK(freopen("/dev/null", "r", stdin) != NULL);
        dprintf(1, "launcher guest=%s uid=%d lock=%lu\n", host.release, getuid(),
                (unsigned long)lock.rlim_cur);
        execl("/owner", "/owner", "--exact", GUEST_TEST,
              "--ignored", "--nocapture", "--test-threads=1", NULL);
        CHECK(0);
    }
    /* Reap orphans as well. An unreaped one would keep its leaf occupied. */
    int status;
    pid_t gone;
    while ((gone = wait(&status)) != pid) CHECK(gone > 0);
    CHECK(WIFEXITED(status) && WEXITSTATUS(status) == 0);
    empty("/cg/lab/p1");
    empty("/cg/lab/p2");
#if defined(SOPHIA_NAMED_BAR_TEST) || defined(SOPHIA_AGENT_BAR) || defined(SOPHIA_BAR_MATRIX)
    empty("/cg/lab/p3");
    empty("/cg/lab/p4");
#endif
    empty("/cg/lab/owner/session");
    empty("/cg/lab/owner/intake");
    unsigned long tasks = count("pids.peak");
    unsigned long bytes = count("memory.peak");
    CHECK(tasks > 0 && tasks <= 512 && count("pids.max") == 512);
    CHECK(count("memory.max") == 1073741824UL && count("memory.swap.current") == 0);
    empty("/cg/lab/owner");
    empty("/cg/lab");
    dprintf(1, "pull-intake pids_peak=%lu memory_peak=%lu final=empty\n", tasks, bytes);
    dprintf(1, "launcher guest complete owner=0 p1=empty p2=empty parent=empty\n");
    /* Finish the serial transcript before the kernel prints its shutdown line. */
    CHECK(tcdrain(STDOUT_FILENO) == 0);
    reboot(RB_POWER_OFF);
    return 1;
}
