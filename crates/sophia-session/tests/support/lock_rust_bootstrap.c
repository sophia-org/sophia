/* Test-only descriptor bootstrap, not an authentication client. Keep the
 * supervisor's process and kernel channel unchanged across exec. Rust can
 * safely duplicate stdin without adding raw-fd adoption to production code. */
#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <errno.h>
#include <limits.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#ifndef SOPHIA_TEST_CHILD
#define SOPHIA_TEST_CHILD "lock_authenticated_transport::rust_peer::protected_rust_child"
#endif

int main(int argc, char **argv) {
    assert(argc == 4);
#ifdef SOPHIA_TEST_GRANT_ISSUER
    const char *key = "SOPHIA_GRANT_ISSUER_FD";
#else
    const char *key = "SOPHIA_LAUNCH_AUTH_FD";
#endif
    const char *value = getenv(key); assert(value);
    char *end; errno = 0; long fd = strtol(value, &end, 10);
    assert(!errno && *end == 0 && fd > 2 && fd <= INT_MAX);
    assert(dup2((int)fd, STDIN_FILENO) == STDIN_FILENO);
    assert(close((int)fd) == 0);
    assert(unsetenv(key) == 0);
    assert(setenv("SOPHIA_TEST_LOCK_SOCKET", argv[2], 1) == 0);
    assert(setenv("SOPHIA_TEST_LOCK_REPORT", argv[3], 1) == 0);
#ifdef SOPHIA_TEST_EXTERNAL_PEER
#ifdef SOPHIA_TEST_GRANT_ISSUER
    char *args[] = {argv[1], strcmp(argv[2],"unused") ? argv[2] : NULL, NULL};
#else
    char *args[] = {argv[1], NULL};
#endif
#else
    char *args[] = {argv[1], "--ignored", "--exact",
        SOPHIA_TEST_CHILD,
        "--nocapture", NULL};
#endif
    execv(argv[1], args);
    return 111;
}
