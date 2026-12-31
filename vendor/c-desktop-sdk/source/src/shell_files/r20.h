#ifndef SOPHIA_SHELL_FILES_R20_H
#define SOPHIA_SHELL_FILES_R20_H
/* Draft shell revision 20: selection, Limits, the FrameCommit scene and the
 * pointer records of TARGET_POINTER (spec/sophia-shell-r20.md).
 * Private: this header is not installed, and no client offers the revision. */
#include "../sophia_shell_files.h"
#include "../sophia_shell_frames.h"

#define SF_R20_REVISION 20u
#define SF_R20_BASE UINT64_C(0x30040781)
#define SF_R20_POINTER UINT64_C(0x40000000)
#define SF_R20_OVERLAY UINT64_C(0x80000000)
#define SF_R20_LIMITS_BYTES (SOPHIA_SF_HEADER_BYTES + 296u)

/* `base` may hold the two raised ceilings, which revision 19 refuses. */
struct sf_r20_limits {
    struct sophia_sf_header header;
    struct sophia_sf_limits base;
    uint16_t hover_granted, press_granted, drag_granted;
    uint32_t drag_axis_steps, drag_max_rate_millihz;
    uint32_t max_overlays, max_overlay_extent_px, max_overlay_bytes, overlay_lifetime_ms;
};

/* `extensions` is SF_R20_POINTER, SF_R20_OVERLAY, both or 0. Each function
 * returns 0, -1 for a value the contract refuses, or -4 for a bad argument.
 * The output is written only on success. */
int sf_r20_offer(uint64_t extensions, struct sophia_sf_negotiate *offer);
/* A host's answer to an offer, given the extensions it implements in full. */
int sf_r20_select(const struct sophia_sf_negotiate *offer, uint64_t implemented,
                  uint64_t *capabilities);
/* The client's check of the answer to its own offer. */
int sf_r20_reply(const struct sophia_sf_negotiate *offer, const struct sophia_sf_negotiated *reply);
int sf_r20_limits_encode(void *dst, size_t capacity, uint64_t extensions,
                         const struct sf_r20_limits *limits, size_t *written);
int sf_r20_limits_decode(const void *src, size_t bytes, uint64_t extensions,
                         struct sf_r20_limits *out);

/* The word at offset 44 of a target row. */
enum {
    SF_R20_HOVER = 1,
    SF_R20_PRESS = 2,
    SF_R20_STEPS_VERTICAL = 4,
    SF_R20_STEPS_HORIZONTAL = 8,
    SF_R20_DRAG_X = 16,
    SF_R20_DRAG_Y = 32
};
#define SF_R20_TARGET_BYTES 48u
/* `limits` holds the permissions. All are 0 if TARGET_POINTER was not selected. */
int sf_r20_target_encode(uint8_t row[SF_R20_TARGET_BYTES], const struct sf_r20_limits *limits,
                         const struct sophia_sf_content_target *target, uint32_t flags);
int sf_r20_target_decode(const uint8_t row[SF_R20_TARGET_BYTES], const struct sf_r20_limits *limits,
                         struct sophia_sf_content_target *target, uint32_t *flags);

#define SF_R20_MAX_TARGETS 128u
#define SF_R20_OVER_LIMITS (-2)
struct sf_r20_target {
    struct sophia_sf_content_target target;
    uint32_t flags;
};
/* A FrameCommit of the bar and its popout. The revision 19 panel codec handles
 * everything but the targets, so the record itself holds none. An overlay is
 * not supported. SF_R20_OVER_LIMITS is a count above max_candidate_targets. */
int sf_r20_commit_encode(void *dst, size_t capacity, const struct sf_r20_limits *limits,
                         const struct sophia_sft_record *commit,
                         const struct sf_r20_target *targets, size_t count, size_t *written);
/* `targets` has room for SF_R20_MAX_TARGETS and is written only on success. */
int sf_r20_commit_decode(const void *src, size_t bytes, const struct sf_r20_limits *limits,
                         struct sophia_sft_record *commit, struct sf_r20_target *targets,
                         size_t *count);

/* The targets of one scene, for the panel's commit. */
struct sf_r20_scene_targets {
    const struct sf_r20_limits *limits;
    const struct sf_r20_target *targets;
    size_t count;
};

