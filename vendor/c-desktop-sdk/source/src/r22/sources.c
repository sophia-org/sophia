/* Draft shell revision 22: the inherited pixel sources. */
#define _POSIX_C_SOURCE 200809L
#include "sources.h"
#include "../sophia_shell_panel.h"
#include <limits.h>
#include <sys/stat.h>

int sf_r22_sources_parse(const char *s, int fds[SF_R22_SOURCES])
{
    int count = 0, i, fd[SF_R22_SOURCES];
    if (!s || !fds)
        return -1;
    do {
        if (count == SF_R22_SOURCES || *s < '1' || *s > '9')
            return -1;
        for (fd[count] = 0; *s >= '0' && *s <= '9'; s++) {
            if (fd[count] > (INT_MAX - (*s - '0')) / 10)
                return -1;
            fd[count] = fd[count] * 10 + (*s - '0');
        }
        for (i = 0; i < count; i++)
            if (fd[i] == fd[count])
                return -1;
        if (fd[count++] < 3)
            return -1;
    } while (*s == ',' && s++);
    if (*s)
        return -1;
    for (i = 0; i < count; i++)
        fds[i] = fd[i];
    return count;
}

int sf_r22_sources_map(const int *fds, int count, uint8_t *maps[SF_R22_SOURCES])
{
    struct stat st[SF_R22_SOURCES];
    void *map;
    int i, j;
    if (!fds || !maps || count < 1 || count > SF_R22_SOURCES)
        return -1;
    for (i = 0; i < SF_R22_SOURCES; i++)
        maps[i] = NULL;
    for (i = 0; i < count; i++) {
        if (fstat(fds[i], &st[i]))
            return -1;
        for (j = 0; j < i; j++)
            if (st[i].st_dev == st[j].st_dev && st[i].st_ino == st[j].st_ino)
                return -1;
    }
    for (i = 0; i < count; i++) {
        if (sophia_panel_source_map(fds[i], &map)) {
            sf_r22_sources_unmap(maps);
            return -1;
        }
        maps[i] = map;
    }
    return 0;
}

void sf_r22_sources_unmap(uint8_t *maps[SF_R22_SOURCES])
{
    int i;
    for (i = 0; maps && i < SF_R22_SOURCES; i++) {
        if (maps[i])
            (void)sophia_panel_source_unmap(maps[i]);
        maps[i] = NULL;
    }
}
