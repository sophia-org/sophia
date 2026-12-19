#define _GNU_SOURCE
#include "handoff_internal.h"
#include "../sophia_namespace.h"
#include <errno.h>
#include <string.h>
#include <unistd.h>
#ifdef __linux__
#include <fcntl.h>
#include <poll.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/stat.h>
#endif
#if defined(__linux__) && defined(SO_PEERPIDFD) && defined(F_SEAL_WRITE) && defined(MFD_ALLOW_SEALING)
#define HANDOFF_FILES 1
#include <linux/magic.h>
#include <sys/vfs.h>
#else
#define HANDOFF_FILES 0
#endif

int sophia_handoff_channel(int directory_fd, struct sophia_9p_client *w, int *side)
{
    int fd;
    if (!w || !side || directory_fd < 0 || w->fd < 0)
        return SOPHIA_9P_ARGUMENT;
    *side = -1;
    if (!HANDOFF_FILES)
        return SOPHIA_HANDOFF_UNAVAILABLE;
    fd = sophia_ns_inspection_channel(directory_fd, w->fd);
    if (fd < 0)
        return errno == ENOENT || errno == ENOTSUP ? SOPHIA_HANDOFF_UNAVAILABLE : SOPHIA_9P_IO;
    *side = fd;
    return 0;
}

int p9_handoff_files_supported(void)
{
    return HANDOFF_FILES;
}

#if HANDOFF_FILES
#define SEALS (F_SEAL_WRITE | F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_SEAL)
/* The kernel's SCM_PIDFD, which installs a descriptor like SCM_RIGHTS. */
#define CMSG_PIDFD 4

int p9_handoff_same_peer(int stream, int side)
{
    int type, ok = 0, i, fd[2];
    struct ucred who[2];
    struct pollfd pins[2] = {{-1, POLLIN, 0}, {-1, POLLIN, 0}};
    socklen_t size;
    fd[0] = stream;
    fd[1] = side;
    for (i = 0; i < 2; i++) {
        size = sizeof type;
        if (getsockopt(fd[i], SOL_SOCKET, SO_TYPE, &type, &size) ||
            type != (i ? SOCK_SEQPACKET : SOCK_STREAM))
            goto done;
        size = sizeof who[i];
        if (getsockopt(fd[i], SOL_SOCKET, SO_PEERCRED, &who[i], &size) ||
            size != sizeof who[i] || who[i].pid < 0)
            goto done;
        size = sizeof(int);
        if (getsockopt(fd[i], SOL_SOCKET, SO_PEERPIDFD, &pins[i].fd, &size) ||
            size != sizeof(int) || pins[i].fd < 0)
            goto done;
    }
    /* Outside the peer's PID namespace zero is no identity, so compare the
     * pidfs inodes. Anonymous pidfds share one inode and prove nothing. */
    if (!who[0].pid) {
#ifdef PID_FS_MAGIC
        struct stat st[2];
        struct statfs fs;
        for (i = 0; i < 2; i++)
            if (fstatfs(pins[i].fd, &fs) || fs.f_type != PID_FS_MAGIC ||
                fstat(pins[i].fd, &st[i]))
                goto done;
        if (st[0].st_dev != st[1].st_dev || st[0].st_ino != st[1].st_ino)
            goto done;
#else
        goto done;
#endif
    }
    /* A readable pidfd means the peer has exited. */
    ok = who[0].pid == who[1].pid && who[0].uid == who[1].uid && who[0].gid == who[1].gid &&
         poll(pins, 2, 0) == 0;
done:
    for (i = 0; i < 2; i++)
        if (pins[i].fd >= 0)
            close(pins[i].fd);
    return ok;
}

int p9_handoff_sealed(int fd, uint64_t *bytes)
{
    struct stat st;
    int seals = fcntl(fd, F_GET_SEALS);
    /* Seals before size, so the length cannot change after it is read. */
    if (seals < 0 || (seals & SEALS) != SEALS || fstat(fd, &st) || !S_ISREG(st.st_mode) ||
        st.st_size < 0 || (uint64_t)st.st_size > SOPHIA_HANDOFF_MAX_FILE)
        return 0;
    *bytes = (uint64_t)st.st_size;
    return 1;
}