enum {
    SF_R20_POINTER_HOVER = 60,
    SF_R20_POINTER_PRESS = 61,
    SF_R20_POINTER_PRESS_END = 62,
    SF_R20_POINTER_DRAG = 63,
    SF_R20_POINTER_STEPS = 64,
    SF_R20_POINTER_ACK = 283
};
#define SF_R20_POINTER_MAX_BYTES (SOPHIA_SF_HEADER_BYTES + 128u)
#define SF_R20_ACTION_SECONDARY 4u

/* The presented target that a record names. */
struct sf_r20_place {
    uint64_t output_id, output_generation, candidate_generation, presentation_epoch,
        interaction_generation, allocation_id, allocation_generation, target_id, target_generation,
        action_id;
};
/* header.kind says which member holds the rest. grant_connection_epoch on the
 * wire is header.epoch. */
struct sf_r20_pointer {
    struct sophia_sf_header header;
    uint64_t transaction, grant_content_epoch;
    uint64_t event_id; /* 0 in an ack, which has none */
    union {
        struct {
            struct sf_r20_place place; /* all 0 when over none */
            uint64_t sequence;
            uint16_t state, reason; /* state 1 over, 2 none */
        } hover;
        struct {
            struct sf_r20_place place;
            uint64_t press_id;
        } press;
        struct {
            uint64_t press_id;
            uint16_t outcome, reason; /* 1 released inside, 2 outside, 3 cancelled */
        } press_end;
        struct {
            uint64_t press_id, sequence;
            uint32_t x, y;
            uint16_t final;
        } drag;
        struct {
            struct sf_r20_place place;
            uint64_t sequence;
            int16_t vertical, horizontal; /* positive is down or right */
        } steps;
        struct {
            uint64_t sequence;
            uint16_t kind; /* 1 hover, 2 drag, 3 steps */
        } ack;
    } value;
};
int sf_r20_pointer_encode(void *dst, size_t capacity, const struct sf_r20_pointer *record,
                          size_t *written);
int sf_r20_pointer_decode(const void *src, size_t bytes, struct sf_r20_pointer *out);
/* Action, event 37. It may be of kind 4 when press_granted is 1. */
int sf_r20_action_encode(void *dst, size_t capacity, const struct sf_r20_limits *limits,
                         const struct sophia_sf_record *action, size_t *written);
int sf_r20_action_decode(const void *src, size_t bytes, const struct sf_r20_limits *limits,
                         struct sophia_sf_record *out);

#define SF_R20_MAX_ACTIONS 16u
#define SF_R20_ANSWERED 1
/* What the client was told, for one connection. */
struct sf_r20_pointer_state {
    uint64_t connection_epoch, content_epoch;
    uint32_t drag_axis_steps;
    uint16_t hover_granted, press_granted, drag_granted;
    uint64_t last_event, last_press;
    uint64_t received[3], acknowledged[3]; /* hover, drag, steps */
    int hovering, pressed;
    int drag; /* of the held press: 1 a value came, 2 the final one did, 3 steps came */
    struct sf_r20_place hover, press;
    /* Actions of kind 1, 2 and 4 that are neither answered nor cancelled. */
    struct sophia_sf_action held[SF_R20_MAX_ACTIONS];
    uint32_t held_count, max_held;
};
void sf_r20_pointer_start(struct sf_r20_pointer_state *state, const struct sf_r20_limits *limits);
/* Every pointer event and every Action goes through these, in journal order.
 * -1 is a record Session may not send: close the connection. The state is then
 * as before. */
int sf_r20_pointer_event(struct sf_r20_pointer_state *state, const struct sf_r20_pointer *event);
int sf_r20_pointer_action(struct sf_r20_pointer_state *state,
                          const struct sophia_sf_action *action);
/* An Action is held until it is answered or cancelled. Kind 3, a cancel, names
 * a held one in every field but the transaction and the reason, and gets no
 * ack. It returns SF_R20_ANSWERED when it crossed with the answer, and there is
 * nothing to do.
 *
 * Call this before sending an ActionAck: 1 and the action to acknowledge, or 0
 * when it is not held and no ack may be sent. */
int sf_r20_pointer_answer(struct sf_r20_pointer_state *state, uint64_t event_id,
                          struct sophia_sf_action *action);
/* 1 and a PointerAck for every record of one kind so far, or 0 when none is
 * owed. It counts as sent: keep it until it is. Call until 0. */
int sf_r20_pointer_ack(struct sf_r20_pointer_state *state, uint64_t transaction,
                       uint64_t submission, struct sf_r20_pointer *ack);
#endif
