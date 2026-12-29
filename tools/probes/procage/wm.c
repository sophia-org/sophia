/* Exercise the WM's resource paths without speaking for a role or receiving a grant. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

int check_wm_resources(void) {
    const char *socket_path = getenv("SOPHIA_WM_9P_SOCKET");
    if (!socket_path) return 0;
    const char *policy = getenv("SOPHIA_WM_POLICY_CANDIDATE");
    const char *checkpoint = getenv("SOPHIA_WM_POLICY_CHECKPOINT");
    struct sockaddr_un address = { .sun_family = AF_UNIX };
    if (!policy || !checkpoint || strlen(socket_path) >= sizeof(address.sun_path)) return 1;
    strcpy(address.sun_path, socket_path);

    char record[9];
    FILE *input = fopen(policy, "rb");
    if (!input || fread(record, sizeof(record), 1, input) != 1 || fclose(input)) {
        perror("read candidate");
        return 1;
    }
    FILE *out = fopen(checkpoint, "wb");
    if (!out || fwrite(record, sizeof(record), 1, out) != 1 || fclose(out)) {
        perror("write checkpoint");
        return 1;
    }
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0 || connect(fd, (struct sockaddr *)&address, sizeof(address))
        || write(fd, record, sizeof(record)) != sizeof(record)) {
        perror("WM endpoint");
        return 1;
    }
    return close(fd);
}
