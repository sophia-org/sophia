#ifndef SOPHIA_R22_SESSION_H
#define SOPHIA_R22_SESSION_H
/* Private trial of reading output-bindings, built only with OUTPUT_BAR=1. No
 * Sophia host offers draft shell revision 22 yet.
 *
 * Open an attached bar session with sf_r22_session_hello. Any other answer than
 * the exact revision 22 welcome ends it. The session only reads: it accepts no
 * submission, and ends on an event of a later slice. Fetch object kind 9 with
 * sophia_ss_object as for Outputs, for every announcement: the facts generation
 * can repeat, the qid cannot. A file that breaks a rule ends the session. */
#include "../sophia_shell_session.h"

struct sophia_sf_negotiate sf_r22_session_hello(void);
/* NULL before the session is ready, or at another revision. */
const struct sf_r22_limits *sf_r22_session_limits(const struct sophia_ss *);
/* The last file read, or NULL. It may name other facts than the Outputs the
 * caller holds; until they agree, the caller asks for no new bar. */
const struct sf_r22_bindings *sf_r22_session_bindings(const struct sophia_ss *);
/* Both feeds joined, for sf_r22_client_to_read and sf_r22_client_may_ask, which take NULL
 * too. NULL before the session is ready and after its end. An announcement counts once it
 * is decoded, so take every waiting event before asking. Either file ends the session if
 * it contradicts what is known, also one that no event announced. The pixel channel is not
 * known here, so nothing may be offered and no SP2D record can be judged. */
const struct sf_r22_client *sf_r22_session_client(const struct sophia_ss *);
#endif
