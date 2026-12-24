// Build separate entrypoints for the authenticated greetd child and agetty. Never setuid.
#define _GNU_SOURCE
#include <elogind/sd-login.h>
#include <errno.h>
#include <fcntl.h>
#include <grp.h>
#include <linux/kd.h>
#include <linux/vt.h>
#include <poll.h>
#include <pwd.h>
#include <security/pam_misc.h>
#include <signal.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/prctl.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/sysmacros.h>
#include <sys/wait.h>
#include <termios.h>
#include <unistd.h>

#if defined(SOPHIA_WINDOW_TRIAL) && (defined(SOPHIA_REMOTE) || defined(SOPHIA_GREETD) || defined(SOPHIA_DESKTOP))
#error "The window trial requires the independent local tty login"
#endif
#ifdef SOPHIA_REMOTE
#if defined(SOPHIA_GREETD) || defined(SOPHIA_DESKTOP)
#error "The remote trial uses the independent tty login only"
#endif
#define BASE "/opt/sophia-remote-login"
#define LOGIN_VT 8
#define LAUNCHER "sophia-remote-login"
#define TRIAL_NAME "Sophia remote trial"

// Ask the same protected policy reader before prompting or spending a login.
static bool remote_enabled(void) {
    char parent[32];
    snprintf(parent, sizeof parent, "%d", getpid());
    pid_t pid = fork();
    if (pid < 0) return false;
    if (!pid) {
        char *args[] = {LAUNCHER, "--check-enabled", parent, NULL};
        char *env[] = {NULL};
        if (!close_range(3, ~0U, 0)) execve(BASE "/" LAUNCHER, args, env);
        _exit(1);
    }
    int status;
    pid_t done;
    do { done = waitpid(pid, &status, 0); } while (done < 0 && errno == EINTR);
    return done == pid && WIFEXITED(status) && !WEXITSTATUS(status);
}
#else
#define LAUNCHER "sophia-assistant-login"
#ifdef SOPHIA_WINDOW_TRIAL
#define TRIAL_NAME "Sophia disposable window input trial"
#else
#define TRIAL_NAME "Sophia Assistant trial"
#endif
#ifdef SOPHIA_GREETD
#ifdef SOPHIA_DESKTOP
#define BASE "/opt/sophia-assistant-desktop"
#define RESUME "--resume-pending"
#else
#define BASE "/opt/sophia-assistant-login"
#endif
#define LOGIN_VT 7
#else
#ifdef SOPHIA_WINDOW_TRIAL
#define BASE "/opt/sophia-window-trial"
#else
#define BASE "/opt/sophia-assistant-trial"
#endif
#define LOGIN_VT 8
#endif
#endif
#ifndef RESUME
#define RESUME "--resume"
#endif
#define STATE BASE "/state"

static bool active(void) {
    struct vt_stat state;
    return ioctl(0, VT_GETSTATE, &state) == 0 && state.v_active == LOGIN_VT &&
           tcgetpgrp(0) == getpgrp();
}

static bool same_login(uid_t uid, const char *id) {
    char *own = NULL;
    unsigned vt;
    uid_t owner;
    bool ok = sd_pid_get_session(0, &own) >= 0 && (!id || !strcmp(id, own)) &&
              sd_session_get_uid(own, &owner) >= 0 && owner == uid &&
              sd_session_get_vt(own, &vt) >= 0 && vt == LOGIN_VT &&
              sd_session_is_active(own) > 0 && sd_session_is_remote(own) == 0 && active();
    free(own);
    return ok;
}

#ifndef SOPHIA_GREETD
// Pin the exact event directory selected at installation. Never scan for a substitute.
static int keyboard(void) {
    struct stat device;
    char path[96];
    if (stat("keyboard", &device) || !S_ISCHR(device.st_mode) || major(device.st_rdev) != 13)
        return -1;
    snprintf(path, sizeof path, "/sys/dev/char/13:%u", minor(device.st_rdev));
    return open(path, O_PATH | O_DIRECTORY | O_CLOEXEC);
}
#endif

