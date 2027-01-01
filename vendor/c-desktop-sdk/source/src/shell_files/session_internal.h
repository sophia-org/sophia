#ifndef SOPHIA_SF_SESSION_INTERNAL_H
#define SOPHIA_SF_SESSION_INTERNAL_H
#include "../sophia_shell_files_client.h"
#include "internal.h"
#include "../sophia_shell_frames.h"
#include "../sophia_shell_panel.h"
#include "../sophia_shell_launcher.h"
enum { SF_PULL_CONTROL = 0xfffe }; /* Internal journal head only. */
#ifdef SOPHIA_TARGET_POINTER
/* src/r20/panel.c. The exact offer, and the hooks of a session that made it. */
int sf_r20_pointer_offer(const struct sophia_sf_negotiate *);
int sf_r20_session_limits(struct sophia_sf_client *, size_t bytes);
int sf_r20_session_event(const struct sophia_sf_client *, const uint8_t *, size_t,
                         struct sophia_sf_record *);
int sf_r20_session_follow(struct sophia_sf_client *, size_t bytes);
int sf_r20_session_request(const struct sophia_sf_client *, const uint8_t *, size_t);
static inline int sf_session_pointer(const struct sophia_sf_client *c)
{
    return c->negotiated && c->profile == SOPHIA_SF_BAR &&
           c->welcome.selected_revision == SF_R20_REVISION &&
           c->welcome.capabilities == (SF_R20_BASE | SF_R20_POINTER | 2);
}
#endif
#ifdef SOPHIA_OUTPUT_BAR
/* src/r22/session.c. The exact offer, and the hooks of a session that made it. */
int sf_r22_bar_offer(const struct sophia_sf_negotiate *);
int sf_r22_bar_limits(struct sophia_sf_client *, size_t bytes);
int sf_r22_bar_event(const struct sophia_sf_client *, const uint8_t *, size_t,
                     struct sophia_sf_record *);
int sf_r22_bar_event_allowed(const struct sophia_sf_record *);
int sf_r22_bar_bindings(struct sophia_sf_client *, size_t bytes);
/* The decoded event at the head of the buffer, the request of an open, and a whole
 * Outputs file. A negative result ends the session. */
int sf_r22_bar_heard(struct sophia_sf_client *, const struct sophia_sf_record *);
void sf_r22_bar_opening(struct sophia_sf_client *, uint16_t kind);
int sf_r22_bar_outputs(struct sophia_sf_client *, size_t bytes);
/* A record to send, and the ticket of one whose submit was refused. Negative: it was an ack,
 * and nobody knows now what Session still waits for. */
