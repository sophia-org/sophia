#ifndef SOPHIA_COLOUR_H
#define SOPHIA_COLOUR_H
#include "sophia_application_client.h"
#include "shared_memory/producer.h"
#include <poll.h>
#ifdef SOPHIA_APPLICATION_PULL
#include "application_pull/pull.h"
#endif

struct controls {
    uint64_t keyboard, pointer;
    unsigned colour;
};
enum action { KEEP, REDRAW, CLOSE_WINDOW };
enum action input(struct controls *, const struct sophia_app_record *);
int paint(void *, unsigned char *, size_t);

struct session {
    struct sophia_app_client app;
#ifdef SOPHIA_APPLICATION_PULL
    struct sophia_pull producer;
#else
    struct sm_px_producer producer, spare;
    struct sophia_app_result settings, ready;
#endif
    struct sm_px_configure first;
    int image;
};

/* A separate build compares slot counts. A live client has no switch. */
#ifdef SOPHIA_COMPARE_THREE_SLOTS
enum { PREFERENCE = 3 };
#else
enum { PREFERENCE = 2 };
#endif
/* Client allowance for delivery of Session's final answer after validation. */
enum { RING_DELIVERY_MS = 1000, REQUEST_RETRY_MS = 1000 };
struct growth {
    struct session *session;
    struct sm_px_producer *active, *other;
    struct sophia_app_result grant;
    uint64_t number, refused, deadline, retry;
    unsigned backoff;
    enum { IDLE, ASKING, SOURCE, VALIDATING, REFUSAL_ONLY, DISCARDING } stage;
    unsigned char command[96];
    size_t bytes;
};
int grow(struct growth *, struct sm_px_configure);
int growth_source(struct growth *);
int growth_reply(struct growth *, const struct sophia_app_result *, int status);
int growth_tick(struct growth *);
int source(unsigned char bytes[72], uint64_t end);
uint64_t now_ms(void);
int wait_until(struct pollfd *, nfds_t, uint64_t deadline);
struct pollfd interest(const struct sophia_9p_client *);
int run_window(struct session *);
void report(const char *, ...);
#endif
