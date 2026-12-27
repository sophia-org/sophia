#ifndef SOPHIA_APPLICATION_FILES_H
#define SOPHIA_APPLICATION_FILES_H
#include "sophia_launch_auth.h"
#ifdef __cplusplus
extern "C" {
#endif

/* Draft application files v1. A stream selects both file and writer. */
#define SOPHIA_APP_BYTES 48u
#define SOPHIA_APP_NO_PIXEL_PATH 4u
enum sophia_app_stream { SOPHIA_APP_REQUEST, SOPHIA_APP_ANSWER, SOPHIA_APP_EVENT, SOPHIA_APP_ACK };
enum sophia_app_kind {
    SOPHIA_APP_CREATE = 1,
    SOPHIA_APP_CREATED,
    SOPHIA_APP_REFUSED,
    SOPHIA_APP_RETIRE,
    SOPHIA_APP_RETIRED
};
enum sophia_app_event {
    SOPHIA_APP_CONFIGURE = 1,
    SOPHIA_APP_FOCUS,
    SOPHIA_APP_UNFOCUS,
    SOPHIA_APP_INPUT,
    SOPHIA_APP_CANCEL,
    SOPHIA_APP_CLOSE_REQUESTED,
    SOPHIA_APP_END,
    SOPHIA_APP_ACK_KIND,
    SOPHIA_APP_LAYOUT = 10
};
enum sophia_app_input {
    SOPHIA_APP_KEY = 1,
    SOPHIA_APP_BUTTON,
    SOPHIA_APP_MOTION,
    SOPHIA_APP_SCROLL,
    SOPHIA_APP_ENTER,
    SOPHIA_APP_LEAVE
};
/* Zero-initialize. window holds the numeric value of the 16 hex digits.
 * Create carries its request in serial. Other fields apply only to their kind. */
struct sophia_app_record {
    enum sophia_app_stream stream;
    uint16_t kind;
    uint64_t serial, request, window, lease, time_us;
    uint32_t width, height, scale, cause, scope, keymap, group, modifiers, code;
    int32_t x, y;
    uint8_t input, down, repeat;
};
/* On failure return SOPHIA_9P_INVALID without changing the output. */
int sophia_app_encode(const struct sophia_app_record *, uint8_t out[SOPHIA_APP_BYTES]);
int sophia_app_decode(enum sophia_app_stream, const void *, size_t, struct sophia_app_record *);
int sophia_app_needs_ack(const struct sophia_app_record *);

#ifdef __cplusplus
}
#endif
#endif
