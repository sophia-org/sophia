// The real login manager with only the VT, login1 and the account switch supplied.
#define _GNU_SOURCE
#include <elogind/sd-login.h>
#include <fcntl.h>
#include <grp.h>
#include <linux/kd.h>
#include <linux/vt.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/stat.h>
#include <sys/sysmacros.h>
#include <termios.h>
#include <unistd.h>

static bool fault(const char *name) {
    char path[64];
    snprintf(path, sizeof path, "/control/%s", name);
    return !access(path, F_OK);
}
static int test_ioctl(int fd, unsigned long request, ...) {
    (void)fd;
    va_list args;
    va_start(args, request);
    if (request == VT_GETSTATE) va_arg(args, struct vt_stat *)->v_active = 7;
    if (request == KDGETMODE) *va_arg(args, int *) = KD_TEXT;
    if (request == KDGKBMODE) *va_arg(args, int *) = K_UNICODE;
    va_end(args);
    return request == KDSETMODE && fault("restore") ? -1 : 0;
}
static int test_fstat(int fd, struct stat *st) {
    int result = fstat(fd, st);
    st->st_mode = S_IFCHR;
    st->st_rdev = makedev(4, 7);
    return result;
}
int sd_pid_get_session(pid_t pid, char **id) { (void)pid; return fault("login1") ? -1 : (*id = strdup("test")) ? 0 : -1; }
int sd_session_get_uid(const char *id, uid_t *uid) { (void)id; *uid = 1000; return 0; }
int sd_session_get_vt(const char *id, unsigned *vt) { (void)id; *vt = 7; return 0; }
int sd_session_is_active(const char *id) { (void)id; return 1; }
int sd_session_is_remote(const char *id) { (void)id; return 0; }

#define ioctl test_ioctl
#define fstat(fd, st) test_fstat(fd, st)
#define tcgetpgrp(fd) getpgrp()
#define tcgetattr(fd, tty) ((void)(tty), 0)
#define tcsetattr(fd, how, tty) 0
#define tcflush(fd, queue) 0
#define setgroups(count, groups) 0
#define setgid(gid) ((void)(gid), 0)
#define setuid(uid) ((void)(uid), 0)
#include "../assistant_login/login.c"
