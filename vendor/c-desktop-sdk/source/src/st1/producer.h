/* Opt-in ST1 conformance profile. Never installed or selected by a public client. */
#ifndef ST1_PRODUCER_H
#define ST1_PRODUCER_H
#include "../sophia_shell_files.h"

/* Compile mutually exclusive profiles. Neither negotiates down. */
#if defined(SOPHIA_TEST_PULL) || defined(SOPHIA_APPLICATION_PULL) || defined(SOPHIA_LAUNCHER_PULL) || defined(SOPHIA_PANEL_PAIR)
#define TRANSFER_MAGIC "SP1"
#define TRANSFER_FILE "pixel-pull-v1"
#define TRANSFER_BITS UINT64_C(0x10000781)
enum { TRANSFER_REVISION = 19 };
#else
#define TRANSFER_MAGIC "ST1"
#define TRANSFER_FILE "pixel-transfer-v1"
#define TRANSFER_BITS UINT64_C(0x08000781)
enum { TRANSFER_REVISION = 18 };
#endif

enum { ST1_WIDTH = 1920, ST1_HEIGHT = 24, ST1_BYTES = ST1_WIDTH * ST1_HEIGHT * 4 };
enum st1_phase {
    NEGOTIATING, DISCOVERY, AVAILABLE, REQUEST, SENDING, STATUS, RELEASE, RETIRE,
    OPEN, OPENING, COMMIT, PREPARING, PRESENT, CLOSE, CLOSING, CLOSED, FAILED
};
enum st1_mode { ST1_TRANSFER, ST1_FRAMES };
struct st1 {
    uint64_t epoch, frame, returned;
    enum st1_phase phase;
    enum st1_mode mode;
};

struct sophia_sf_negotiate st1_hello(const struct st1 *);
int st1_frame_layout(const struct sophia_sf_record *);
int st1_frame_request(struct st1 *, struct sophia_sf_record *);
int st1_frame_event(struct st1 *, const struct sophia_sf_record *);
int st1_welcome(struct st1 *, const struct sophia_sf_negotiated *);
int st1_discover(struct st1 *, const uint8_t *, size_t);
int st1_offer(struct st1 *, uint8_t out[128]);
int st1_control(struct st1 *, const uint8_t *, size_t, uint64_t sequence);
int st1_sent(struct st1 *, size_t);
int st1_status(struct st1 *, const struct sophia_sf_resource_status *);
int st1_retired(struct st1 *);
int st1_return(struct st1 *, const struct sophia_sf_resource_released *);
void st1_cancel(struct st1 *);

#if defined(SOPHIA_TEST_PULL) || defined(SOPHIA_APPLICATION_PULL)
/* Supply the expected launch and first Configure independently of SP1D. */
struct st1_window {
    struct st1 state;
    uint64_t grant, channel, name, serial, sequence;
    unsigned reason;
    uint32_t width, height;
};
int st1_window_discover(struct st1_window *, const uint8_t *, size_t);
int st1_window_offer(struct st1_window *, uint64_t configure, uint8_t out[128]);
int st1_window_event(struct st1_window *, const uint8_t *, size_t);
#endif
#endif
