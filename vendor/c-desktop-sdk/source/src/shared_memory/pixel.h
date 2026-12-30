#ifndef SM_PIXEL_CODEC_H
#define SM_PIXEL_CODEC_H

/* Private t444 codec, including t443 application channel snapshots. No installed ABI, storage or authority.
 * All values are unsigned, widened before validation. Start from zero,
 * set kind and only the fields belonging to that record. The caller selects
 * the family from the file and the role from the connection. */
#include <stddef.h>
#include <stdint.h>

enum sm_px_role { PX_APP = 1, PX_SHELL };
enum sm_px_family { PX_CONTROL = 1, PX_SOURCE, PX_EVENT, PX_FRAMES, PX_APP_FILE, PX_CHANNEL_FILE };
enum sm_px_control { PX_REQUEST = 1, PX_SHELL_OFFER, PX_MAPPED, PX_RETURN, PX_DISCARD };
enum sm_px_event { PX_GRANTED = 1, PX_READY, PX_REFUSED, PX_SLOT_RELEASED, PX_CLOSED };
enum sm_px_frame { PX_FRAME_OFFER = 1, PX_OUTCOME, PX_RELEASED, PX_PRESENTED };
enum { PX_RING_SOURCE = 1, PX_CREATE_REFUSED = 3, PX_MAX_BYTES = 160 };
enum sm_px_channel { PX_CHANNEL_SETTINGS = 1, PX_CHANNEL_READY, PX_CHANNEL_CLOSED };
enum sm_px_channel_reason {
    PX_PEER_DISCONNECT = 1, PX_PROTOCOL_FAULT, PX_HELLO_TIMEOUT, PX_GRANT_REVOKED
};

/* Named fields are independent of wire offsets. Absent fields are zero.
 * The two generation fields for the ring and the slot have different rules. */
enum sm_px_field {
    PX_CONNECTION, PX_GRANT, PX_CHANNEL, PX_RING, PX_RING_GENERATION,
    PX_REQUEST_NUMBER, PX_TARGET, PX_SLOTS, PX_CAPACITY, PX_FORMAT,
    PX_RETURNED_RING, PX_RETURNED_GENERATION, PX_OFFER_ID, PX_SLOT,
    PX_SLOT_GENERATION, PX_RESOURCE, PX_RESOURCE_GENERATION,
    PX_ALLOCATION, PX_ALLOCATION_GENERATION, PX_OUTPUT, PX_OUTPUT_GENERATION,
    PX_TOPOLOGY_GENERATION, PX_WIDTH, PX_HEIGHT, PX_SEQUENCE, PX_GUARANTEES,
    PX_REASON, PX_REUSED, PX_CHANGED, PX_SERIAL, PX_CONFIGURE, PX_X, PX_Y,
    PX_DAMAGE_WIDTH, PX_DAMAGE_HEIGHT, PX_FRAME, PX_RESULT, PX_CAUSE,
    PX_TIME, PX_REFRESH, PX_MAX_SLOT_BYTES, PX_MAX_GRANT_BYTES, PX_MAX_WIDTH,
    PX_MAX_HEIGHT, PX_MAX_SLOTS, PX_HELLO_TIMEOUT_MS, PX_VALIDATION_TIMEOUT_MS,
    PX_ENDPOINT_LENGTH, PX_FIELD_COUNT
};
struct sm_px_record {
    uint64_t kind, value[PX_FIELD_COUNT];
    /* Length-delimited ASCII. A 64-byte name has no terminator. */
    unsigned char endpoint[64];
};

/* Exactly one record. No partial writes or ownership transfer. Decode
 * returns 1 on success, encode returns bytes written. Zero means invalid
 * or insufficient space. A source still requires separate handle checks. */
int sm_px_decode(enum sm_px_role, enum sm_px_family, const void *, size_t,
                 struct sm_px_record *);
size_t sm_px_encode(enum sm_px_role, enum sm_px_family, const struct sm_px_record *,
                    void *, size_t);

/* Select the carrier from the connection. V2 is application-only and
 * preserves every assigned guarantee bit. Neither decoder grants admission. */
enum sm_px_version { PX_V1 = 1, PX_V2 = 2 };
int sm_px_decode_version(enum sm_px_version, enum sm_px_role, enum sm_px_family,
                         const void *, size_t, struct sm_px_record *);
size_t sm_px_encode_version(enum sm_px_version, enum sm_px_role, enum sm_px_family,
                            const struct sm_px_record *, void *, size_t);

/* Wire bytes at the start of each slot, independent of host page size. */
#define SM_PX_HEADER_BYTES 4096u

/* Return the source size or zero. The optional extent is set on success. */
size_t sm_px_layout(enum sm_px_role, uint64_t slots, uint64_t capacity, size_t *extent);

/* Separate numeric admission checks. Call after matching live state.
 * These do not check custody, granted dimensions, slot ownership or identity. */
size_t sm_px_image_bytes(uint64_t capacity, uint64_t width, uint64_t height);
int sm_px_damage(const struct sm_px_record *frame_offer, int first_after_configure);
int sm_px_generation(uint64_t previous, uint64_t offered);

#endif
