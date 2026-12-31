#define _GNU_SOURCE
#include "restrict.h"
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <sched.h>
#include <stdio.h>
#include <string.h>
#include <sys/mount.h>
#include <linux/mount.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <unistd.h>

/* Called only by the guard's process 1. All destinations are relative to
 * a fresh tmpfs. Never create a child below an imported directory. */
static int parents(const char *name)
{
    char path[PATH_MAX];
    if (strlen(name) >= sizeof(path)) return -1;
    strcpy(path, name);
    for (char *p = path; *p; ++p) {
        if (*p != '/') continue;
        *p = 0;
        if (mkdir(path, 0755) && errno != EEXIST) return -1;
        struct stat st;
        if (lstat(path, &st) || !S_ISDIR(st.st_mode)) return -1;
        *p = '/';
    }
    return 0;
}

enum access_mode { READ_ONLY, PRIVATE_WRITES, DEVICE };

static int attach(const char *source, const char *name, enum access_mode mode)
{
    struct stat st;
    if (lstat(source, &st) || parents(name)) return -1;
    int dir = S_ISDIR(st.st_mode);
    if (mode == DEVICE ? !S_ISCHR(st.st_mode)
                       : !(dir || S_ISREG(st.st_mode) || S_ISSOCK(st.st_mode))) return -1;
    if (dir) {
        if (mkdir(name, 0755)) return -1;
    } else {
        int fd = open(name, O_CREAT | O_EXCL | O_CLOEXEC | O_WRONLY, 0600);
        if (fd < 0 || close(fd)) return -1;
    }

    /* Apply restrictions to the whole detached tree before publishing it.
     * The auditor checks the two device identities again after the drop. */
    unsigned recursive = dir ? AT_RECURSIVE : 0;
    int tree = syscall(SYS_open_tree, AT_FDCWD, source,
                       OPEN_TREE_CLONE | O_CLOEXEC | AT_SYMLINK_NOFOLLOW | recursive);
    if (tree < 0) return -1;
    struct stat pinned;
    struct mount_attr attr = {.attr_set = MOUNT_ATTR_NOSUID |
        (mode == DEVICE ? MOUNT_ATTR_NOEXEC : MOUNT_ATTR_NODEV) |
        (mode == READ_ONLY ? MOUNT_ATTR_RDONLY : 0)};
    if (fstat(tree, &pinned) || st.st_dev != pinned.st_dev || st.st_ino != pinned.st_ino ||
        syscall(SYS_mount_setattr, tree, "", AT_EMPTY_PATH | recursive, &attr, sizeof(attr)) ||
        syscall(SYS_move_mount, tree, "", AT_FDCWD, name, MOVE_MOUNT_F_EMPTY_PATH)) return -1;
    return close(tree);
}

static int devices(const char *card, const char *render)
{
    const char *const basic[] = {
        "/dev/null", "/dev/full", "/dev/zero", "/dev/tty", "/dev/random", "/dev/urandom", NULL
    };
    for (int i = 0; basic[i]; ++i)
        if (attach(basic[i], basic[i] + 1, DEVICE)) return -1;
    return attach(card, card + 1, DEVICE) || attach(render, render + 1, DEVICE) ||
           mkdir("dev/pts", 0755) ||
           mount("devpts", "dev/pts", "devpts", MS_NOSUID | MS_NOEXEC,
                 "newinstance,ptmxmode=0666,mode=620") ||
           symlink("pts/ptmx", "dev/ptmx") || symlink("/proc/self/fd", "dev/fd") ||
           symlink("/proc/self/fd/0", "dev/stdin") || symlink("/proc/self/fd/1", "dev/stdout") ||
           symlink("/proc/self/fd/2", "dev/stderr") || mkdir("dev/shm", 0700) ||
           chmod("dev/shm", 01777);
}

static int under_run(const char *run, const char *file, const char *name, enum access_mode mode)
{
    char source[PATH_MAX];
    int len = snprintf(source, sizeof(source), "%s/%s", run, file);
    if (len < 0 || (size_t)len >= sizeof(source)) return -1;
    return attach(source, name, mode);
}

static int below(const char *path, const char *prefix, int nested)
{
    size_t len = strlen(prefix);
    if (strncmp(path, prefix, len)) return 0;
    const char *part = path + len;
    for (;;) {
        size_t n = strcspn(part, "/");
        if (!n || (n == 1 && *part == '.') || (n == 2 && !strncmp(part, "..", 2))) return 0;
        if (!part[n]) return 1;
        if (!nested) return 0;
        part += n + 1;
    }
}

static int node(const char *path, const char *prefix)
{
    size_t len = strlen(prefix);
    return !strncmp(path, prefix, len) && path[len] &&
           path[len + strspn(path + len, "0123456789")] == 0;
}

int development_root(const char *run, const char *bundle, const char *card,
                     const char *render, const char *store, uid_t uid)
{
    if (getpid() != 1 || getuid() || geteuid() ||
        !below(run, "/var/lib/sophia-development/runs/", 0) ||
        !below(bundle, "/opt/sophia-development/", 1) ||
        !node(card, "/dev/dri/card") || !node(render, "/dev/dri/renderD") ||
        (strcmp(store, "store") && strcmp(store, "no-store"))) {
        errno = EINVAL;
        return -1;
    }
    /* Retain the host user and net namespaces for authenticated udev.
     * The guard created the PID namespace before starting this helper. */
    mode_t saved = umask(022);
    if (unshare(CLONE_NEWNS | CLONE_NEWIPC | CLONE_NEWUTS) ||
        mount(NULL, "/", NULL, MS_REC | MS_PRIVATE, NULL) ||
        mount("tmpfs", "/tmp", "tmpfs", MS_NOSUID | MS_NODEV, "mode=0755") ||
        chdir("/tmp")) return -1;

    const char *const fixed[] = {
        "/usr", "/etc/ld.so.cache", "/sys", "/run/dbus/system_bus_socket",
        "/run/udev", "/run/systemd", bundle, NULL
    };
    for (int i = 0; fixed[i]; ++i)
        if (attach(fixed[i], fixed[i] + 1, READ_ONLY)) return -1;
    if (!strcmp(store, "store") && attach("/nix/store", "nix/store", READ_ONLY)) return -1;

    char runtime[64];
    snprintf(runtime, sizeof(runtime), "run/user/%u", uid);
    if (under_run(run, "passwd", "etc/passwd", READ_ONLY) ||
        under_run(run, "group", "etc/group", READ_ONLY) ||
        under_run(run, "inside.json", "run/inside.json", READ_ONLY) ||
        under_run(run, "runtime", runtime, PRIVATE_WRITES) ||
        under_run(run, "home", "home/development", PRIVATE_WRITES) ||
        under_run(run, "artifacts", "results", PRIVATE_WRITES) ||
        symlink("usr/bin", "bin") || symlink("usr/lib", "lib") || symlink("usr/lib", "lib64") ||
        mkdir("proc", 0755) ||
        mount("proc", "proc", "proc", MS_NOSUID | MS_NODEV | MS_NOEXEC, NULL) ||
        devices(card, render) || mkdir("tmp", 0700) || chmod("tmp", 01777) ||
        syscall(SYS_pivot_root, ".", ".") || umount2(".", MNT_DETACH) ||
        chdir("/home/development")) return -1;
    umask(saved);
    return 0;
}
