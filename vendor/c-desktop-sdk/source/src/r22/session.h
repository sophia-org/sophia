#ifndef SOPHIA_R22_SESSION_H
#define SOPHIA_R22_SESSION_H
/* Private trial of a bar on every output, built only with OUTPUT_BAR=1.
 * Programs use ../output_bar/sophia_shell_output_bar.h.
 *
 * Open an attached bar session with sf_r22_session_hello. Any other answer than
 * the exact revision 22 welcome ends it. It submits allocation requests only,
 * through sf_r22_session_request, and lends pixels, shows them and answers input through pixels.h.
 * An event of a later slice ends it. Fetch object kind 9 with
 * sophia_ss_object as for Outputs, for every announcement: the facts generation
 * can repeat, the qid cannot. A file that breaks a rule ends the session. */
#include "../sophia_shell_session.h"

/* `extensions` is SF_R20_POINTER (TARGET_POINTER) or 0. */
struct sophia_sf_negotiate sf_r22_session_hello(uint64_t extensions);
/* NULL before the session is ready, or at another revision. */
const struct sf_r22_limits *sf_r22_session_limits(const struct sophia_ss *);
/* The last file read, or NULL. It may name other facts than the Outputs the
 * caller holds; until they agree, the caller asks for no new bar. */
const struct sf_r22_bindings *sf_r22_session_bindings(const struct sophia_ss *);
/* Both feeds and SP2D joined, for sf_r22_client_to_read and sf_r22_client_record, which
 * take NULL too. NULL before the session is ready and after its end. Either file ends the
 * session if it contradicts what is known, also one that no event announced. The session
 * reads SP2D by itself after each new bindings file. An error there ends it, and so does a
 * record of another connection, grant or channel. */
const struct sf_r22_client *sf_r22_session_client(const struct sophia_ss *);
/* May a bar be requested on this binding, or this held allocation be changed? 1 or 0. Use
 * these and not the client's own: they also say 0 while an event waits to be taken, while
 * part of one is buffered, and while SP2D is to be read. Taking events, reading files,
 * acknowledging and releasing never wait for this. */
int sf_r22_session_may_ask(const struct sophia_ss *, uint64_t binding_generation);
int sf_r22_session_may_change(const struct sophia_ss *, uint64_t allocation_id);
/* Is nothing queued, on its way, or without an acknowledged Submitted? */
int sf_r22_session_idle(const struct sophia_ss *);
/* Sends an AllocationRequest. `want` and the binding are those of sf_r22_requests_make.
 * BUSY means not now, and uses no id. A release may wait in the queue. Anything else goes
 * out at once or is BUSY, so acknowledge the last Submitted first. The answer is an
 * AllocationResult with this request id, unless the ticket ends as refused. The session
 * ends on a result that does not answer what was asked, and reads SP2D after each grant. */
int sf_r22_session_request(struct sophia_ss *, const struct sophia_sf_allocation_request *want,
                           uint64_t binding_generation, uint64_t *request_id, uint64_t *ticket);
#endif
