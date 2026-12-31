/* Build with the same absolute LIBDIR as the ELF interpreter and runpath.
 * This checks a packaged launch, not the role protocol. */
#include <fcntl.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

static int descriptor(const char *key) {
    const char *s = getenv(key);
    if (!s) return -1;
    int fd = atoi(s);
    return fd >= 3 && fcntl(fd, F_GETFD) >= 0 ? fd : -2;
}

static int readable(const char *path) {
    int fd = open(path, O_RDONLY | O_CLOEXEC);
    if (fd < 0) return 0;
    close(fd);
    return 1;
}

int main(int argc, char **argv) {
    if (argc != 1 || getenv("LD_LIBRARY_PATH")) return 10;
    if (!readable(LIBDIR "/libc.so.6")) return 11;
    if (readable(LIBDIR "/unlisted") || readable("/etc/hidden")) return 12;
    int auth = descriptor("SOPHIA_LAUNCH_AUTH_FD");
    int role = descriptor("PROBE_ROLE_FD");
    const char *broker = getenv("SOPHIA_BROKER_9P_SOCKET");
    const char *output = getenv("SOPHIA_OUTPUT_9P_SOCKET");
    const char *lock = getenv("SOPHIA_LOCK_9P_SOCKET");
    if (!strcmp(argv[0], "/wm")) {
        return auth >= 3 && role >= 3 && role != auth &&
               !broker && !output && !lock ? 0 : 13;
    }
    if (role != -1 || !!broker + !!output + !!lock != 1) return 14;
    struct sockaddr_un address = { .sun_family = AF_UNIX };
    int type = SOCK_STREAM | SOCK_CLOEXEC;
    if (broker) {
        if (strcmp(argv[0], "/broker") || auth != -1 || strcmp(broker, "/broker.sock"))
            return 15;
        strcpy(address.sun_path, "/broker.sock");
        type |= SOCK_NONBLOCK;
    } else if (output) {
        if (strcmp(argv[0], "/output") || auth < 3 || strcmp(output, "/output.sock"))
            return 16;
        strcpy(address.sun_path, "/output.sock");
        type |= SOCK_NONBLOCK;
    } else {
        if (strcmp(argv[0], "/lock") || auth < 3 || strcmp(lock, "/endpoints/lock.sock"))
            return 17;
        strcpy(address.sun_path, "/endpoints/lock.sock");
    }
    int fd = socket(AF_UNIX, type, 0);
    if (fd < 0) return 18;
    if (connect(fd, (struct sockaddr *)&address, sizeof(address))) return 19;
    close(fd);
    return 0;
}