int p9_handoff_send(int side, const uint8_t packet[40], int fd)
{
    union {
        struct cmsghdr align;
        char bytes[CMSG_SPACE(sizeof(int))];
    } control;
    struct iovec io = {(void *)packet, 40};
    struct msghdr m;
    struct cmsghdr *h;
    ssize_t n;
    memset(&m, 0, sizeof m);
    memset(&control, 0, sizeof control);
    m.msg_iov = &io;
    m.msg_iovlen = 1;
    m.msg_control = control.bytes;
    m.msg_controllen = sizeof control.bytes;
    h = CMSG_FIRSTHDR(&m);
    h->cmsg_level = SOL_SOCKET;
    h->cmsg_type = SCM_RIGHTS;
    h->cmsg_len = CMSG_LEN(sizeof(int));
    memcpy(CMSG_DATA(h), &fd, sizeof fd);
    do
        n = sendmsg(side, &m, MSG_DONTWAIT | MSG_NOSIGNAL);
    while (n < 0 && errno == EINTR);
    if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK))
        return 0;
    return n == 40 ? 1 : SOPHIA_9P_IO;
}

int p9_handoff_receive(int side, uint8_t packet[40], int *out)
{
    uint8_t bytes[41];
    union {
        struct cmsghdr align;
        char bytes[256];
    } control;
    struct iovec io = {bytes, sizeof bytes};
    struct msghdr m;
    struct cmsghdr *h;
    ssize_t n;
    int fd = -1, valid;
    memset(&m, 0, sizeof m);
    m.msg_iov = &io;
    m.msg_iovlen = 1;
    m.msg_control = control.bytes;
    m.msg_controllen = sizeof control.bytes;
    do
        n = recvmsg(side, &m, MSG_DONTWAIT | MSG_CMSG_CLOEXEC);
    while (n < 0 && errno == EINTR);
    if (n < 0)
        return errno == EAGAIN || errno == EWOULDBLOCK ? 0 : SOPHIA_9P_IO;
    valid = n == 40 && !(m.msg_flags & (MSG_TRUNC | MSG_CTRUNC));
    /* The kernel installs each descriptor before the packet can be judged:
     * keep exactly one SCM_RIGHTS descriptor and close everything else. */
    for (h = CMSG_FIRSTHDR(&m); h; h = CMSG_NXTHDR(&m, h)) {
        size_t length = h->cmsg_len - CMSG_LEN(0), at;
        int rights = h->cmsg_level == SOL_SOCKET && h->cmsg_type == SCM_RIGHTS;
        if (!rights || length != sizeof(int))
            valid = 0;
        if (rights || (h->cmsg_level == SOL_SOCKET && h->cmsg_type == CMSG_PIDFD)) {
            for (at = 0; at + sizeof(int) <= length; at += sizeof(int)) {
                int next;
                memcpy(&next, CMSG_DATA(h) + at, sizeof next);
                if (fd < 0 && rights) {
                    fd = next;
                } else {
                    valid = 0;
                    close(next);
                }
            }
        }
    }
    if (!n && fd < 0)
        return SOPHIA_9P_CLOSED;
    if (!valid || fd < 0) {
        if (fd >= 0)
            close(fd);
        memset(bytes, 0, sizeof bytes);
        return SOPHIA_9P_INVALID;
    }
    memcpy(packet, bytes, 40);
    memset(bytes, 0, sizeof bytes);
    *out = fd;
    return 1;
}

int sophia_handoff_seal(const void *bytes, size_t n, int *out)
{
    const uint8_t *p = bytes;
    size_t used = 0;
    int fd;
    if (!out || n > SOPHIA_HANDOFF_MAX_FILE || (n && !p))
        return SOPHIA_9P_ARGUMENT;
    *out = -1;
    fd = memfd_create("sophia-handoff", MFD_CLOEXEC | MFD_ALLOW_SEALING);
    if (fd < 0)
        return SOPHIA_9P_IO;
    while (used < n) {
        ssize_t w = write(fd, p + used, n - used);
        if (w < 0 && errno == EINTR)
            continue;
        if (w <= 0) {
            close(fd);
            return SOPHIA_9P_IO;
        }
        used += (size_t)w;
    }
    if (fcntl(fd, F_ADD_SEALS, SEALS)) {
        close(fd);
        return SOPHIA_9P_IO;
    }
    *out = fd;
    return 0;
}
#else
int p9_handoff_same_peer(int stream, int side)
{
    (void)stream;
    (void)side;
    return 0;
}
int p9_handoff_sealed(int fd, uint64_t *bytes)
{
    (void)fd;
    (void)bytes;
    return 0;
}
int p9_handoff_send(int side, const uint8_t packet[40], int fd)
{
    (void)side;
    (void)packet;
    (void)fd;
    return SOPHIA_9P_IO;
}
int p9_handoff_receive(int side, uint8_t packet[40], int *fd)
{
    (void)side;
    (void)packet;
    (void)fd;
    return SOPHIA_9P_IO;
}
int sophia_handoff_seal(const void *bytes, size_t n, int *out)
{
    (void)bytes;
    (void)n;
    if (out)
        *out = -1;
    return SOPHIA_HANDOFF_UNAVAILABLE;
}
#endif
