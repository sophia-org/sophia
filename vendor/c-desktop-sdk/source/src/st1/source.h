/* Linux source and peer checks shared by the private producers and the installed
 * panel helpers. The launcher supplies the source and owns its budget.
 * File properties establish suitability, never the identity of the launcher. */
#include <fcntl.h>
#include <limits.h>
#include <linux/magic.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/vfs.h>

static inline uint8_t *pull_map(int fd, size_t bytes)
{
    const int seals = F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_SEAL;
    struct stat st;
    struct statfs fs;
    int flags = fcntl(fd, F_GETFL);
    if (fd < 3 || flags < 0 || (flags & O_ACCMODE) != O_RDWR ||
        fcntl(fd, F_GET_SEALS) != seals || fstat(fd, &st) ||
        !S_ISREG(st.st_mode) || st.st_size != (off_t)bytes || st.st_nlink ||
        fstatfs(fd, &fs) || fs.f_type != TMPFS_MAGIC)
        return MAP_FAILED;
    return mmap(NULL, bytes, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
}

#include <poll.h>
#include <sys/socket.h>
#include <unistd.h>

static inline int pull_relay(const char *s, int source)
{
    int fd = 0;
    if (!s || *s < '1' || *s > '9')
        return -1;
    for (; *s; ++s) {
        if (*s < '0' || *s > '9' || fd > (INT_MAX - (*s - '0')) / 10)
            return -1;
        fd = fd * 10 + (*s - '0');
    }
    return fd >= 3 && fd != source && fcntl(fd, F_GETFD) >= 0 ? fd : -1;
}

#ifdef SO_PEERPIDFD
static inline int pull_identity(const struct ucred who[2], const struct pollfd pins[2])
{
    if (who[0].uid != geteuid() || who[0].pid < 0 || who[0].pid != who[1].pid ||
        who[0].uid != who[1].uid || who[0].gid != who[1].gid)
        return 0;
    if (who[0].pid)
        return 1;
    /* Hidden PIDs require pidfs. Anonymous pidfds can share an inode. */
#ifdef PID_FS_MAGIC
    struct stat st[2];
    struct statfs fs;
    int i;
    for (i = 0; i < 2; ++i)
        if (fstatfs(pins[i].fd, &fs) || fs.f_type != PID_FS_MAGIC ||
            fstat(pins[i].fd, &st[i]))
            return 0;
    return st[0].st_dev == st[1].st_dev && st[0].st_ino == st[1].st_ino;
#else
    (void)pins;
    return 0;
#endif
}
#endif

/* Borrow both channels. Does not send on either channel. On success the caller
 * owns both pins; otherwise both are -1. */
static inline int pull_pins(int role, int relay, int out[2])
{
#ifdef SO_PEERPIDFD
    int fd[] = {role, relay}, i, type, ok = 0;
    struct ucred who[2];
    struct pollfd pins[] = {{-1, POLLIN, 0}, {-1, POLLIN, 0},
                            {role, POLLRDHUP, 0}, {relay, POLLRDHUP, 0}};
    struct sockaddr_storage addr;
    socklen_t n;
    out[0] = out[1] = -1;
    if (role < 3 || relay < 3 || role == relay)
        return 0;
    for (i = 0; i < 2; ++i) {
        n = sizeof addr;
        if (getpeername(fd[i], (struct sockaddr *)&addr, &n) || addr.ss_family != AF_UNIX)
            goto done;
        n = sizeof type;
        if (getsockopt(fd[i], SOL_SOCKET, SO_TYPE, &type, &n) ||
            n != sizeof type || type != SOCK_STREAM)
            goto done;
        n = sizeof who[i];
        if (getsockopt(fd[i], SOL_SOCKET, SO_PEERCRED, &who[i], &n) || n != sizeof who[i])
            goto done;
        n = sizeof(int);
        if (getsockopt(fd[i], SOL_SOCKET, SO_PEERPIDFD, &pins[i].fd, &n) ||
            n != sizeof(int) || pins[i].fd < 0)
            goto done;
    }
    ok = pull_identity(who, pins) && poll(pins, 4, 0) == 0;
done:
    for (i = 0; i < 2; ++i)
        if (ok)
            out[i] = pins[i].fd;
        else if (pins[i].fd >= 0)
            close(pins[i].fd);
    return ok;
#else
    (void)role;
    (void)relay;
    out[0] = out[1] = -1;
    return 0;
#endif
}

static inline int pull_session(int role, int relay)
{
    int pins[2], ok = pull_pins(role, relay, pins);
    if (ok) {
        close(pins[0]);
        close(pins[1]);
    }
    return ok;
}
