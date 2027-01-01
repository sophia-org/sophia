#ifndef SOPHIA_SHELL_OUTPUT_BAR_H
#define SOPHIA_SHELL_OUTPUT_BAR_H
/* Experimental: a bar on every output and one popout, at draft shell revision 22. Only an
 * install made with OUTPUT_BAR=1 has this header. It can change or go without notice, and an
 * ordinary Session refuses the revision.
 *
 * Use it with the ordinary session of sophia_shell_session.h:
 *
 * 1. Map the sources. Sign in with sophia_launch_auth.h as shell and bar.
 * 2. sophia_ss_open_attached with profile SOPHIA_SF_BAR, the offer of sophia_ob_hello and an
 *    object_storage of at least 1024 bytes. Poll, dispatch and close it as always.
 * 3. Once it is Ready, sophia_ob_attach, before taking the first event.
 * 4. In each pass: take every event, fetch what ObjectPublished announced, do what is possible
 *    now, then sophia_ss_ack. Object kind SOPHIA_OB_BINDINGS is fetched like the others, and
 *    sophia_ob_get_binding has its rows. Kinds go up to SOPHIA_SF_OBJECT_KINDS.
 *
 * Nothing here blocks, reads a clock, tries again or decides what to show. The one exception:
 * a commit retires the picture that it replaces. A fault of Session ends the session.
 * In the frame events, facts_generation is the binding generation.
 *
 * Results are those of sophia_9p_client.h. 0 is done. BUSY is not now: dispatch and call again.
 * A call with a `ticket` gives one for sophia_ss_outcome, when it returns 0. */
#include <poll.h>
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
#include "sophia_shell_session.h"

enum { SOPHIA_OB_MAX_SOURCES = 3, SOPHIA_OB_SOURCE_BYTES = 4194304, SOPHIA_OB_BINDINGS = 9 };
enum { SOPHIA_OB_BAR = 1, SOPHIA_OB_POPOUT = 2 }; /* role */

/* With `pointer`, TARGET_POINTER is asked for too: hover, press, drag and steps. */
struct sophia_sf_negotiate sophia_ob_hello(int pointer);

/* SOPHIA_PIXEL_SOURCE_FDS: one to three numbers with single commas. Returns how many, or -1. */
int sophia_ob_sources_parse(const char *list, int fds[SOPHIA_OB_MAX_SOURCES]);
/* Maps every source or none. Returns 0 or -1. The caller closes the descriptors. */
int sophia_ob_sources_map(const int *fds, int count, uint8_t *maps[SOPHIA_OB_MAX_SOURCES]);
void sophia_ob_sources_unmap(uint8_t *maps[SOPHIA_OB_MAX_SOURCES]);

/* What Limits grants beyond sophia_ss_limits. The last five are 0 without TARGET_POINTER. */
struct sophia_ob_limits {
    uint16_t max_sources; /* the most bars, and the number of sources */
    uint16_t hover, press, drag;
    uint32_t drag_axis_steps, drag_max_rate_millihz;
};
int sophia_ob_get_limits(const struct sophia_ss *, struct sophia_ob_limits *out); /* 1, or 0 */

struct sophia_ob; /* lives in the caller's storage, and as long as the session */
size_t sophia_ob_storage_bytes(void);
/* `storage` is aligned as by malloc, and stays with the session until that is closed. The
 * sources stay mapped as long. Another number of them than Session grants ends the session. */
int sophia_ob_attach(struct sophia_ob **, struct sophia_ss *, uint8_t *const *sources,
                     uint32_t count, void *storage, size_t bytes);

/* What is known now. Each returns 1 and fills `out`, or 0 if there is none. After the end of
 * the session there is none of anything. */

enum { SOPHIA_OB_BOUND = 1, SOPHIA_OB_RETIRING = 2, SOPHIA_OB_NONE = 3 };
struct sophia_ob_binding {
    uint64_t output_id, output_generation;
    uint64_t binding_generation; /* 0 in state NONE. Never used again. */
    uint32_t source;             /* 1 to 3, or 0 in state NONE */
    uint16_t state, reason;
};
/* Row `index` of the last bindings that were read. */
int sophia_ob_get_binding(const struct sophia_ob *, uint32_t index, struct sophia_ob_binding *out);
/* Are Outputs and the bindings both read, of the same facts and the newest announced? Only
 * then does a Bound row say that the binding still is. Returns 1 or 0. */