int sf_r22_bar_candidate(const uint8_t *, size_t);
int sf_r22_bar_refused(struct sophia_sf_client *, uint64_t ticket);
/* src/r22/pixels.c: the next SP1O, its reply, and an event of a loan. NULL: no source. */
int sf_r22_pixels_drive(struct sf_r22_pixels *);
int sf_r22_pixels_owns(const struct sf_r22_pixels *, struct sophia_9p_handle);
int sf_r22_pixels_reply(struct sf_r22_pixels *, const struct sophia_9p_reply *);
int sf_r22_pixels_event(struct sf_r22_pixels *, const uint8_t *, size_t, uint64_t sequence);
/* A frame event, a grant that the client took, and a refused submit. */
int sf_r22_pixels_frame(struct sf_r22_pixels *, const struct sophia_sf_record *);
int sf_r22_pixels_input(struct sf_r22_pixels *, const uint8_t *, size_t);
void sf_r22_pixels_granted(struct sf_r22_pixels *, const struct sophia_sf_allocation_result *);
int sf_r22_pixels_refused(struct sf_r22_pixels *, uint64_t ticket);
/* Do its pictures hold a new popout, or a change of this bar? */
int sf_r22_pixels_popout(const struct sf_r22_pixels *);
int sf_r22_pixels_keeps(const struct sf_r22_pixels *, uint64_t allocation_id);
/* pixel-pull-v1: the next request, and its reply. */
int sf_r22_bar_drive(struct sophia_sf_client *);
int sf_r22_bar_reply(struct sophia_sf_client *, const struct sophia_9p_reply *);
static inline int sf_session_output_bar(const struct sophia_sf_client *c)
{
    return c->negotiated && c->profile == SOPHIA_SF_BAR &&
           c->welcome.selected_revision == SF_R22_REVISION &&
           (c->welcome.capabilities & ~SF_R20_POINTER) == (SF_R22_BASE | 2);
}
#endif
/* The exact revision 19 bar with one optional popout. */
static inline int sf_session_panel(const struct sophia_sf_client *c)
{
#ifdef SOPHIA_TARGET_POINTER
    if (sf_session_pointer(c))
        return 1;
#endif
    return c->negotiated && c->profile == SOPHIA_SF_BAR && c->welcome.selected_revision == 19 &&
           c->welcome.capabilities == SOPHIA_PANEL_WELCOME;
}
/* The exact revision 19 launcher over shared pixels. */
static inline int sf_session_launcher(const struct sophia_sf_client *c)
{
    return c->negotiated && c->profile == SOPHIA_SF_LAUNCHER && c->welcome.selected_revision == 19 &&
           c->welcome.capabilities == SOPHIA_LAUNCHER_CAPABILITIES;
}
/* c->panel belongs to the profile, so nothing else may cast it. */
static inline struct sophia_ns_pull *sf_launcher_pull(const struct sophia_sf_client *c)
{
    return sf_session_launcher(c) ? (struct sophia_ns_pull *)c->panel : NULL;
}
/* src/shell_files/panel_pull.c: discovery for a launcher's next allocation. */
int sf_panel_discover(struct sophia_panel *, const struct sophia_sf_allocation_result *);
int sf_panel_start(struct sophia_panel *, struct sophia_9p_client *, uint32_t fid, uint64_t epoch,
                   const struct sophia_sf_limits *, const struct sophia_sf_allocation_result *,
                   uint64_t channel, uint64_t topology, void *source, size_t capacity);
/* Put the loan on the session. The caller has checked the profile and arguments. */
void sf_panel_begin(struct sophia_ss *, struct sophia_ss_panel *,
                    const struct sophia_sf_allocation_result *, uint64_t topology, void *source);
/* Launcher hooks, src/native_session/launcher_pull.c. waits: the allocation of
 * a first bind is gone, so its discovery may already describe another. */
int sf_launcher_waits(const struct sophia_ss_panel *);
int sf_launcher_settled(struct sophia_ss_panel *, const struct sophia_panel_resource *active);
void sf_launcher_released(struct sophia_ss_panel *, uint64_t id, uint64_t generation);
/* The panel adapter. Every call but drive accepts NULL and then refuses what
 * only an adapter may own. 0, or INVALID, which ends the session. */
int sf_panel_control(struct sophia_ss_panel *, const uint8_t *, uint64_t sequence);
int sf_panel_event(struct sophia_ss_panel *, const struct sophia_sf_record *, const uint8_t *, size_t);
int sf_panel_reply(struct sophia_ss_panel *, const struct sophia_9p_reply *);
int sf_panel_drive(struct sophia_ss_panel *);
int sf_panel_admits(const struct sophia_ss_panel *, uint16_t kind);
/* SP1 changes the source loan only. Launcher submissions retain the r8 layout
 * and the bar's retained frames the r13 one. */
