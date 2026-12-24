/* The optional status line (Sophia t257) over the scripted shell peer: one
 * read on the session's own connection, an older server without the file,
 * and every malformed or mismatched line ending the session. */
#include "shell_session_peer.h"
#undef NDEBUG
#include <assert.h>
#include <errno.h>

#define STATUS (F_STATUS - F_IMAGE_CHANNEL)

static void serve(struct rig *r, const char *line)
{
    r->p.image_data[STATUS] = (const uint8_t *)line;
    r->p.image_bytes[STATUS] = strlen(line);
}
/* The line this session negotiated, with the given counts. */
static const char *line(struct rig *r, char *b, size_t n, unsigned records, unsigned bytes)
{
    snprintf(b, n, "sophia-shell-status version=1 epoch=%u selected=%llu journal_records=%u journal_bytes=%u\n",
             PEER_EPOCH, (unsigned long long)sophia_ss_welcome(&r->s)->capabilities, records, bytes);
    return b;
}
static int take(struct rig *r, struct sophia_sf_status *out)
{
    unsigned i;
    int status = SOPHIA_9P_AGAIN;
    for (i = 0; i < 64 && status == SOPHIA_9P_AGAIN; i++) {
        rig_step(r);
        status = sophia_ss_take_status(&r->s, out);
    }
    return status;
}
static void status_is_read_without_moving_the_journal(void)
{
    struct rig r;
    struct sophia_sf_status s;
    char b[200];
    uint64_t consumed, acked;
    rig_ready(&r, &rig_config);
    consumed = r.s.files.consumed_sequence;
    acked = r.s.files.acked_sequence;
    assert(sophia_ss_take_status(&r.s, &s) == SOPHIA_9P_ARGUMENT);
    serve(&r, line(&r, b, sizeof(b), 3, 144));
    assert(!sophia_ss_request_status(&r.s));
    assert(sophia_ss_request_status(&r.s) == SOPHIA_9P_BUSY);
    assert(!take(&r, &s) && s.available && s.epoch == PEER_EPOCH);
    assert(s.selected_capabilities == sophia_ss_welcome(&r.s)->capabilities);
    assert(s.journal_records == 3 && s.journal_bytes == 144);
    assert(sophia_ss_take_status(&r.s, &s) == SOPHIA_9P_ARGUMENT);
    assert(r.s.files.consumed_sequence == consumed && r.s.files.acked_sequence == acked);
    assert(r.p.image_walks[STATUS] == 1);
    /* A fresh request reads the server's new line. */
    serve(&r, line(&r, b, sizeof(b), 0, 0));
    assert(!sophia_ss_request_status(&r.s));
    assert(!take(&r, &s) && s.available && !s.journal_records && !s.journal_bytes);
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_READY);
    rig_close(&r);
}
static void an_older_server_reports_unavailable_and_stays_ready(void)
{
    struct rig r;
    struct sophia_sf_status s;
    rig_ready(&r, &rig_config);
    r.p.image_error[STATUS] = ENOENT;
    memset(&s, 0xff, sizeof(s));
    assert(!sophia_ss_request_status(&r.s));
    assert(!take(&r, &s) && !s.available && !s.journal_records);
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_READY);
    assert(!sophia_ss_request_status(&r.s));
    assert(!take(&r, &s) && !s.available);
    rig_close(&r);
}
/* Only a walk that finds no such name is an older server. The same errno
 * from open or read is a fault, and ends the session untaken. */
static void enoent_after_walk_is_a_fault(void)
{
    unsigned stage;
    for (stage = 0; stage < 2; stage++) {
        struct rig r;
        struct sophia_sf_status s;
        char b[200];
        unsigned i;
        rig_ready(&r, &rig_config);
        serve(&r, line(&r, b, sizeof(b), 1, 48));
        if (stage)
            r.p.status_read_error = ENOENT;
        else
            r.p.status_open_error = ENOENT;
        assert(!sophia_ss_request_status(&r.s));
        for (i = 0; i < 64 && sophia_ss_state(&r.s) == SOPHIA_SS_READY; i++)
            rig_step(&r);
        assert(sophia_ss_state(&r.s) != SOPHIA_SS_READY);
        assert(sophia_ss_take_status(&r.s, &s) == SOPHIA_9P_INVALID);
        rig_close(&r);
    }
}
/* Dispatch alone refuses a bad line: nobody has to take it. */
static void a_refused_line_is_terminal_without_a_take(void)
{
    struct rig r;
    unsigned i;
    rig_ready(&r, &rig_config);
    serve(&r, "sophia-shell-status version=1 epoch=18 selected=0 journal_records=0 journal_bytes=0\n");
    assert(!sophia_ss_request_status(&r.s));
    for (i = 0; i < 64 && sophia_ss_state(&r.s) == SOPHIA_SS_READY; i++)
        rig_step(&r);
    assert(sophia_ss_state(&r.s) != SOPHIA_SS_READY);
    rig_close(&r);
}
static void a_malformed_or_mismatched_line_ends_the_session(void)
{
    static const char *const edits[] = {
        "epoch=18 selected=%llu journal_records=1 journal_bytes=48\n",  /* another epoch */
        "epoch=17 selected=%llu0 journal_records=1 journal_bytes=48\n", /* another mask */
        "epoch=17 selected=none journal_records=1 journal_bytes=48\n",
        "epoch=17 selected=%llu journal_records=1 journal_bytes=48",    /* no final LF */
        "epoch=17  selected=%llu journal_records=1 journal_bytes=48\n", /* two spaces */
        "epoch=17 selected=%llu journal_records=01 journal_bytes=48\n",
        "epoch=17 selected=%llu journal_records=257 journal_bytes=8224\n",
        "epoch=17 selected=%llu journal_records=1 journal_bytes=1048577\n",
        "epoch=17 selected=%llu journal_records=0 journal_bytes=48\n",
        "epoch=17 selected=%llu journal_records=1 journal_bytes=0\n",
        "epoch=17 selected=%llu journal_records=2 journal_bytes=63\n",
        "epoch=17 selected=%llu journal_records=1 journal_bytes=48\nx",
        "epoch=17 selected=%llu journal_records=1 journal_bytes=48 "
        "padded past the ceiling of one hundred and sixty bytes, which the reader "
        "must refuse rather than truncate, however it is spelled\n",
        "",
    };
    unsigned i;
    for (i = 0; i < sizeof(edits) / sizeof(edits[0]); i++) {
        struct rig r;
        struct sophia_sf_status s;
        char tail[260], b[320];
        rig_ready(&r, &rig_config);
        snprintf(tail, sizeof(tail), edits[i],
                 (unsigned long long)sophia_ss_welcome(&r.s)->capabilities);
        snprintf(b, sizeof(b), "%s%s", *edits[i] ? "sophia-shell-status version=1 " : "", tail);
        serve(&r, b);
        assert(!sophia_ss_request_status(&r.s));
        if (take(&r, &s) != SOPHIA_9P_INVALID) {
            fprintf(stderr, "status case %u was accepted\n", i);
            abort();
        }
        assert(sophia_ss_state(&r.s) != SOPHIA_SS_READY);
        rig_close(&r);
    }
}
int main(void)
{
    status_is_read_without_moving_the_journal();
    an_older_server_reports_unavailable_and_stays_ready();
    enoent_after_walk_is_a_fault();
    a_refused_line_is_terminal_without_a_take();
    a_malformed_or_mismatched_line_ends_the_session();
    puts("shell session status: read, unsupported server, refused lines passed");
    return 0;
}