static void terminate(pid_t child) {
    if (child <= 0) return;
    kill(child, SIGKILL);
    while (waitpid(child, NULL, 0) < 0 && errno == EINTR) {}
}

// Direct libinput access for the guard only. Never add the account to a group.
static int guard_groups(const char *user) {
    struct group *group = getgrnam("input");
    if (group && group->gr_gid != 0)
        for (char **p = group->gr_mem; *p; p++)
            if (!strcmp(user, *p)) return setgroups(1, &group->gr_gid);
    return setgroups(0, NULL);
}

// Use the normal independent emergency guard. Only its pipe can arm startup.
static pid_t guard(const char *user, uid_t uid, gid_t gid, const char *owner) {
    int fds[2];
    if (pipe2(fds, O_CLOEXEC)) return -1;
    pid_t pid = fork();
    if (!pid) {
        char parent[64];
        snprintf(parent, sizeof parent, "--owner-pid=%s", owner);
        int null = open("/dev/null", O_RDWR);
        if (null < 0 || dup2(null, 0) < 0 || dup2(null, 2) < 0 || dup2(fds[1], 1) < 0 ||
            chdir("/") || guard_groups(user) || setgid(gid) ||
            setuid(uid) || prctl(PR_SET_PDEATHSIG, SIGKILL) ||
            getppid() != atoi(owner) || close_range(3, ~0U, 0)) _exit(1);
        execl(BASE "/sophia", "sophia", "session", "input-guard", "--input-seat=seat0",
              "--arming=automatic", "--armed-file=/dev/null",
              "--triggered-file=/dev/null", parent, (char *)NULL);
        _exit(1);
    }
    close(fds[1]);
    struct pollfd fd = { .fd = fds[0], .events = POLLIN };
    char line[512] = {0};
    size_t used = 0;
    while (pid > 0 && used < sizeof line - 1 && poll(&fd, 1, 3000) == 1) {
        ssize_t n = read(fd.fd, line + used, sizeof line - 1 - used);
        if (n <= 0) break;
        used += n;
        if (strstr(line, "\nsophia_session_input_guard schema=1 status=armed\n")) {
            // Keep the reader until process exit so the guard can report its trigger.
            return pid;
        }
    }
    close(fd.fd);
    terminate(pid);
    return -1;
}

#if defined(SOPHIA_DESKTOP) || defined(SOPHIA_REMOTE) || defined(SOPHIA_WINDOW_TRIAL)
// Exists from an authenticated start until a clean end. While it remains, the
// entry refuses another start. Only an administrator clears it.
#define MARKER STATE "/unfinished"

static bool sync_state(void) {
    int dir = open(STATE, O_DIRECTORY | O_RDONLY | O_CLOEXEC);
    bool ok = dir >= 0 && !fsync(dir);
    if (dir >= 0) close(dir);
    return ok;
}

static bool begin(void) {
    int fd = open(MARKER, O_CREAT | O_EXCL | O_WRONLY | O_CLOEXEC, 0600);
    if (fd < 0) return false;
    close(fd);
    return sync_state();
}

static bool finish(void) {
    return !unlink(MARKER) && sync_state();
}
#endif