int sophia_ob_current(const struct sophia_ob *);

/* The last Outputs that were read, or NULL. Borrowed until the next dispatch. */
const struct sophia_sf_outputs *sophia_ob_outputs(const struct sophia_ob *);

struct sophia_ob_target {
    uint64_t allocation_id, allocation_generation, binding_generation;
    uint64_t output_id, output_generation;
    uint32_t width, height; /* of the picture, in pixels */
    uint32_t role;
};
/* The allocation that is held for this role on this binding. */
int sophia_ob_held(const struct sophia_ob *, uint64_t binding_generation, uint32_t role,
                   struct sophia_ob_target *out);
/* How many targets Session's pixel file showed when it was last read, or -1 before that. */
int sophia_ob_pixel_targets(const struct sophia_ob *);

struct sophia_ob_name {
    uint64_t id, generation; /* 0: nothing */
};
struct sophia_ob_picture {
    struct sophia_ob_name name;
    uint64_t allocation_id, allocation_generation, binding_generation;
    uint32_t source, role;
    int retiring;
};
/* The newest picture that Session has accepted for this held allocation as it is now. */
int sophia_ob_newest(const struct sophia_ob *, uint64_t allocation_id,
                     struct sophia_ob_picture *out);
/* Every picture that Session still has: call with `after` 0, then with the last name.id. */
int sophia_ob_next_picture(const struct sophia_ob *, uint64_t after,
                           struct sophia_ob_picture *out);

struct sophia_ob_loan {
    struct sophia_ob_name name; /* ResourceStatus names it too */
    uint64_t allocation_id;
    uint32_t role;
    int open; /* Session may still read the source */
};
/* The last loan of this source, open or not. */
int sophia_ob_get_loan(const struct sophia_ob *, uint32_t source, struct sophia_ob_loan *out);
/* Why Session refused the last offer: 116 ESTALE, 22 EINVAL, 11 EAGAIN, or 0. No event tells
 * of it. That loan is no longer open. */
uint32_t sophia_ob_offer_error(const struct sophia_ob *);

struct sophia_ob_stream {
    uint64_t stream_id, binding_generation;
    uint64_t presentation_epoch; /* of the last frame on the screen. A popout names it. */
    /* On the screen, and in a frame on its way: the bar, then the popout. */
    struct sophia_ob_name shown[2], next[2];
    uint32_t credit;
    int open, closed; /* neither: it is opening or draining */
};
/* The frame stream of this binding. What is shown goes on from one stream to the next. */
int sophia_ob_get_stream(const struct sophia_ob *, uint64_t binding_generation,
                     struct sophia_ob_stream *out);

/* Allocations. */

/* May a bar be asked for on this binding now? Returns 1 or 0. */
int sophia_ob_may_ask(const struct sophia_ob *, uint64_t binding_generation);
/* Of `want`, give transaction, operation (1 create, 2 change, 3 release), role, edge, margins
 * and desired size. A new bar names binding_generation, a new popout parent_id,
 * parent_presentation_epoch and its anchor, and a change or a release prior_id. The rest is
 * filled in. An AllocationResult with this request id answers, unless the ticket is refused. */
int sophia_ob_request(struct sophia_ob *, const struct sophia_sf_allocation_request *want,
                      uint64_t binding_generation, uint64_t *request_id, uint64_t *ticket);
/* Is a popout's picture still with Session? Then release none and ask for none. */
int sophia_ob_popout_busy(const struct sophia_ob *);

/* Pixels. Each source is lent, painted and offered on its own. */

/* The source to paint the whole picture of this allocation in: rows of width * 4 bytes, each
 * pixel B, G, R, A with the colours premultiplied by A. An opaque pixel has A 255. NULL: not
 * now. A popout uses the source of its bar. */
uint8_t *sophia_ob_fill(struct sophia_ob *, uint64_t allocation_id);
void sophia_ob_abort(struct sophia_ob *, uint64_t allocation_id);
/* Lends what was painted. Leave the source alone until fill gives it again. ResourceStatus
 * tells how it went. BUSY keeps the painting. AGAIN drops it: the allocation has changed. */
int sophia_ob_offer(struct sophia_ob *, uint64_t allocation_id);
/* A picture that is neither shown nor in a frame, and will not be. ResourceReleased follows. */
int sophia_ob_retire(struct sophia_ob *, uint64_t resource_id, uint64_t *ticket);

