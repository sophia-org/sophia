#ifndef SOPHIA_APPLICATION_PULL_H
#define SOPHIA_APPLICATION_PULL_H
#include "../sophia_application_client.h"
#include "../shared_memory/producer.h"
#include "../st1/producer.h"

/* Linux opt-in SDK. Zero once per window, never copy. The caller owns the
 * authenticated application and image sockets and drives their deadlines.
 * Any error ends the connection. Drop also abandons an uncertain loan. */
struct sophia_pull {
    struct sophia_app_client *app;
    struct sm_px_record channel;
    struct st1_window loan;
    int image, source;
    uint8_t packet[88];
    unsigned char *mapping;
    size_t capacity;
};

int sophia_pull_hello(struct sophia_pull *, struct sophia_app_client *,
                      const struct sophia_app_result *, unsigned char hello[40]);
int sophia_pull_send(struct sophia_pull *, int image, const unsigned char hello[40]);
/* After ACK 1 and image readability, receive once before walking the file.
 * Bind to its first read before exposing any writable bytes. */
int sophia_pull_receive(struct sophia_pull *, uint64_t window);
int sophia_pull_bind(struct sophia_pull *, const struct sophia_app_result *);
int sophia_pull_fits(const struct sophia_pull *, struct sm_px_configure);
int sophia_pull_draw(struct sophia_pull *, struct sm_px_configure, sm_px_fill, void *);
int sophia_pull_event(struct sophia_pull *, const struct sophia_app_result *);
void sophia_pull_drop(struct sophia_pull *);
#endif
