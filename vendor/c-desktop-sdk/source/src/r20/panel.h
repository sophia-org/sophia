#ifndef SOPHIA_R20_PANEL_H
#define SOPHIA_R20_PANEL_H
/* Private trial of TARGET_POINTER on the panel session, built only with
 * TARGET_POINTER=1. No Sophia host offers draft shell revision 20 yet.
 *
 * Use the panel as in sophia_shell_panel.h, with these differences. Open the
 * session with sf_r20_panel_hello. A host that answers with anything but the
 * exact revision 20 welcome ends the session: nothing falls back to revision
 * 19. Every pointer record and Action has been checked in journal order before
 * sophia_ss_event returns it. */
#include "../sophia_shell_panel.h"
#include "../shell_files/r20.h"

struct sophia_sf_negotiate sf_r20_panel_hello(void);
/* NULL before the session is ready, or without TARGET_POINTER. */
const struct sf_r20_limits *sf_r20_panel_limits(const struct sophia_ss *);
/* What the client was told, through the current event. */
const struct sf_r20_pointer_state *sf_r20_panel_state(const struct sophia_ss *);
/* The current event if its kind is 60 to 64, else NULL. sophia_ss_event gives
 * only the header of these. */
const struct sf_r20_pointer *sf_r20_panel_pointer(const struct sophia_ss *);

/* These return 0 or a sophia_9p_result. BUSY and ARGUMENT change nothing. */
/* One scene with up to 128 targets and their flags. The commit holds no targets
 * of its own. sophia_ss_panel_commit still sends up to 64 without flags. */
int sf_r20_panel_commit(struct sophia_ss_panel *, const struct sophia_sft_commit *,
                        const struct sf_r20_target *, size_t count, uint64_t *ticket);
/* A PointerAck for every record of one kind so far. AGAIN when none is owed. */
int sf_r20_panel_ack(struct sophia_ss *, uint64_t transaction, uint64_t *ticket);
/* The ActionAck of a held action. AGAIN when it is not held: it was cancelled
 * or answered. sophia_ss_submit refuses an ActionAck on this session. */
int sf_r20_panel_answer(struct sophia_ss *, uint64_t transaction, uint64_t event_id,
                        uint16_t disposition, uint64_t *ticket);
#endif
