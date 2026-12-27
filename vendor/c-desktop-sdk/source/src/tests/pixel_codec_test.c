/* The expected values below are the decimal columns of the independent
 * corpus. Never derive an encoder input by decoding the expected bytes. */
#include "shared_memory/pixel.h"
#include "shared_memory/producer.h"
#include "sophia_shared_memory.h"
#include <errno.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static const char *row;
#define CHECK(test) do { if (!(test)) { \
    fprintf(stderr, "%s at line %d: %s\n", row, __LINE__, #test); exit(1); \
} } while (0)

static uint64_t number(const char *word)
{
    char *end;
    uintmax_t n;
    CHECK(word && *word >= '0' && *word <= '9');
    errno = 0;
    n = strtoumax(word, &end, 10);
    CHECK(!errno && !*end && n <= UINT64_MAX);
    return (uint64_t)n;
}

static enum sm_px_role role(const char *name)
{
    if (!strcmp(name, "app"))
        return PX_APP;
    CHECK(!strcmp(name, "shell"));
    return PX_SHELL;
}

static enum sm_px_family family(const char *name)
{
    if (!strcmp(name, "control")) return PX_CONTROL;
    if (!strcmp(name, "source")) return PX_SOURCE;
    if (!strcmp(name, "event")) return PX_EVENT;
    if (!strcmp(name, "frames")) return PX_FRAMES;
    if (!strcmp(name, "channel")) return PX_CHANNEL_FILE;
    CHECK(!strcmp(name, "app"));
    return PX_APP_FILE;
}

static unsigned digit(char ch)
{
    if (ch >= '0' && ch <= '9')
        return (unsigned)(ch - '0');
    CHECK(ch >= 'a' && ch <= 'f');
    return (unsigned)(ch - 'a' + 10);
}

