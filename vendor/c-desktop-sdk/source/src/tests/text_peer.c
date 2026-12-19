/* Independent native text peer (t111) for a joined host run. stdin is a
 * private connected Unix stream already admitted by the host. argv[1] is
 * editor or method. Prints no text, context or keys. */
#include "sophia_text_files.h"
#include <errno.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#define CAFE "caf\xc3\xa9"
#define E_ACUTE "\xc3\xa9"
#define ETE "\xc3\xa9t\xc3\xa9"
#define CAFETE "caf\xc3\xa9t\xc3\xa9"

static struct sophia_9p_client wire;
static struct sophia_text text;
static const char *role_name = "?", *step = "version";

static void fail(int r)
{
    fprintf(stderr, "text_peer role=%s step=%s status=fail error=%d remote=%u\n", role_name,
            step, r, text.remote_error);
    exit(1);
}
static void need(int ok)
{
    if (!ok)
        fail(SOPHIA_9P_INVALID);
}
static void wait_wire(void)
{
    struct pollfd p = {0, POLLIN, 0};
    if (sophia_9p_wants_write(&wire))
        p.events |= POLLOUT;
    if (poll(&p, 1, 100) < 0 && errno != EINTR)
        fail(SOPHIA_9P_IO);
}
static void bootstrap_reply(uint8_t type)
{
    struct sophia_9p_reply r;
    for (;;) {
        int status = sophia_9p_service(&wire, 65536);
        if (status < 0)
            fail(status);
        status = sophia_9p_peek(&wire, &r);
        if (!status)
            break;
        if (status != SOPHIA_9P_AGAIN)
            fail(status);
        wait_wire();
    }
    need(r.type == type);
    need(!sophia_9p_consume(&wire, r.handle));
}
/* The next owner record. At the end, ESTALE stands in for End when the other
 * participant has already closed. */
static const struct sophia_text_record *next(const char *name, int last)
{
    const struct sophia_text_record *e;
    step = name;
    while (!sophia_text_event(&text, &e)) {
        int r = sophia_text_dispatch(&text, 65536);
        if (r == SOPHIA_TEXT_REMOTE && last && text.remote_error == ESTALE)
            return NULL;
        if (r)
            fail(r);
        wait_wire();
    }
    return e;
}
static int is(const struct sophia_text_record *e, uint16_t kind, uint16_t flags, const char *t,
              const char *c, uint16_t cursor, uint16_t anchor)
{
    return e->kind == kind && e->flags == flags && e->text_bytes == strlen(t) &&
           !memcmp(e->text, t, e->text_bytes) && e->context_bytes == strlen(c) &&
           !memcmp(e->context, c, e->context_bytes) && e->cursor == cursor &&
           e->anchor == anchor;
}
static void ended(void)
{
    const struct sophia_text_record *e = next("end", 1);
    need(!e || (e->kind == SOPHIA_TEXT_END && e->code == 2));
}
static void editor(void)
{
    const struct sophia_text_record *e;
    uint8_t buffer[SOPHIA_TEXT_MAX_CONTEXT];
    size_t lo, hi, used;
    e = next("focus", 0);
    need(e->kind == SOPHIA_TEXT_FOCUS && e->flags == 5);
    need(!sophia_text_ack(&text, CAFE, 5, 5, 3));
    e = next("preedit", 0);
    need(is(e, SOPHIA_TEXT_PREEDIT, 0, E_ACUTE, "", 2, 2));
    need(!sophia_text_ack(&text, CAFE, 5, 5, 3));
    e = next("commit", 0);
    need(is(e, SOPHIA_TEXT_COMMIT, SOPHIA_TEXT_FLAG_REPLACE, ETE, "", 5, 3));
    /* Apply the replacement to the retained snapshot. */
    lo = e->cursor < e->anchor ? e->cursor : e->anchor;
    hi = e->cursor < e->anchor ? e->anchor : e->cursor;
    memcpy(buffer, CAFE, lo);
    memcpy(buffer + lo, e->text, e->text_bytes);
    memcpy(buffer + lo + e->text_bytes, CAFE + hi, 5 - hi);
    used = lo + e->text_bytes + 5 - hi;
    need(used == 8 && !memcmp(buffer, CAFETE, 8));
    need(!sophia_text_ack(&text, buffer, (uint16_t)used, 8, 8));
    memset(buffer, 0, sizeof buffer);
    ended();
}
static void method(void)
{
    const struct sophia_text_record *e;
    e = next("compose-e", 0);
    need(is(e, SOPHIA_TEXT_COMPOSE, 0, "e", CAFE, 5, 3));
    need(!sophia_text_answer(&text, SOPHIA_TEXT_PREEDIT, 0, E_ACUTE, 2, 2, 2));
    e = next("compose-t", 0);
    need(is(e, SOPHIA_TEXT_COMPOSE, 0, "t", CAFE, 5, 3));
    need(!sophia_text_answer(&text, SOPHIA_TEXT_COMMIT, SOPHIA_TEXT_FLAG_REPLACE, ETE, 5, 5, 3));
    ended();
}
int main(int argc, char **argv)
{
    struct sophia_9p_handle h;
    size_t bytes = sophia_9p_storage_bytes(8192, 4);
    void *storage = malloc(bytes);
    uint32_t root;
    int r;
    if (argc != 2 || (strcmp(argv[1], "editor") && strcmp(argv[1], "method")) || !storage) {
        fprintf(stderr, "usage: text_peer editor|method (stdin: connected stream)\n");
        return 2;
    }
    role_name = argv[1];
    alarm(30);
    need(!sophia_9p_init(&wire, 0, 8192, 4, 4, storage, bytes));
    need(!sophia_9p_version(&wire, &h));
    bootstrap_reply(101);
    step = "attach";
    need(!sophia_9p_attach(&wire, "", "", &h, &root));
    bootstrap_reply(105);
    step = "bind";
    r = sophia_text_init(&text, &wire, root,
                         *argv[1] == 'e' ? SOPHIA_TEXT_EDITOR : SOPHIA_TEXT_METHOD, 5);
    if (r)
        fail(r);
    if (*argv[1] == 'e')
        editor();
    else
        method();
    sophia_text_close(&text);
    sophia_9p_close(&wire);
    printf("text_peer role=%s status=pass\n", role_name);
    return 0;
}
