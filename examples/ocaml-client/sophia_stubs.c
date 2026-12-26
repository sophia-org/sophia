/* What OCaml's Unix library lacks for a Sophia pixel ring (t426): a sealable
   memory file, and sending one descriptor with SCM_RIGHTS. */
#define _GNU_SOURCE
#include <fcntl.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <unistd.h>
#include <caml/mlvalues.h>
#include <caml/unixsupport.h>

/* A memfd of exactly `size` bytes that can no longer grow or shrink. */
value sophia_ring_fd(value size)
{
    int fd = memfd_create("sophia-ring", MFD_CLOEXEC | MFD_ALLOW_SEALING);
    if (fd < 0 || ftruncate(fd, Long_val(size)) < 0 ||
        fcntl(fd, F_ADD_SEALS, F_SEAL_GROW | F_SEAL_SHRINK) < 0)
        caml_uerror("sophia_ring_fd", Nothing);
    return Val_int(fd);
}

/* One packet carrying exactly one descriptor. */
value sophia_send_fd(value sock, value packet, value fd)
{
    char control[CMSG_SPACE(sizeof(int))];
    struct iovec iov = { Bytes_val(packet), caml_string_length(packet) };
    struct msghdr msg = { 0 };
    struct cmsghdr *c;
    int sent = Int_val(fd);

    memset(control, 0, sizeof control);
    msg.msg_iov = &iov;
    msg.msg_iovlen = 1;
    msg.msg_control = control;
    msg.msg_controllen = sizeof control;
    c = CMSG_FIRSTHDR(&msg);
    c->cmsg_level = SOL_SOCKET;
    c->cmsg_type = SCM_RIGHTS;
    c->cmsg_len = CMSG_LEN(sizeof(int));
    memcpy(CMSG_DATA(c), &sent, sizeof(int));
    if (sendmsg(Int_val(sock), &msg, MSG_NOSIGNAL) != (ssize_t)iov.iov_len)
        caml_uerror("sophia_send_fd", Nothing);
    return Val_unit;
}