static struct sm_px_record expected(enum sm_px_family file, char *values)
{
    uint64_t w[21] = {0};
    size_t n = 0;
    char *p;
    struct sm_px_record r = {0};
    uint64_t *v = r.value;
    for (p = strtok(values, ","); p; p = strtok(NULL, ",")) {
        CHECK(n < sizeof(w) / sizeof(w[0]));
        w[n++] = number(p);
    }
    r.kind = w[0];
    if (file == PX_CHANNEL_FILE) {
        size_t i;
        v[PX_SERIAL] = w[1];
        if (r.kind == 1) {
            CHECK(n == 21);
            v[PX_CONNECTION] = w[2];
            v[PX_GRANT] = w[3];
            v[PX_CHANNEL] = w[4];
            v[PX_MAX_SLOT_BYTES] = w[5];
            v[PX_MAX_GRANT_BYTES] = w[6];
            v[PX_MAX_WIDTH] = w[7];
            v[PX_MAX_HEIGHT] = w[8];
            v[PX_MAX_SLOTS] = w[9];
            v[PX_HELLO_TIMEOUT_MS] = w[10];
            v[PX_VALIDATION_TIMEOUT_MS] = w[11];
            v[PX_ENDPOINT_LENGTH] = w[12];
            for (i = 0; i < sizeof(r.endpoint); ++i)
                r.endpoint[i] = (unsigned char)(w[13 + i/8] >> (8 * (i%8)));
        } else {
            CHECK((r.kind == 2 && n == 3) || (r.kind == 3 && n == 4));
            v[PX_CHANNEL] = w[2];
            v[PX_REASON] = w[3];
        }
        return r;
    }
    if (file == PX_APP_FILE || file == PX_FRAMES) {
        v[PX_SERIAL] = w[1];
        if (file == PX_APP_FILE) {
            CHECK(n == 4 && r.kind == 3);
            v[PX_REQUEST_NUMBER] = w[2];
            v[PX_CAUSE] = w[3];
        } else if (r.kind == 1) {
            CHECK(n == 12);
            v[PX_CONFIGURE] = w[2];
            v[PX_WIDTH] = w[3];
            v[PX_HEIGHT] = w[4];
            v[PX_X] = w[5];
            v[PX_Y] = w[6];
            v[PX_DAMAGE_WIDTH] = w[7];
            v[PX_DAMAGE_HEIGHT] = w[8];
            v[PX_RING] = w[9];
            v[PX_SLOT] = w[10];
            v[PX_SLOT_GENERATION] = w[11];
        } else if (r.kind == 3) {
            CHECK(n == 5);
            v[PX_RING] = w[2];
            v[PX_SLOT] = w[3];
            v[PX_SLOT_GENERATION] = w[4];
        } else {
            CHECK(n == 7 && (r.kind == 2 || r.kind == 4));
            v[PX_FRAME] = w[2];
            v[PX_RESULT] = w[3];
            v[PX_CAUSE] = w[4];
            v[PX_TIME] = w[5];
            v[PX_REFRESH] = w[6];
        }
        return r;
    }
    v[PX_CONNECTION] = w[1];
    v[PX_GRANT] = w[2];
    v[PX_CHANNEL] = w[3];
    if (file == PX_CONTROL && r.kind == 1) {
        CHECK(n == 11);
        v[PX_REQUEST_NUMBER] = w[4];
        v[PX_TARGET] = w[5];
        v[PX_SLOTS] = w[6];
        v[PX_CAPACITY] = w[7];
        v[PX_FORMAT] = w[8];
        v[PX_RETURNED_RING] = w[9];
        v[PX_RETURNED_GENERATION] = w[10];
        return r;
    }
    v[PX_RING] = w[4];
    v[PX_RING_GENERATION] = w[5];
    if (file == PX_SOURCE) {
        CHECK(n == 8);
        v[PX_SLOTS] = w[6];
        v[PX_CAPACITY] = w[7];
    } else if (file == PX_CONTROL && r.kind == 2) {
        CHECK(n == 18);
        v[PX_OFFER_ID] = w[6];
        v[PX_SLOT] = w[7];
        v[PX_SLOT_GENERATION] = w[8];
        v[PX_RESOURCE] = w[9];
        v[PX_RESOURCE_GENERATION] = w[10];
        v[PX_ALLOCATION] = w[11];
        v[PX_ALLOCATION_GENERATION] = w[12];
        v[PX_OUTPUT] = w[13];
        v[PX_OUTPUT_GENERATION] = w[14];
        v[PX_TOPOLOGY_GENERATION] = w[15];
        v[PX_WIDTH] = w[16];
        v[PX_HEIGHT] = w[17];
    } else if (file == PX_EVENT) {
        CHECK(n == 14);
        v[PX_SEQUENCE] = w[6];
        v[PX_REASON] = w[12];
        if (r.kind <= 3)
            v[PX_REQUEST_NUMBER] = w[7];
        if (r.kind == 1) {
            v[PX_SLOTS] = w[8];
            v[PX_CAPACITY] = w[9];
            v[PX_FORMAT] = w[10];
            v[PX_GUARANTEES] = w[11];
            v[PX_REUSED] = w[13];
        } else if (r.kind == 4) {
            v[PX_OFFER_ID] = w[7];
            v[PX_SLOT] = w[8];
            v[PX_SLOT_GENERATION] = w[9];
            v[PX_RESOURCE] = w[10];
            v[PX_RESOURCE_GENERATION] = w[11];
            v[PX_CHANGED] = w[13];
        }
    } else {
        CHECK(file == PX_CONTROL && n == 6);
    }
    return r;
}

static void equal(const struct sm_px_record *actual, const struct sm_px_record *want)
{
    CHECK(actual->kind == want->kind);
    CHECK(!memcmp(actual->endpoint, want->endpoint, sizeof(want->endpoint)));
    CHECK(!memcmp(actual->value, want->value, sizeof(want->value)));
}

static size_t positives;
static int shared;

