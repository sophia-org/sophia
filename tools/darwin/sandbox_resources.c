/* Linked with the portable launch-channel fixture. All files are guest fixtures. */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <unistd.h>

#define ROOT "/private/tmp/sophia-sandbox"

static int denied(const char *name, int flags) {
    int fd = open(name, flags);
    if (fd < 0 && (errno == EPERM || errno == EACCES)) return 1;
    if (fd >= 0) close(fd);
    fprintf(stderr, "expected denial for %s, flags %d\n", name, flags);
    return 0;
}

static int contents(const char *name, char expected) {
    int fd = open(name, O_RDONLY);
    char byte;
    if (fd < 0 || read(fd, &byte, 1) != 1 || close(fd) || byte != expected) {
        fprintf(stderr, "cannot read fixture %s\n", name);
        return 0;
    }
    return 1;
}

int check_wm_resources(void) {
    if (!contents(ROOT "/policy", 'p') || !denied(ROOT "/policy", O_WRONLY)
        || !denied(ROOT "/Policy", O_RDONLY)) return 1;
    if (!contents(ROOT "/red", 'r') || !contents(ROOT "/blue", 'b')
        || !denied(ROOT "/green", O_RDONLY)) return 1;
    if (!contents(ROOT "/state/red", 'x') || !contents(ROOT "/state/blue", 'y')
        || !denied(ROOT "/state/red", O_WRONLY) || !denied(ROOT "/state/blue", O_WRONLY))
        return 1;
    if (!denied(ROOT "/State/current", O_RDONLY)
        || !denied(ROOT "/State/current", O_WRONLY)) return 1;
    int fd = open(ROOT "/state/new", O_WRONLY | O_CREAT | O_EXCL, 0600);
    if (fd < 0 || write(fd, "p", 1) != 1 || close(fd)
        || rename(ROOT "/state/new", ROOT "/state/current")) {
        perror("replace checkpoint");
        return 1;
    }
    return !contents(ROOT "/state/current", 'p');
}