static bool supervise(int key, const char *user, uid_t uid, gid_t gid) {
    char parent[32];
    snprintf(parent, sizeof parent, "%d", getpid());
    pid_t watcher = guard(user, uid, gid, parent);
    if (watcher < 0) return false;
    // Spend creation before starting the supervisor, even if startup subsequently fails.
    int first = open("started", O_CREAT | O_EXCL | O_WRONLY | O_CLOEXEC, 0600);
    bool ready = first < 0 && errno == EEXIST;
    if (first >= 0) {
        int dir = open(".", O_DIRECTORY | O_RDONLY | O_CLOEXEC);
        ready = dir >= 0 && !fsync(dir);
        if (dir >= 0) close(dir);
        close(first);
    }
    sigset_t signals, saved;
    sigemptyset(&signals);
    sigaddset(&signals, SIGCHLD);
    sigaddset(&signals, SIGTERM);
    sigaddset(&signals, SIGINT);
    sigaddset(&signals, SIGHUP);
    if (!ready || !active() || sigprocmask(SIG_BLOCK, &signals, &saved)) {
        terminate(watcher);
        return false;
    }
    pid_t child = fork();
    if (!child) {
        if (sigprocmask(SIG_SETMASK, &saved, NULL) || setpgid(0, 0) || dup2(key, 0) < 0 ||
            close_range(3, ~0U, 0)) _exit(1);
        char *env[] = {NULL};
#ifdef SOPHIA_WINDOW_TRIAL
        // One use. Pass the PAM session and pinned directory, never a device fd.
        char *session = NULL;
        if (first < 0 || sd_pid_get_session(0, &session) < 0 || dup2(0, 3) < 0 ||
            !freopen("/dev/null", "r", stdin)) _exit(1);
        char *args[] = {"python3", "-ISBu", BASE "/seat.py", parent, session, NULL};
        execve("/usr/bin/python3", args, env);
#else
        char *args[] = {LAUNCHER, first >= 0 ? "--create" : RESUME, parent, NULL};
        execve(BASE "/" LAUNCHER, args, env);
#endif
        _exit(1);
    }
    bool ok = false;
    while (child > 0) {
        int status, event;
        pid_t done = waitpid(-1, &status, WNOHANG);
        if (done == child) {
            ok = WIFEXITED(status) && !WEXITSTATUS(status);
            break;
        }
        if (done == watcher) watcher = -1;
        if (watcher <= 0 || done < 0 || (!done && (sigwait(&signals, &event) || event != SIGCHLD))) {
            kill(-child, SIGKILL);
            terminate(child);
            break;
        }
    }
    terminate(watcher);
    return !sigprocmask(SIG_SETMASK, &saved, NULL) && ok;
}

#ifndef SOPHIA_GREETD
static bool login_owner(const char *user, uid_t uid, gid_t gid, int key) {
    const struct pam_conv conv = {misc_conv, NULL};
    pam_handle_t *pam = NULL;
    bool credentials = false, session = false, ok = false;
    if (pam_start("login", user, &conv, &pam) != PAM_SUCCESS) return false;
    int status;
#define CHECK(call) do { status = (call); if (status != PAM_SUCCESS) goto cleanup; } while (0)
    CHECK(pam_set_item(pam, PAM_TTY, "tty8"));
    CHECK(pam_putenv(pam, "XDG_SESSION_TYPE=tty"));
    CHECK(pam_putenv(pam, "XDG_SESSION_CLASS=user"));
    CHECK(pam_authenticate(pam, PAM_DISALLOW_NULL_AUTHTOK));
    CHECK(pam_acct_mgmt(pam, 0));
    const void *name;
    CHECK(pam_get_item(pam, PAM_USER, &name));
    if (!name || strcmp(name, user) || !active()) goto cleanup;
    CHECK(pam_setcred(pam, PAM_ESTABLISH_CRED));
    credentials = true;
    CHECK(pam_open_session(pam, 0));
    session = true;
    const char *id = pam_getenv(pam, "XDG_SESSION_ID");
    CHECK(pam_get_item(pam, PAM_USER, &name));
    if (name && !strcmp(name, user) && id && same_login(uid, id)) {
#ifdef SOPHIA_REMOTE
        // Policy may have changed during PAM. Check before spending creation.
        struct stat carrier;
        if (!remote_enabled() || lstat("transport", &carrier) || !S_ISSOCK(carrier.st_mode) ||
            carrier.st_uid || (carrier.st_mode & 077) || !begin()) goto cleanup;
#endif
#ifdef SOPHIA_WINDOW_TRIAL
        if (!begin()) goto cleanup;
#endif
        ok = supervise(key, user, uid, gid);
    }
cleanup:
    if (session && pam_close_session(pam, 0) != PAM_SUCCESS) ok = false;
    if (credentials && pam_setcred(pam, PAM_DELETE_CRED) != PAM_SUCCESS) ok = false;
    return pam_end(pam, status) == PAM_SUCCESS && ok;
}
#endif

