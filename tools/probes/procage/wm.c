/* Fixture files and sockets only. No role is served here. */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

static int denied(int result) {
    return result == -1 && (errno == EACCES || errno == EPERM);
}

static int contact(int fd, const char *path) {
    struct sockaddr_un address = { .sun_family = AF_UNIX };
    if (!path || strlen(path) >= sizeof(address.sun_path)) {
        errno = EINVAL;
        return -1;
    }
    strcpy(address.sun_path, path);
    return connect(fd, (struct sockaddr *)&address, sizeof(address));
}

int check_wm_resources(void) {
    const char *socket_path = getenv("SOPHIA_WM_9P_SOCKET");
    const char *policy = getenv("SOPHIA_WM_POLICY_CANDIDATE");
    const char *checkpoint = getenv("SOPHIA_WM_POLICY_CHECKPOINT");
    const char *other = getenv("PROBE_UNRELATED_FILE");
    if (!policy && !checkpoint && !other && !socket_path) return 0;
    if (!policy || !checkpoint || !other || (!socket_path && !getenv("PROBE_ROLE_FD"))) return 1;
    if (!denied(open(policy, O_WRONLY)) || !denied(open(other, O_RDONLY))) {
        fprintf(stderr, "expected refusal of candidate write and unrelated file read\n");
        return 1;
    }
    int unrelated = socket(AF_UNIX, SOCK_STREAM, 0);
    if (unrelated < 0 || !denied(contact(unrelated, getenv("PROBE_UNRELATED_SOCKET")))) {
        fprintf(stderr, "expected refusal of unrelated socket\n");
        return 1;
    }
    close(unrelated);

    char record[9];
    FILE *input = fopen(policy, "rb");
    if (!input || fread(record, sizeof(record), 1, input) != 1 || fclose(input)) {
        perror("read candidate");
        return 1;
    }
    char temporary[4096];
    int length = snprintf(temporary, sizeof(temporary), "%s.tmp", checkpoint);
    if (length < 0 || (size_t)length >= sizeof(temporary)) return 1;
    FILE *out = fopen(temporary, "wbx");
    if (!out || fwrite(record, sizeof(record), 1, out) != 1 || fclose(out)
        || rename(temporary, checkpoint)) {
        perror("replace checkpoint");
        return 1;
    }
    if (!socket_path) return 0; /* The launch fixture checked the private stream. */
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0 || contact(fd, socket_path)
        || write(fd, record, sizeof(record)) != sizeof(record)) {
        perror("WM endpoint");
        return 1;
    }
    return close(fd);
}
