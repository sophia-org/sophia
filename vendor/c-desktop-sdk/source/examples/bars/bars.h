/* One bar on every output, with one popout, for the fixed trial of draft shell revision 22.
 * It draws only after a grant or an input. Time matters to one thing: taking a popout away
 * is tried again 1000 ms after Session has cancelled it.
 *
 * The left half of a bar repaints that bar in the next of four tones. The right half opens a
 * popout below it, and a press outside closes that. Four lines on standard error tell what
 * happened: "r22 ready OUTPUT BINDING SOURCE", "r22 action OUTPUT TARGET",
 * "r22 dismiss OUTPUT" and "r22 popout OUTPUT". */
#ifndef SOPHIA_EXAMPLE_BARS_H
#define SOPHIA_EXAMPLE_BARS_H
#include "sophia_shell_output_bar.h"

enum { BARS_HEIGHT = 24, BARS_POPOUT_WIDTH = 200, BARS_POPOUT_HEIGHT = 120 };

struct bars_bar {
    uint64_t binding, output;
    uint64_t request;   /* the unanswered request for the bar, or 0 */
    uint32_t reserve, tone, repaints;
    uint8_t painted, ready, with_popout; /* with_popout: the scene in flight shows it */
    uint64_t filling;     /* the allocation that `filled` is for */
    uint8_t filled, lent; /* the role whose picture is painted, and then lent */
    uint8_t owed; /* Session cancelled the frame with the newest picture: a click shows it */
    /* When to try again to take the popout away, or 0. Until then this bar commits and opens
     * nothing. One click can bring it forward, but not twice in a row. */
    uint64_t retry_at;
    uint8_t hurried, patient;
    uint8_t cancelled;    /* loans of this bar that Session cancelled since the last picture */
};
struct bars {
    struct sophia_ss *session;
    struct sophia_ob *px;
    struct bars_bar bar[SOPHIA_OB_MAX_SOURCES]; /* by source */
    struct {
        uint64_t allocation, request;
        uint64_t binding; /* that it was asked for on: its source may have another by now */
        uint8_t painted, closing, ended, told;
    } popout;
    uint32_t wish; /* the source whose bar wants the next popout, or 0 */
    uint64_t tickets[SOPHIA_SS_SLOTS];
    unsigned ticket_count;
    struct {
        uint64_t generation, qid;
        int due;
    } objects[SOPHIA_SF_OBJECT_KINDS + 1];
    uint64_t now_ms; /* set before each step, and never smaller */
    int fetching, granted; /* granted: ever, on this connection */
};

/* The whole picture of a bar in this tone, or of a popout, for a source from 1 to 3: rows of
 * width times B, G, R, 255. */
void bars_paint(uint8_t *pixels, uint32_t source, int popout, uint32_t tone, uint32_t width,
                uint32_t height);
/* Once, on a ready session. Returns 0 or -1. */
int bars_start(struct bars *, struct sophia_ss *, uint8_t *const *sources, uint32_t count);
/* Takes every event, fetches what was announced and takes every step that can be taken now.
 * Returns 0, or -1 after a message. */
int bars_step(struct bars *);
/* Milliseconds from now_ms until the next step that no event brings, or -1. */
int bars_timeout(const struct bars *);
#endif