static inline uint16_t sf_submission_revision(const struct sophia_sf_client *c)
{
    if (sf_session_launcher(c))
        return 8;
    if (sf_session_panel(c))
        return SOPHIA_SFT_REVISION;
    return c->welcome.selected_revision;
}
int sf_session_frame(const struct sophia_sf_client *);
int sf_session_lean(const struct sophia_sf_client *);
int sf_frame_welcome(const struct sophia_sf_negotiate *, const struct sophia_sf_negotiated *);
int sf_api_epoch(const uint8_t *, size_t, uint64_t *);
int sf_api_profile(const uint8_t *, size_t, enum sophia_sf_profile);
/* A bar granted FocusedLabels at revision 10; no other session has them. */
int sf_session_focused_labels(const struct sophia_sf_client *);
/* A bar granted the workspace wheel at revision 10; no other session has it. */
int sf_session_workspace_wheel(const struct sophia_sf_client *);
int sf_descriptor_offer(const struct sophia_sf_negotiate *);
int sf_descriptor_welcome(const struct sophia_sf_client *, const struct sophia_sf_negotiated *);
int sf_descriptor_object_allowed(const struct sophia_sf_client *, uint16_t);
int sf_descriptor_record_allowed(const struct sophia_sf_client *, uint16_t);
int sf_session_candidate_allowed(const struct sophia_sf_client *, uint16_t);
int sf_session_event_allowed(const struct sophia_sf_client *, const struct sophia_sf_record *);
int sf_session_queue(struct sophia_sf_client *, const struct sophia_sf_record *);
int sf_session_drive(struct sophia_sf_client *);
int sf_session_attached_wire(const struct sophia_9p_client *, uint32_t root, uint16_t fids);
int sf_session_event_parse(struct sophia_sf_client *);
int sf_session_object_reply(struct sophia_sf_client *, const struct sophia_9p_reply *);
int sf_session_object_drive(struct sophia_sf_client *);
/* Shell r9 with the image adapter attached and sealed images granted. */
int sf_session_image_r9(const struct sophia_sf_client *);
int sf_session_image_kind(uint16_t kind);
/* An encoded ImageBegin candidate for this epoch, whole and canonical. */
int sf_session_image_begin_valid(const struct sophia_sf_client *, const uint8_t *, size_t);
/* Decodes one journal record with the negotiated codec and checks epoch,
 * event kind and profile; image events fill only the header. 0 or -1. */
int sf_session_event_decode(const struct sophia_sf_client *, const uint8_t *, size_t,
                            struct sophia_sf_record *);
/* One whole small file from the root: walk, open, read to EOF, clunk.
 * BUSY while another read is active. The result is 0 with *bytes, or
 * AGAIN/REMOTE with the Rlerror in *error (possibly zero), or INVALID
 * for a local size or reply failure. */
int sf_session_file_read(struct sophia_sf_client *, const char *name, void *buf, size_t cap);
int sf_session_file_result(struct sophia_sf_client *, size_t *bytes, uint32_t *error);
int sf_session_file_drive(struct sophia_sf_client *);
int sf_session_status_finish(struct sophia_sf_client *);
int sf_session_file_reply(struct sophia_sf_client *, const struct sophia_9p_reply *);
/* Shell r10 with the image adapter attached and owned rings granted. */
int sf_session_image_r10(const struct sophia_sf_client *);
/* One whole record written to owned-ring-v1 at offset 0, copied here. BUSY
 * while a write is active. The result is 0 when Rwrite took every byte,
 * AGAIN for EAGAIN, or INVALID with the errno in *error (0 for a malformed
 * reply). A failed walk or open is INVALID with its errno too. */
int sf_session_control_write(struct sophia_sf_client *, const void *, size_t);
int sf_session_control_result(struct sophia_sf_client *, uint32_t *error);
int sf_session_control_drive(struct sophia_sf_client *);
int sf_session_control_reply(struct sophia_sf_client *, const struct sophia_9p_reply *);
static inline int sf_same(struct sophia_sf_operation *op, struct sophia_9p_handle h)
{
    return op->active && op->handle.slot == h.slot && op->handle.serial == h.serial;
}
static inline int sf_started(struct sophia_sf_operation *op, int result)
{
    if (!result)
        op->active = 1;
    return result == SOPHIA_9P_BUSY ? 0 : result;
}
#endif
