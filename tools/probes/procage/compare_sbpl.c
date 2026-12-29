/* Compile only. Link against the selected PureDarwin tree's sbpl.c. */
#include "sbpl.h"
#include <stdio.h>
#include <stdlib.h>

static int trial(const char *label, const char *source, unsigned flags) {
    void *profile = NULL;
    char *error = NULL;
    size_t size = 0;
    int rc = sbpl_compile_flags(source, NULL, NULL, flags, &profile, &size, &error);
    printf("%s %s: ", label, flags ? "strict" : "ordinary");
    if (rc) {
        printf("refused: %.200s\n", error ? error : "unknown compiler error");
    } else {
        printf("compiled %zu bytes\n", size);
    }
    free(error);
    free(profile);
    return rc != 0;
}

int main(int argc, char **argv) {
    if (argc != 2) {
        fprintf(stderr, "usage: %s profile.sb\n", argv[0]);
        return 2;
    }
    char *source = sbpl_read_file(argv[1]);
    if (!source) {
        perror(argv[1]);
        return 2;
    }
    const char *group = "(version 1)(deny default)"
                        "(deny file-read* (regex #\"^/tmp/(red|blue)$\"))";
    int refused = trial("group", group, 0);
    refused |= trial("group", group, SBPL_STRICT);
    refused |= trial("policy", source, 0);
    refused |= trial("policy", source, SBPL_STRICT);
    free(source);
    return refused;
}