static enum sm_px_version version = PX_V1;
static unsigned char greeting[40];
static int prepared;
static size_t packets;

static void record(char **col, size_t count)
{
    enum sm_px_role who;
    enum sm_px_family file;
    unsigned char bytes[1024], output[PX_MAX_BYTES + 2], untouched[sizeof(output)];
    struct sm_px_record r, want, initial;
    size_t i, n;
    CHECK(count == 6);
    who = role(col[1]);
    n = strlen(col[4]) / 2;
    CHECK(n < sizeof(bytes) && 2 * n == strlen(col[4]));
    for (i = 0; i < n; ++i)
        bytes[i+1] = (unsigned char)(16 * digit(col[4][2*i]) + digit(col[4][2*i+1]));
    if (version == PX_V2 && !strcmp(col[2], "hello")) {
        /* The client sends Hello. Compare the actual packet for setup
         * against the literal and all of its negative controls. */
        CHECK(prepared);
        if (who == PX_APP && n == sizeof(greeting) && !memcmp(greeting, bytes + 1, n)) {
            CHECK(!strcmp(col[3], "ok") && !strcmp(col[5], "40,2,1,3,0,0,101,103,0"));
            ++positives;
        } else {
            CHECK(!strcmp(col[3], "reject") && !strcmp(col[5], "-"));
        }
        ++packets;
        return;
    }
    file = family(col[2]);
    memset(&initial, 0x5a, sizeof(initial));
    r = initial;
    if (!strcmp(col[3], "reject")) {
        CHECK(!strcmp(col[5], "-"));
        CHECK(!sm_px_decode_version(version, who, file, bytes + 1, n, &r));
        equal(&r, &initial);
        return;
    }
    CHECK(!strcmp(col[3], "ok") && n <= PX_MAX_BYTES);
    want = expected(file, col[5]);
    CHECK(sm_px_decode_version(version, who, file, bytes + 1, n, &r));
    equal(&r, &want);
    if (version == PX_V2 && !strcmp(row, "setup")) {
        struct sm_px_producer producer = {0};
        CHECK(!prepared);
        CHECK(!sm_px_accept_stall_and_session_loss_v2(&producer, bytes + 1, n, greeting));
        prepared = 1;
    }
    for (i = 0; i < n; ++i) {
        r = initial;
        CHECK(!sm_px_decode_version(version, who, file, bytes + 1, i, &r));
        equal(&r, &initial);
    }
    memset(untouched, 0xa5, sizeof(untouched));
    memcpy(output, untouched, sizeof(output));
    CHECK(!sm_px_encode_version(version, who, file, &want, output + 1, n - 1));
    CHECK(!memcmp(output, untouched, sizeof(output)));
    CHECK(sm_px_encode_version(version, who, file, &want, output + 1, n) == n);
    CHECK(!memcmp(output + 1, bytes + 1, n));
    CHECK(output[0] == 0xa5 && output[n+1] == 0xa5);

    /* An encoder may refuse a mutation. It may never truncate it, drop
     * fields or emit bytes that decode differently. */
    for (i = 0; i <= PX_FIELD_COUNT; ++i) {
        struct sm_px_record change = want;
        size_t written;
        if (i == PX_FIELD_COUNT)
            change.kind = UINT64_MAX;
        else
            change.value[i] = UINT64_MAX;
        memcpy(output, untouched, sizeof(output));
        written = sm_px_encode_version(version, who, file, &change, output, sizeof(output));
        if (written) {
            CHECK(written == n && sm_px_decode_version(version, who, file, output, written, &r));
            equal(&r, &change);
        } else {
            CHECK(!memcmp(output, untouched, sizeof(output)));
        }
    }
    /* Invalid name bytes, nonzero padding and an endpoint on any
     * other kind must all fail before writing the destination. */
    for (i = 0; i < sizeof(want.endpoint); ++i) {
        struct sm_px_record change = want;
        change.endpoint[i] = '/';
        memcpy(output, untouched, sizeof(output));
        CHECK(!sm_px_encode_version(version, who, file, &change, output, sizeof(output)));
        CHECK(!memcmp(output, untouched, sizeof(output)));
    }
    ++positives;
}

