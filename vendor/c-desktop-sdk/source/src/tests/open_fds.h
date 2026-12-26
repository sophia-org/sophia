#ifndef SOPHIA_TEST_OPEN_FDS_H
#define SOPHIA_TEST_OPEN_FDS_H

#include <assert.h>
#include <unistd.h>
#if defined(__FreeBSD__)
#include <sys/types.h>
#include <sys/sysctl.h>
#elif defined(__NetBSD__)
#include <errno.h>
#include <fcntl.h>
#elif defined(__linux__) || defined(__APPLE__)
#include <dirent.h>
#endif

/* Compare descriptor counts before and after each single-threaded fixture.
 * The BSD tests must run without procfs or fdescfs mounted. */
static int open_fds(void)
{
#if defined(__FreeBSD__)
    int mib[] = {CTL_KERN, KERN_PROC, KERN_PROC_NFDS, 0};
    int count;
    size_t len = sizeof(count);
    assert(!sysctl(mib, 4, &count, &len, NULL, 0) && len == sizeof(count));
    return count;
#elif defined(__OpenBSD__)
    int count = getdtablecount();
    assert(count >= 0);
    return count;
#elif defined(__NetBSD__)
    int fd, highest = fcntl(0, F_MAXFD), count = 0;
    assert(highest >= 0);
    for (fd = 0; fd <= highest; ++fd) {
        if (fcntl(fd, F_GETFD) >= 0)
            ++count;
        else
            assert(errno == EBADF);
    }
    return count;
#else
#ifdef __APPLE__
    DIR *d = opendir("/dev/fd");
#else
    DIR *d = opendir("/proc/self/fd");
#endif
    struct dirent *e;
    int count = 0;
    assert(d);
    while ((e = readdir(d)))
        count += e->d_name[0] != '.';
    assert(!closedir(d));
    return count;
#endif
}

#endif
