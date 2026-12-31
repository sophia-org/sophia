/* The launcher's exclusive source and the same-Session check. */
#define _GNU_SOURCE
#include "../sophia_shell_panel.h"

#if defined(__linux__) && defined(__x86_64__)
#include <sys/socket.h>
/* The kernel decides. Older libc headers must not turn this into a refusal. */
#ifndef SO_PEERPIDFD
#define SO_PEERPIDFD 77
#endif
#include <linux/magic.h>
#ifndef PID_FS_MAGIC
#define PID_FS_MAGIC 0x50494446
#endif
#include "../st1/source.h"

int sophia_panel_source_map(int fd, void **source)
{
    uint8_t *p = source ? pull_map(fd, SOPHIA_PANEL_BYTES) : MAP_FAILED;
    if (p == MAP_FAILED)
        return -1;
    if (madvise(p, SOPHIA_PANEL_BYTES, MADV_DONTFORK)) {
        munmap(p, SOPHIA_PANEL_BYTES);
        return -1;
    }
    *source = p;
    return 0;
}

int sophia_panel_source_unmap(void *source)
{
    return source && !munmap(source, SOPHIA_PANEL_BYTES) ? 0 : -1;
}

int sophia_session_pins_open(struct sophia_session_pins *pins, int role, int relay)
{
    return pins && pull_pins(role, relay, pins->fd) ? 0 : -1;
}

void sophia_session_pins_close(struct sophia_session_pins *pins)
{
    int i;
    for (i = 0; pins && i < 2; ++i) {
        if (pins->fd[i] >= 0)
            close(pins->fd[i]);
        pins->fd[i] = -1;
    }
}
#else
int sophia_panel_source_map(int fd, void **source)
{
    (void)fd;
    (void)source;
    return -1;
}

int sophia_panel_source_unmap(void *source)
{
    (void)source;
    return -1;
}

int sophia_session_pins_open(struct sophia_session_pins *pins, int role, int relay)
{
    (void)role;
    (void)relay;
    if (pins)
        pins->fd[0] = pins->fd[1] = -1;
    return -1;
}

void sophia_session_pins_close(struct sophia_session_pins *pins)
{
    (void)pins;
}
#endif