static void geometry(char **col, size_t count)
{
    /* A refused layout leaves the output untouched, even for zero inputs. */
    size_t extent = shared ? SIZE_MAX : 0, total;
    CHECK(count == 6);
    uint64_t slots = number(col[2]), capacity = number(col[3]);
    enum sm_px_role who = role(col[1]);
    total = sm_px_layout(who, slots, capacity, &extent);
    if (slots <= SIZE_MAX && capacity <= SIZE_MAX) {
        struct sophia_sm_source_layout l = {
            who == PX_APP ? SOPHIA_SM_APPLICATION : SOPHIA_SM_SHELL,
            (size_t)slots, (size_t)capacity, SIZE_MAX
        };
        size_t stride = shared ? SIZE_MAX : 0;
        CHECK(sophia_sm_source_bytes(l, &stride) == total && stride == extent);
    } else {
        CHECK(!total);
    }
    if (shared) {
        if (!strcmp(col[4], "reject")) {
            CHECK(!strcmp(col[5], "-") && !total && extent == SIZE_MAX);
            return;
        }
        CHECK(total && extent && extent != SIZE_MAX);
    }
    CHECK(total == number(col[5]) && extent == number(col[4]));
}

static void admission(char **col, size_t count)
{
    struct sm_px_record r = {0};
    size_t bytes;
    int accepted;
    CHECK(count == 12);
    r.kind = PX_FRAME_OFFER;
    r.value[PX_WIDTH] = number(col[2]);
    r.value[PX_HEIGHT] = number(col[3]);
    r.value[PX_X] = number(col[4]);
    r.value[PX_Y] = number(col[5]);
    r.value[PX_DAMAGE_WIDTH] = number(col[6]);
    r.value[PX_DAMAGE_HEIGHT] = number(col[7]);
    bytes = sm_px_image_bytes(number(col[1]), r.value[PX_WIDTH], r.value[PX_HEIGHT]);
    CHECK(number(col[8]) <= 1);
    accepted = bytes != 0 && sm_px_damage(&r, (int)number(col[8])) &&
               sm_px_generation(number(col[9]), number(col[10]));
    if (shared) {
        if (!strcmp(col[11], "reject")) {
            CHECK(!accepted);
            return;
        }
        CHECK(accepted && bytes > 0);
    }
    CHECK((accepted ? bytes : 0) == number(col[11]));
}

static size_t run(const char *path, void (*test)(char **, size_t))
{
    char line[4096], *col[12], *word;
    size_t count, total = 0;
    FILE *file = fopen(path, "r");
    row = path;
    CHECK(file);
    while (fgets(line, sizeof(line), file)) {
        if (*line == '#' || *line == '\n')
            continue;
        CHECK(strchr(line, '\n') || feof(file));
        count = 0;
        for (word = strtok(line, "\t\r\n"); word; word = strtok(NULL, "\t\r\n")) {
            CHECK(count < sizeof(col) / sizeof(col[0]));
            col[count++] = word;
        }
        CHECK(count);
        row = col[0];
        test(col, count);
        ++total;
        row = path;
    }
    CHECK(!ferror(file) && !fclose(file) && total);
    return total;
}

/* Small standalone controls for check-pixel-codec, independent of the
 * external Sophia tables. Each body begins at byte 16 of its file. */
