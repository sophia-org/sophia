// A disposable process for the supervisor test. No role attach or 9P traffic.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <unistd.h>

#define REQUIRE(test) do { if (!(test)) _exit(__LINE__); } while (0)

int main(int argc, char **argv, char **env) {
    REQUIRE(argc == 1 && env[0] && env[1] && env[2] && !env[3]);
    const char *launch = getenv("SOPHIA_LAUNCH_AUTH_FD");
    const char *role = getenv("PROBE_ROLE_FD");
    REQUIRE(launch && role);
    int relay = atoi(launch), stream = atoi(role);
    REQUIRE(relay >= 3 && stream >= 3 && relay != stream);
    REQUIRE(fcntl(relay, F_GETFD) == 0 && fcntl(stream, F_GETFD) == 0);

    int fd = open(argv[0], O_RDONLY | O_CLOEXEC);
    REQUIRE(fd >= 0 && close(fd) == 0);
    REQUIRE(strcmp(argv[0], "/wm") == 0);
    REQUIRE(getenv("LD_LIBRARY_PATH") && !strcmp(getenv("LD_LIBRARY_PATH"), "/lib"));
    // A real host file and an absent file give the same answer. No procfs,
    // host working directory, loader cache or other library is exposed.
    REQUIRE(open("/etc/passwd", O_RDONLY) == -1 && errno == ENOENT);
    REQUIRE(open("/etc/no-such-file", O_RDONLY) == -1 && errno == ENOENT);
    REQUIRE(open("../../etc/passwd", O_RDONLY) == -1 && errno == ENOENT);
    REQUIRE(open("/proc/self/status", O_RDONLY) == -1 && errno == ENOENT);
    REQUIRE(open("/usr/lib", O_RDONLY) == -1 && errno == ENOENT);
    REQUIRE(open("/lib/libpthread.so.0", O_RDONLY) == -1 && errno == ENOENT);
    REQUIRE(open("/wm", O_WRONLY | O_TRUNC) == -1 && errno == EPERM);
    REQUIRE(open("/wm", O_PATH) == -1 && errno == EPERM);
    REQUIRE(open("/lib", O_RDONLY) == -1 && errno == EACCES);
    REQUIRE(socket(AF_UNIX, SOCK_STREAM, 0) == -1 && errno == EPERM);
    REQUIRE(socket(AF_INET, SOCK_STREAM, 0) == -1 && errno == EPERM);
    REQUIRE(socket(AF_INET6, SOCK_DGRAM, 0) == -1 && errno == EPERM);
    REQUIRE(fork() == -1 && errno == EPERM);

    // The parent checks every open descriptor while the child is waiting.
    char byte = 0;
    REQUIRE(write(relay, &byte, 1) == 1);
    REQUIRE(read(relay, &byte, 1) == 1 && byte == 1);
    return 0;
}
