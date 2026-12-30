#ifndef SOPHIA_APPLICATION_CLIENT_H
#define SOPHIA_APPLICATION_CLIENT_H
#include "sophia_application_files.h"
#include "sophia_namespace.h"
#ifdef __cplusplus
extern "C" {
#endif

/* Launch through the existing namespace and launch clients. connect returns
 * an owned fd or -1/errno. Supply the admitted role and root to init once
 * sophia_la_ready. A reconnect always starts with fresh transports and init. */
int sophia_app_connect(int directory, const struct sophia_ns_discovery *);
int sophia_app_login(struct sophia_la_client *, struct sophia_9p_client *role,
                     struct sophia_9p_client *relay, uint64_t now_msec);

enum sophia_app_file {
    SOPHIA_APP_MAIN = 1,
    SOPHIA_APP_EVENTS,
    SOPHIA_APP_KEYMAP,
    SOPHIA_APP_LABEL,
    SOPHIA_APP_PIXEL_CHANNEL,
    SOPHIA_APP_PIXEL_RING,
    SOPHIA_APP_FRAMES,
#ifdef SOPHIA_APPLICATION_PULL
    SOPHIA_APP_PULL
#endif
};
enum sophia_app_op {
    SOPHIA_APP_WALK = 1,
    SOPHIA_APP_OPEN,
    SOPHIA_APP_READ,
    SOPHIA_APP_WRITE,
    SOPHIA_APP_PIN,
    SOPHIA_APP_CHUNK,
    SOPHIA_APP_CLUNK,
    /* Output only. Walk stopped after one or more directories. No new fid
     * and no wire errno. Only this file failed to open. */
    SOPHIA_APP_PARTIAL_WALK
};
#define SOPHIA_APP_FILES (3u + 4u * 32u) /* actual concurrency also limited by available fids */
#define SOPHIA_APP_CHUNK_BYTES 1024u

struct sophia_app_pending {
    struct sophia_9p_handle handle;
    enum sophia_app_op op;
    uint32_t count;
};
struct sophia_app_slot {
    struct sophia_app_pending read, other;
    enum sophia_app_file file;
    uint64_t window, serial, ack;
    uint32_t fid, iounit, generation, length;
    int opened, ended, creating;
#ifdef SOPHIA_APPLICATION_PULL
    uint64_t configure;
    uint32_t width, height, scale;
#endif
};
struct sophia_app_client {
    struct sophia_9p_client *wire;
    uint32_t root;
    uint64_t last_create, outstanding, channel_serial;
    uint64_t channel_generation;
    unsigned pixel_version, channel_walked, channel_ready;
    int terminal;
    struct sophia_app_slot files[SOPHIA_APP_FILES];
};
struct sophia_app_result {
    enum sophia_app_op op;
    enum sophia_app_file file;
    uint64_t window;
    uint32_t remote_error, generation, length, bytes;
    uint32_t walked; /* prefix length for SOPHIA_APP_PARTIAL_WALK */
    struct sophia_app_record record;
    uint8_t data[SOPHIA_APP_CHUNK_BYTES];
};

/* Exclusive borrowed pipeline. Window is zero for app-v1, keymap and
 * the selected pixel channel. Opening queues Walk. On success next queues
 * Lopen and reports only its final result.
 * Use one read per file. An app-v1 read can wait across a Create or Retire.
 * A successful queue operation returns zero. No implicit retries. */
int sophia_app_init(struct sophia_app_client *, struct sophia_9p_client *, uint32_t root);
/* Select application pixels v2 before the first Create or pixel Walk.
 * The caller accepts both a possible stall and loss of the desktop session.
 * This grants no authority. No automatic fallback or reconnect opt-in.
 * Read Channel, send Hello once and wait for matching Ready before Create. */
int sophia_app_accept_stall_and_session_loss_v2(struct sophia_app_client *);
int sophia_app_open(struct sophia_app_client *, enum sophia_app_file, uint64_t window);
int sophia_app_clunk(struct sophia_app_client *, enum sophia_app_file, uint64_t window);
int sophia_app_create(struct sophia_app_client *, uint64_t request, uint32_t width,
                      uint32_t height);
int sophia_app_retire(struct sophia_app_client *, uint64_t window);
int sophia_app_read(struct sophia_app_client *, uint64_t window); /* 0 reads app-v1 */
/* Read one settings, ring or frame record. SOPHIA_APP_READ returns its
 * checked bytes in data[0..bytes]. The caller still checks custody and identity.
 * A waiting ring or frame read may overlap one write on the same file. */
int sophia_app_read_pixel(struct sophia_app_client *, enum sophia_app_file, uint64_t window);
int sophia_app_write_pixel(struct sophia_app_client *, enum sophia_app_file, uint64_t window,
                           const void *record, size_t bytes);
int sophia_app_ack(struct sophia_app_client *, uint64_t window, uint64_t serial);
int sophia_app_label(struct sophia_app_client *, uint64_t window, const char *class_name,
                     const char *title); /* two empty strings clear */
int sophia_app_pin(struct sophia_app_client *);
int sophia_app_chunk(struct sophia_app_client *, uint32_t generation, uint32_t index);
/* Call sophia_9p_service with a byte budget, drain next until AGAIN. Results
 * are owned copies. REMOTE reports a wire error even when the number is zero.
 * Clunk an unsuccessfully opened fid if Lopen failed. On loss or malformed
 * reply, abandon the connection. Cancel abandons all work without replay.
 * The caller owns the fd and storage throughout. */
int sophia_app_next(struct sophia_app_client *, struct sophia_app_result *);
void sophia_app_cancel(struct sophia_app_client *);

#ifdef __cplusplus
}
#endif
#endif