int main(int argc, char **argv) {
    struct termios tty;
    int display, mode;
    struct stat st;
    char user[128];
    if (getuid() || geteuid() || clearenv() || chdir(STATE) ||
        setrlimit(RLIMIT_CORE, &(struct rlimit){0, 0}) ||
        prctl(PR_SET_DUMPABLE, 0) || close_range(3, ~0U, 0)) return 1;
    umask(077);
#ifdef SOPHIA_REMOTE
    // The lock verifier may need the system PAM account helper.
    if (prctl(PR_GET_NO_NEW_PRIVS, 0, 0, 0, 0) != 0 || !remote_enabled()) return 1;
#endif
    for (int i = 0; i < 3; i++)
        if (fstat(i, &st) || !S_ISCHR(st.st_mode) || st.st_rdev != makedev(4, LOGIN_VT)) return 1;
#ifdef SOPHIA_WINDOW_TRIAL
    if (stat(".", &st) || st.st_uid || (st.st_mode & 077) ||
        lstat("started", &st) == 0 || errno != ENOENT ||
        lstat(MARKER, &st) == 0 || errno != ENOENT) return 1;
#endif
    FILE *file = fopen("account", "re");
    if (!file || fscanf(file, "%127s", user) != 1 || fclose(file)) return 1;
    struct passwd *pw = getpwnam(user);
    if (!pw || !pw->pw_uid || !pw->pw_gid) return 1;
    uid_t uid = pw->pw_uid;
    gid_t gid = pw->pw_gid;
#ifdef SOPHIA_GREETD
    // greetd owns PAM. Match its authenticated UID, the installation and login1.
    char expected[32];
    snprintf(expected, sizeof expected, "%u", uid);
    if (argc != 2 || strcmp(argv[1], expected)) return 1;
#ifdef SOPHIA_DESKTOP
    // Before login1, the guard and the supervisor. Their failure must not repeat.
    if (!begin()) return 1;
#endif
    if (!same_login(uid, NULL)) return 1;
    int key = open("/sys/class/input", O_PATH | O_DIRECTORY | O_CLOEXEC);
#else
    (void)argc;
    (void)argv;
    char *inherited = NULL;
    if (sd_pid_get_session(0, &inherited) != -ENODATA ||
        ioctl(0, VT_WAITACTIVE, LOGIN_VT)) return 1;
    int key = keyboard();
#endif
    if (key < 0 || !active() ||
        tcgetattr(0, &tty) || ioctl(0, KDGETMODE, &display) || display != KD_TEXT ||
        ioctl(0, KDGKBMODE, &mode) || tcflush(0, TCIFLUSH)) return 1;
#ifdef SOPHIA_GREETD
    bool ok = supervise(key, user, uid, gid);
#else
    fprintf(stderr, "%s on tty8 for %s\n", TRIAL_NAME, user);
    pam_misc_conv_die_time = time(NULL) + 90;
    bool ok = login_owner(user, uid, gid, key);
#endif
    close(key);
    if (ioctl(0, KDSETMODE, display)) ok = false;
    if (ioctl(0, KDSKBMODE, mode)) ok = false;
    if (tcsetattr(0, TCSAFLUSH, &tty)) ok = false;
#if defined(SOPHIA_DESKTOP) || defined(SOPHIA_REMOTE) || defined(SOPHIA_WINDOW_TRIAL)
    if (ok && !finish()) ok = false;
#endif
    fprintf(stderr, "Sophia trial %s.\n", ok ? "ended" : "stopped");
    return ok ? 0 : 1;
}
