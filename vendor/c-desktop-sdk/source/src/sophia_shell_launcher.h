#ifndef SOPHIA_SHELL_LAUNCHER_H
#define SOPHIA_SHELL_LAUNCHER_H
/* The native launcher over shared pixels, shell revision 19, Linux x86-64 only.
 * The contract is spec/sophia-shell-pull-v1.md, "Reopening a launcher".
 *
 * Open the session with sophia_ss_open_attached, profile SOPHIA_SF_LAUNCHER and
 * the sophia_launcher_hello offer. Map the inherited source once with
 * sophia_panel_source_map and check Session with sophia_session_pins_open, both
 * in sophia_shell_panel.h. Then use sophia_ns as at the other revisions. Only
 * the way a picture reaches Session differs: it is drawn in the shared source.
 *
 * Objects are fetched one at a time. When two are announced together, the
 * second sophia_ss_object returns BUSY: keep that notice and try it again. The
 * calls below need the announced output facts to be installed first. */
#include "sophia_shell_native_session.h"
#include "sophia_shell_panel.h"

#define SOPHIA_LAUNCHER_CAPABILITIES UINT64_C(0x100009a0)
/* Picture ids that one connection can use, at most. Session may grant fewer. */
#define SOPHIA_LAUNCHER_IDS 16u
/* From rebind only. The output, its scale or its topology is not the one of the
 * first bind. Nothing was sent, and the source cannot be used there. Exit: it
 * needs a fresh protected launch. */
enum { SOPHIA_LAUNCHER_PLACE_CHANGED = -16 };

/* Private. Keep it, the ns and the source in place until the session has ended.
 * shortcut: this holds the bar's picture table, about 190 KiB for 16 ids. Give
 * the loan its own table size if launcher memory ever matters. */
struct sophia_ns_pull {
    struct sophia_ss_panel loan;
    struct sophia_ns *ns;
};

/* Use this exact offer. A welcome that differs in any way ends the session. */
struct sophia_sf_negotiate sophia_launcher_hello(void);

/* Calls return 0 or a sophia_9p_result. INVALID is a local refusal and changes
 * nothing, as does BUSY: try again after dispatch. After the session ends they
 * return its final status and nothing is reusable. A malformed or unexpected
 * loan record, status or discovery ends the session.
 *
 * Once, with the first granted allocation. Opens pixel-pull-v1 and checks
 * discovery during dispatch; wait for ready. bytes is SOPHIA_PANEL_BYTES. */
int sophia_ns_pull_bind(struct sophia_ns *, struct sophia_ns_pull *, void *source, size_t bytes);
/* For each later allocation: a new opening, or a new size in this one. Never
 * waits. BUSY while the last loan or discovery is still open. Refused while
 * drawing (abort first) and for an allocation that is already bound. The open
 * file, the source, the offer numbers and the picture generations continue. */
int sophia_ns_pull_rebind(struct sophia_ns *);
/* 1 when the source is free to fill for the current allocation: discovery is
 * checked and the last loan, if any, has its status, its return and its
 * complete write reply, in any order. An accepted picture can be presented from
 * that moment. A cancelled one cannot and must be drawn again. */
int sophia_ns_pull_ready(const struct sophia_ns *);
/* Lend the source for exactly one whole picture of the current allocation,
 * premultiplied BGRA with no padding, or NULL. Write only until abort or offer. */
uint8_t *sophia_ns_pull_fill(struct sophia_ns *, size_t bytes);
void sophia_ns_pull_abort(struct sophia_ns *);
/* Hand the picture to Session. A new id is higher than every earlier one and
 * starts at generation 1. Each reuse adds exactly 1, also after a cancel and in
 * a later opening. An id is free again after ResourceReleased. Refused once the
 * opening has closed; the drawing is then still yours to abort. */
int sophia_ns_pull_offer(struct sophia_ns *, uint64_t id, uint64_t generation);
#endif