static void channel_controls(void)
{
    unsigned char settings[160] = {
        'S', 'A', 'W', '1', 1, [8] = 1, [16] = 2, [24] = 3, [32] = 4,
        [40] = 8, [48] = 16, [56] = 9, [60] = 10, [64] = 2, [68] = 12,
        [72] = 14, [76] = 3, [80] = 'a', '-', '9'
    };
    unsigned char ready[160] = {'S', 'A', 'W', '1', 2, [8] = 5, [16] = 4};
    unsigned char closed[160] = {'S', 'A', 'W', '1', 3, [8] = 6, [16] = 4, [24] = 4};
    unsigned char buf[160];
    const unsigned char *records[] = {settings, ready, closed};
    struct sm_px_record r;
    size_t i;
    row = "application pixel-channel-v1 controls";
    for (i = 0; i < 3; ++i) {
        CHECK(!sm_px_decode(PX_SHELL, PX_CHANNEL_FILE, records[i], 160, &r));
        CHECK(!sm_px_decode(PX_APP, PX_FRAMES, records[i], 160, &r));
        CHECK(sm_px_decode(PX_APP, PX_CHANNEL_FILE, records[i], 160, &r));
        CHECK(r.kind == i + 1 && r.value[PX_CHANNEL] == 4);
        CHECK(!sm_px_encode(PX_SHELL, PX_CHANNEL_FILE, &r, buf, sizeof(buf)));
        CHECK(sm_px_encode(PX_APP, PX_CHANNEL_FILE, &r, buf, sizeof(buf)) == 160);
        CHECK(!memcmp(buf, records[i], sizeof(buf)));
    }
    CHECK(sm_px_decode(PX_APP, PX_CHANNEL_FILE, settings, 160, &r));
    CHECK(r.value[PX_ENDPOINT_LENGTH] == 3 && !memcmp(r.endpoint, "a-9", 3));
    r.value[PX_ENDPOINT_LENGTH] = 64;
    memset(r.endpoint, 'z', 64);
    CHECK(sm_px_encode(PX_APP, PX_CHANNEL_FILE, &r, buf, sizeof(buf)) == 160);
    CHECK(buf[143] == 'z' && buf[144] == 0);
    r.value[PX_ENDPOINT_LENGTH] = 63;
    CHECK(!sm_px_encode(PX_APP, PX_CHANNEL_FILE, &r, buf, sizeof(buf)));
    r.value[PX_ENDPOINT_LENGTH] = 65;
    CHECK(!sm_px_encode(PX_APP, PX_CHANNEL_FILE, &r, buf, sizeof(buf)));
    memset(r.endpoint, 0, sizeof(r.endpoint));
    for (i = 0; i <= 2; ++i) {
        r.value[PX_ENDPOINT_LENGTH] = i;
        memset(r.endpoint, '.', i);
        CHECK(!sm_px_encode(PX_APP, PX_CHANNEL_FILE, &r, buf, sizeof(buf)));
    }
}

int main(int argc, char **argv)
{
    size_t records, layouts, admissions;
    if (argc == 3 && !strcmp(argv[2], "v2")) {
        version = PX_V2;
        records = run(argv[1], record);
        row = "application pixels v2 corpus counts";
        CHECK(records == 245 && positives == 50 && packets == 16);
        printf("application pixels v2: %zu accepted, %zu refused, including %zu Hello checks\n",
               positives, records - positives, packets);
        return 0;
    }
    row = "usage: pixel_codec_test records.tsv layout.tsv admission.tsv [external|shared]";
    shared = argc == 5 && !strcmp(argv[4], "shared");
    CHECK(argc == 4 || (argc == 5 && (shared || !strcmp(argv[4], "external"))));
    channel_controls();
    records = run(argv[1], record);
    layouts = run(argv[2], geometry);
    admissions = run(argv[3], admission);
    row = "draft 3 corpus counts";
    if (argc == 4)
        CHECK(records == 704 && positives == 70 && layouts == 22 && admissions == 29);
    if (shared) {
        row = "shared version 1 corpus counts";
        CHECK(records == 1755 && positives == 254 && layouts == 35 && admissions == 86);
    }
    printf("pixel codec: %zu accepted, %zu refused, %zu layouts, %zu admission cases\n",
           positives, records - positives, layouts, admissions);
    return 0;
}
