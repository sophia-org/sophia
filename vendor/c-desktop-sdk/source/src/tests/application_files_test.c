#include "sophia_application_files.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

int main(void)
{
    char row[512], name[192], file[12], writer[12], verdict[12], hex[100];
    unsigned accepted = 0, refused = 0;
    FILE *f = fopen("spec/golden/sophia-application-files-v1.tsv", "r");
    assert(f);
    while (fgets(row, sizeof(row), f)) {
        struct sophia_app_record r;
        unsigned char bytes[49], out[48];
        unsigned x;
        if (row[0] == '#')
            continue;
        assert(sscanf(row, "%191s%11s%11s%11s%99s", name, file, writer, verdict, hex) == 5);
        int app = !strcmp(file, "app-v1"), client = !strcmp(writer, "client");
        assert((app || !strcmp(file, "events")) && (client || !strcmp(writer, "session")));
        enum sophia_app_stream stream = app ? (client ? SOPHIA_APP_REQUEST : SOPHIA_APP_ANSWER)
                                            : (client ? SOPHIA_APP_ACK : SOPHIA_APP_EVENT);
        size_t n = !strcmp(hex, "-") ? 0 : strlen(hex);
        assert(!(n % 2) && n <= 98);
        for (size_t i = 0; i < n; i += 2) {
            assert(sscanf(hex + i, "%2x", &x) == 1);
            bytes[i / 2] = (uint8_t)x;
        }
        int got = sophia_app_decode(stream, bytes, n / 2, &r);
        if ((got == 0) != !strcmp(verdict, "ok")) {
            fprintf(stderr, "mismatch in %s\n", name);
            return 1;
        }
        if (!got) {
            assert(!sophia_app_encode(&r, out) && !memcmp(bytes, out, 48));
            accepted++;
        } else {
            assert(!strcmp(verdict, "reject"));
            refused++;
        }
    }
    assert(!ferror(f) && !fclose(f));
    assert(accepted == 78 && refused == 319);
    printf("application records: %u accepted, %u refused\n", accepted, refused);
    return 0;
}