/* Frames. */

/* Session closes an idle stream, so open one when there is something to show. */
int sophia_ob_open(struct sophia_ob *, uint64_t binding_generation, uint64_t *ticket);
int sophia_ob_close(struct sophia_ob *, uint64_t binding_generation, uint64_t *ticket);
enum sophia_ob_change {
    SOPHIA_OB_SAME,        /* other targets only */
    SOPHIA_OB_SHOW_BAR,    /* the newest picture of the bar */
    SOPHIA_OB_SHOW_POPOUT, /* the newest one of its popout */
    SOPHIA_OB_HIDE_POPOUT
};
enum { /* flags of an area, each only if Limits grants it */
    SOPHIA_OB_HOVER = 1,
    SOPHIA_OB_PRESS = 2,
    SOPHIA_OB_STEPS_VERTICAL = 4,
    SOPHIA_OB_STEPS_HORIZONTAL = 8,
    SOPHIA_OB_DRAG_X = 16,
    SOPHIA_OB_DRAG_Y = 32
};
struct sophia_ob_area {
    struct sophia_sf_content_target target; /* surface 0 is the bar, and 1 the popout */
    uint32_t flags;
};
struct sophia_ob_scene {
    uint64_t binding_generation;
    enum sophia_ob_change change;
    uint32_t reservation_extent; /* of the bar, at most what was granted */
    const struct sophia_ob_area *areas;
    size_t area_count;
};
/* The first frame of a binding shows its bar alone. CandidateOutcome tells how it went. */
int sophia_ob_commit(struct sophia_ob *, const struct sophia_ob_scene *, uint64_t *ticket);
/* The candidate generation of the last commit on any binding, or 0. Actions, pointer records
 * and CandidateOutcome name it. */
uint64_t sophia_ob_last_candidate(const struct sophia_ob *);

/* Input. An Action comes whole from sophia_ss_event. Answers one of kind 1, 2 or 4 by its event_id. AGAIN: there is nothing to answer,
 * or Session has cancelled it. */
int sophia_ob_answer(struct sophia_ob *, uint64_t event_id, int consumed, uint64_t *ticket);
/* After an Action of kind 1 on an indicator was answered as consumed, asks for what the
 * indicator does, for example to show a workspace. The target must have had the indicator as
 * target_id and its action as action_id. `snapshot_generation` is that of the Indicators that
 * were read. Once for each Action. AGAIN: no such Action is left of the last 16. The event
 * SOPHIA_SF_INDICATOR_ACTIVATION_OUTCOME answers, and says stale if the Action is too old. */
int sophia_ob_activate(struct sophia_ob *, uint64_t event_id, uint64_t snapshot_generation,
                       uint64_t *ticket);

enum { /* kind, as in the header of the event */
    SOPHIA_OB_EVENT_HOVER = 60,
    SOPHIA_OB_EVENT_PRESS = 61,
    SOPHIA_OB_EVENT_PRESS_END = 62,
    SOPHIA_OB_EVENT_DRAG = 63,
    SOPHIA_OB_EVENT_STEPS = 64
};
struct sophia_ob_pointer { /* 0 in what the kind does not have */
    uint16_t kind;
    uint16_t over;            /* HOVER: 1 over the target, 0 over none */
    uint16_t outcome, reason; /* PRESS_END: 1 released inside, 2 outside, 3 cancelled */
    uint16_t final;           /* DRAG: the last value */
    int16_t vertical, horizontal; /* STEPS: positive is down or right */
    uint32_t x, y;                /* DRAG: from 0 to drag_axis_steps */
    uint64_t event_id, press_id;
    uint64_t output_id, allocation_id, allocation_generation;
    uint64_t candidate_generation, presentation_epoch;
    uint64_t target_id, target_generation, action_id; /* HOVER, PRESS and STEPS */
};
/* The event that sophia_ss_event gives now, if it is one of these. Returns 1 or 0. */
int sophia_ob_get_pointer(const struct sophia_ob *, struct sophia_ob_pointer *out);
/* Acknowledges every pointer record of one kind so far. Call until AGAIN. */
int sophia_ob_ack(struct sophia_ob *, uint64_t *ticket);
#ifdef __cplusplus
}
#endif
#endif
