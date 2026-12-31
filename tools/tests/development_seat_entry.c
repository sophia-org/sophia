/* Test-only entry for the production development seat filter. */
#define _GNU_SOURCE
#include "restrict.h"
#include <stdio.h>
#include <sys/prctl.h>
#include <unistd.h>
int main(int argc, char **argv) {
    if (argc < 2 || getuid() == 0) return 2;
    if (prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) ||
        development_scope() || development_socket_filter()) {
        perror("boundary entry refused"); return 2;
    }
    execv(argv[1], argv + 1);
    perror("boundary entry exec"); return 2;
}
