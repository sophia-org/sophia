/* Parent of the disposable PureDarwin descriptor and sandbox test. */
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

#define ROOT "/private/tmp/sophia-sandbox"
#define CHECK(test) do { if (!(test)) { fprintf(stderr, "failed: %s\n", #test); exit(1); } } while (0)

static void create(const char *name, char byte) {
    int fd = open(name, O_WRONLY | O_CREAT | O_EXCL, 0600);
    CHECK(fd >= 0);
    CHECK(write(fd, &byte, 1) == 1);
    CHECK(close(fd) == 0);
}

static void expect(int fd, const char *value) {
    while (*value) {
        char byte;
        CHECK(read(fd, &byte, 1) == 1 && byte == *value);
        ++value;
    }
}

static void verify(const char *name, const char *value) {
    int fd = open(name, O_RDONLY);
    CHECK(fd >= 0);
    expect(fd, value);
    CHECK(close(fd) == 0);
}

int main(void) {
    CHECK(mkdir(ROOT, 0700) == 0);
    CHECK(pathconf(ROOT, _PC_CASE_SENSITIVE) == 1);
    CHECK(mkdir(ROOT "/state", 0700) == 0);
    CHECK(mkdir(ROOT "/State", 0700) == 0);
    create(ROOT "/policy", 'p');
    create(ROOT "/Policy", 'P');
    create(ROOT "/state/current", 'c');
    create(ROOT "/State/current", 'C');
    create(ROOT "/state/red", 'x');
    create(ROOT "/state/blue", 'y');
    create(ROOT "/red", 'r');
    create(ROOT "/blue", 'b');
    create(ROOT "/green", 'g');

    int auth[2], role[2];
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, auth) == 0);
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, role) == 0);
    char relay[64], files[64];
    snprintf(relay, sizeof relay, "SOPHIA_LAUNCH_AUTH_FD=%d", auth[1]);
    snprintf(files, sizeof files, "PROBE_ROLE_FD=%d", role[1]);
    char *env[] = {relay, files, NULL};
    pid_t child = fork();
    CHECK(child >= 0);
    if (child == 0) {
        close(auth[0]);
        close(role[0]);
        execle("/usr/bin/sandbox-exec", "sandbox-exec", "-f", "/wm-check.sb",
               "--", "/wm-check", (char *)NULL, env);
        perror("exec sandbox-exec");
        _exit(127);
    }
    close(auth[1]);
    close(role[1]);
    alarm(15);
    CHECK(write(role[0], "R", 1) == 1);
    expect(role[0], "ROLE");
    expect(auth[0], "READY\n");
    CHECK(write(auth[0], "Q", 1) == 1);
    int status;
    CHECK(waitpid(child, &status, 0) == child && WIFEXITED(status) && WEXITSTATUS(status) == 0);
    char byte;
    CHECK(read(auth[0], &byte, 1) == 0 && read(role[0], &byte, 1) == 0);
    alarm(0);
    verify(ROOT "/state/red", "x");
    verify(ROOT "/state/blue", "y");
    verify(ROOT "/policy", "p");
    verify(ROOT "/Policy", "P");
    verify(ROOT "/state/current", "p");
    verify(ROOT "/State/current", "C");
    puts("SOPHIA_SANDBOX_OK");
    return 0;
}
