/* SOPHIA_PIXEL_SOURCE_FDS at draft shell revision 22. Mapping needs Linux. */
#define _GNU_SOURCE
#include "../r22/sources.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>
#ifdef __linux__
#include <fcntl.h>
#include <sys/mman.h>
#include <unistd.h>

static int source(off_t bytes, int seals)
{
    const int fd = memfd_create("r22-source", MFD_ALLOW_SEALING | MFD_CLOEXEC);
    assert(fd >= 0 && !ftruncate(fd, bytes) && !fcntl(fd, F_ADD_SEALS, seals));
    return fd;
}
static void map(void)
{
    const int seals = F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_SEAL;
    int fd[3] = {source(4194304, seals), source(4194304, seals), source(4194304, seals)}, bad[3], i;
    uint8_t *maps[3], seen = 0;
    assert(!sf_r22_sources_map(fd, 2, maps) && maps[0] && maps[1] && !maps[2]);
    maps[1][7] = 42;
    assert(pread(fd[1], &seen, 1, 7) == 1 && seen == 42);
    assert(pread(fd[0], &seen, 1, 7) == 1 && !seen);
    sf_r22_sources_unmap(maps);
    assert(!maps[0] && !maps[1]);
    bad[0] = dup(fd[0]);               /* the same file under another number */
    bad[1] = source(4194304 - 4096, seals);
    bad[2] = source(4194304, F_SEAL_GROW | F_SEAL_SHRINK);
    for (i = 0; i < 3; i++) {
        const int list[3] = {fd[0], fd[1], bad[i]};
        assert(sf_r22_sources_map(list, 3, maps) == -1 && !maps[0] && !maps[1] && !maps[2]);
    }
    for (i = 0; i < 3; i++) {
        close(fd[i]);
        close(bad[i]);
    }
}
#else
static void map(void)
{
    const int fd[2] = {3, 4};
    uint8_t *maps[3];
    assert(sf_r22_sources_map(fd, 2, maps) == -1 && !maps[0]);
}
#endif

int main(void)
{
    static const struct { const char *list; int count, fd[3]; } good[] = {
        {"3", 1, {3}}, {"7,5", 2, {7, 5}}, {"10,11,2147483647", 3, {10, 11, 2147483647}}};
    static const char *const bad[] = {
        "", ",", "3,", ",3", "3,,4", "3,4,5,6", "3,3", "3,4,3", "2", "0", "3,1", "03", "3,04", "+3",
        "-3", " 3", "3 ", "3, 4", "3;4", "3\n", "0x3", "2147483648", "4294967300", "a"};
    int fd[3], before[3];
    size_t i;
    for (i = 0; i < sizeof good / sizeof *good; i++) {
        assert(sf_r22_sources_parse(good[i].list, fd) == good[i].count);
        assert(!memcmp(fd, good[i].fd, (size_t)good[i].count * sizeof *fd));
    }
    memcpy(before, fd, sizeof fd);
    for (i = 0; i < sizeof bad / sizeof *bad; i++)
        assert(sf_r22_sources_parse(bad[i], fd) == -1 && !memcmp(before, fd, sizeof fd));
    assert(sf_r22_sources_parse(NULL, fd) == -1);
    assert(sf_r22_sources_map(fd, 0, NULL) == -1);
    map();
#ifdef __linux__
    puts("revision 22 pixel sources: list and mapping passed");
#else
    puts("revision 22 pixel sources: list passed, mapping not run (needs Linux)");
#endif
    return 0;
}
