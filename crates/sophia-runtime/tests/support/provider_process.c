// Probe the private view without logging a host reading or opening a connection.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>

#define REQUIRE(test) do { if (!(test)) _exit(__LINE__); } while (0)

static int can_open(const char *name) {
    int fd = open(name, O_RDONLY | O_CLOEXEC);
    if (fd < 0) return 0;
    REQUIRE(!close(fd));
    return 1;
}

int main(int argc, char **argv) {
    REQUIRE(argc == 1 && !strcmp(argv[0], "/provider"));
    REQUIRE(getenv("SOPHIA_LAUNCH_AUTH_FD") && getenv("SOPHIA_SERVICE_9P_FD"));
    int relay = atoi(getenv("SOPHIA_LAUNCH_AUTH_FD"));
    int stream = atoi(getenv("SOPHIA_SERVICE_9P_FD"));
    REQUIRE(relay >= 3 && stream >= 3 && stream != relay);
    REQUIRE(!getenv("SOPHIA_SERVICE_9P_SOCKET") && !getenv("PROBE_ROLE_FD"));
    REQUIRE(!getenv("HOME") && !getenv("DISPLAY") && !getenv("XDG_RUNTIME_DIR"));
    struct timeval timeout = {0};
    REQUIRE(!setsockopt(stream, SOL_SOCKET, SO_RCVTIMEO, &timeout, sizeof(timeout)));
    REQUIRE(!setsockopt(stream, SOL_SOCKET, SO_SNDTIMEO, &timeout, sizeof(timeout)));
    int on = 1;
    REQUIRE(setsockopt(stream, SOL_SOCKET, SO_PASSCRED, &on, sizeof(on)) < 0 && errno == EPERM);
    int system = can_open("/proc/stat");
    int battery = can_open("/sys/class/power_supply");
    const char *pulse = getenv("PULSE_SERVER");
    const char *network = getenv("SOPHIA_SERVICE_HOST_FD");
    REQUIRE(system + battery + !!pulse + !!network == 1);
    REQUIRE(can_open("/proc/meminfo") == system);
    REQUIRE(!can_open("/proc/self/status") && !can_open("/sys/devices"));
    REQUIRE(!can_open("/etc/passwd") && !can_open("/usr/lib") && !can_open("/wm"));
#ifdef LIBDIR
    REQUIRE(!getenv("LD_LIBRARY_PATH"));
    REQUIRE(can_open(LIBDIR "/libc.so.6"));
    REQUIRE(!can_open(LIBDIR "/unlisted") && !can_open("/etc/hidden"));
    REQUIRE(!can_open("/lib/libc.so.6") && !can_open("/nix/store"));
#endif
    REQUIRE(!can_open("/pulse") && !can_open("/pulse/cookie"));
    REQUIRE(open("/provider", O_WRONLY) < 0 && errno == EPERM);
    REQUIRE(socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0) < 0 && errno == EPERM);
    REQUIRE(socket(AF_INET6, SOCK_DGRAM, 0) < 0 && errno == EPERM);
    REQUIRE(fork() < 0 && errno == EPERM);
    int local = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (pulse) {
        REQUIRE(!strcmp(pulse, "unix:/pulse/native"));
        REQUIRE(local >= 0 && !close(local));
    } else {
        REQUIRE(local < 0 && errno == EPERM);
    }
    if (network) {
        int fd = atoi(network), domain, protocol;
        socklen_t n = sizeof(domain);
        REQUIRE(fd >= 3 && fd != relay && fd != stream);
        REQUIRE(!getsockopt(fd, SOL_SOCKET, SO_DOMAIN, &domain, &n) && domain == AF_NETLINK);
        REQUIRE(!getsockopt(fd, SOL_SOCKET, SO_PROTOCOL, &protocol, &n) && protocol == 0);
    }
    char result = system ? 's' : battery ? 'b' : pulse ? 'v' : 'n';
    REQUIRE(write(relay, &result, 1) == 1);
    REQUIRE(read(relay, &result, 1) == 1 && result == 1);
    return 0;
}
