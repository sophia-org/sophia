// Private, disposable local sockets. A numeric PID alone cannot bind a grant.
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

int main(void) {
    int pair[2];
    int seq_error = 0;
    if (socketpair(AF_UNIX, SOCK_SEQPACKET, 0, pair) == 0) {
        close(pair[0]);
        close(pair[1]);
    } else {
        seq_error = errno;
    }
    char directory[] = "/tmp/sophia-peer.XXXXXX";
    if (!mkdtemp(directory))
        return 1;
    struct sockaddr_un address = {.sun_len = sizeof(address), .sun_family = AF_UNIX};
    snprintf(address.sun_path, sizeof(address.sun_path), "%s/listener", directory);
    int listener = socket(AF_UNIX, SOCK_STREAM, 0);
    int result = 2;
    if (listener < 0 || bind(listener, (struct sockaddr *)&address, sizeof(address)) ||
        listen(listener, 1))
        goto done;
    // Compare only the current process on a private path.
    int client = socket(AF_UNIX, SOCK_STREAM, 0);
    if (client < 0 || connect(client, (struct sockaddr *)&address, sizeof(address)))
        goto done;
    int peer = accept(listener, NULL, NULL);
    if (peer < 0)
        goto done;
    pid_t pid = -1;
    socklen_t len = sizeof(pid);
    int pid_error = getsockopt(peer, SOL_LOCAL, LOCAL_PEERPID, &pid, &len) ? errno : 0;
    printf("local_socket seqpacket_errno=%d stream_peerpid_errno=%d same_process=%d\n",
           seq_error, pid_error, !pid_error && len == sizeof(pid) && pid == getpid());
    close(peer);
    close(client);
    result = 0;
done:
    if (listener >= 0)
        close(listener);
    unlink(address.sun_path);
    rmdir(directory);
    return result;
}
