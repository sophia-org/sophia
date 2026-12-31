#ifndef SOPHIA_SERVICE_SESSION_H
#define SOPHIA_SERVICE_SESSION_H
#include "sophia_9p_client.h"
#include "sophia_service_files.h"
#ifdef __cplusplus
extern "C" {
#endif
/* One host services connection, as a provider or a reader. The contract is
 * spec/sophia-service-files.md.
 *
 * The caller authenticates first, then lends the connection and drives
 * sophia_service_dispatch with its own monotonic milliseconds. The session
 * acknowledges events itself, because an event here only announces the newest
 * value. It never reconnects or repeats a candidate. */
enum sophia_service_error {
  SOPHIA_SERVICE_OK,
  /* These four leave the session unchanged. */
  SOPHIA_SERVICE_INVALID, /* The call or its values are not allowed. */
  SOPHIA_SERVICE_CLOCK,   /* The caller's clock went backward. */
  SOPHIA_SERVICE_BUSY,    /* Not yet: see sophia_service_publish_at. */
  SOPHIA_SERVICE_STALE,   /* That demand is no longer current. */
  /* The rest end it and stay in `error`. Then close the descriptor. */
  SOPHIA_SERVICE_WIRE,     /* See `wire_error`. */
  SOPHIA_SERVICE_REMOTE,   /* Session refused a request: `remote_error`. */
  SOPHIA_SERVICE_PROTOCOL, /* Session broke the contract. */
  SOPHIA_SERVICE_DEADLINE, /* Negotiation or a reply took too long. */
  SOPHIA_SERVICE_UNSUPPORTED_REVISION,
  SOPHIA_SERVICE_CLOSED
};
/* What became of the last candidate. Only ACCEPTED changed the service. */
enum sophia_service_outcome {
  SOPHIA_SERVICE_PENDING, /* None yet, or not known. */
  SOPHIA_SERVICE_ACCEPTED,
  SOPHIA_SERVICE_TOO_SOON,   /* Session was not ready for another one. */
  SOPHIA_SERVICE_STALE_DEMAND /* The demand it answered had changed. */
};
/* Where a reader's last action stands. Whatever it says, show only what the
 * next object reports, and never send the action again by yourself. */
enum sophia_service_action_status {
  SOPHIA_SERVICE_ACTION_NONE,
  SOPHIA_SERVICE_ACTION_PENDING, /* Sent, without a result yet. */
  /* Session took none of these. */
  SOPHIA_SERVICE_ACTION_BUSY,        /* Another is outstanding. A user's newer
                                      * choice may be sent. */
  SOPHIA_SERVICE_ACTION_STALE,       /* The screen is locked, or the target is
                                      * no longer what was shown. */
  SOPHIA_SERVICE_ACTION_NOT_ALLOWED, /* No action grant, or the device does not
                                      * accept that change. */
  SOPHIA_SERVICE_ACTION_ENDED        /* See the result. */
};
/* How far a reader has got with one service. */
struct sophia_service_progress {
  uint64_t announced, expected, fetched, retry_at;
  unsigned has;
};
/* What sophia_service_lend needs: the version in use and the next one. */
#define SOPHIA_SERVICE_LENT_BYTES (2u * SOPHIA_SERVICE_CONTENTS_RECORD_BYTES)
/* A lent buffer, and the version in the half that is in use. */
struct sophia_service_lent {
  unsigned char *buffer;
  unsigned half;
  struct sophia_service_contents value;
};
/* Fixed caller storage and private state. Do not move or modify it while the
 * session is in use. */
struct sophia_service_session {
  struct sophia_9p_client *wire;
  uint32_t root;
  uint16_t profile, service;
  int error, wire_error;
  uint32_t remote_error;
  uint64_t epoch, now, deadline;
  /* The file being worked on. */
  unsigned file, step, active;
  struct sophia_9p_handle tag;
  uint32_t fid, iounit, submit;
  unsigned char buffer[SOPHIA_SERVICE_RECORD_BYTES + 1];
  size_t length, written;
  uint64_t submission, receipt, answering, due, retry_at;
  /* The event read. */
  uint32_t events, events_iounit;
  unsigned events_active;
  struct sophia_9p_handle events_tag;
  uint64_t offset, observed;
  unsigned char journal[SOPHIA_SERVICE_RECORD_BYTES];
  size_t journal_length;
  /* The acknowledgement. */
  uint32_t ack;
  unsigned ack_active;
  struct sophia_9p_handle ack_tag;
  uint64_t ack_due, acking, acknowledged;
  /* What the caller can ask for. */
  unsigned negotiated, ready, demand_active;
  uint64_t demand, interval_end;
  struct sophia_service_progress progress[8]; /* In the order of the ids. */
  enum sophia_service_outcome outcome;
  struct sophia_service_facts system;
  struct sophia_service_battery_facts battery;
  struct sophia_service_volume_facts volume;
  uint64_t volume_target;
  struct sophia_service_network_facts network;
  struct sophia_service_choices session, power;
  uint64_t session_target, power_target;
  struct sophia_service_lent lent[2]; /* Theme, then settings. */
  unsigned revision, sending;
  /* A reader's last action. */
  uint64_t action;
  enum sophia_service_action_status action_status;
  unsigned action_result;
  /* What a provider must perform, or zero. */
  uint64_t perform_id;
  struct sophia_service_action perform;
  uint16_t perform_power;
};
/* Borrows an authenticated connection whose only fid is `root`, with room for
 * three requests and five fids. Session fixed `profile` and a provider's
 * `service` before launch: naming another one fails. A reader's `service` is
 * zero. `deadline` covers discovery and negotiation. Session
 * itself allows ten seconds from launch. */
int sophia_service_init(struct sophia_service_session *,
                        struct sophia_9p_client *, uint32_t root,
                        uint16_t profile, uint16_t service, uint64_t now,
                        uint64_t deadline);
/* Does the I/O that is ready, within one byte budget and 32 replies. It never
 * waits. Poll the wire's descriptor for input, and for output while
 * sophia_service_wants_write. */
int sophia_service_dispatch(struct sophia_service_session *, uint64_t now,
                            size_t budget);
/* Negotiated, and still connected. */
int sophia_service_ready(const struct sophia_service_session *);
int sophia_service_wants_write(const struct sophia_service_session *);
/* The queries below return one and fill the output when there is a value, and
 * otherwise return zero and leave it unchanged. None reports a value after the
 * session ends. */

/* When to dispatch even if the socket stays quiet. */
int sophia_service_next_wake(const struct sophia_service_session *,
                             uint64_t *);
/* A provider's newest demand. Sample only while it is active, and discard
 * earlier readings on every new generation. */
int sophia_service_demand(const struct sophia_service_session *,
                          uint64_t *generation, int *active);
/* The earliest time a publish can succeed. No value while there is no active
 * demand or the last candidate is unfinished. */
int sophia_service_publish_at(const struct sophia_service_session *,
                              uint64_t *);
/* A reader's current `system` value. None until the first one arrives, during a
 * lock that hid it and after the session ends. Show nothing then, and show
 * facts only for SOPHIA_SERVICE_AVAILABLE. */
int sophia_service_system(const struct sophia_service_session *,
                          uint64_t *generation, struct sophia_service_facts *);
/* The same for `battery`. There is never one if Session selected revision 1. */
int sophia_service_battery(const struct sophia_service_session *,
                           uint64_t *generation,
                           struct sophia_service_battery_facts *);
/* The same for `volume`, from revision 3. An action must name `target`. */
int sophia_service_volume(const struct sophia_service_session *,
                          uint64_t *generation, uint64_t *target,
                          struct sophia_service_volume_facts *);
/* The same for `network`, from revision 4. */
int sophia_service_network(const struct sophia_service_session *,
                           uint64_t *generation,
                           struct sophia_service_network_facts *);

/* What `session` could start now, from revision 5. An action must name
 * `target`. Offer nothing without a value, and nothing whose bit is clear. */
int sophia_service_session_choices(const struct sophia_service_session *,
                                   uint64_t *generation, uint64_t *target,
                                   struct sophia_service_choices *);
/* The same for `power`. */
int sophia_service_power_choices(const struct sophia_service_session *,
                                 uint64_t *generation, uint64_t *target,
                                 struct sophia_service_choices *);

/* Lends a reader the storage for `theme` or `settings`, from revision 6.
 * Without it the session never reads that service. Call this once for each, at
 * any time after sophia_service_init. The buffer has at least
 * SOPHIA_SERVICE_LENT_BYTES, and the session uses it until it is closed. */
int sophia_service_lend(struct sophia_service_session *, uint16_t service,
                        unsigned char *buffer, size_t size);
/* The newest whole version of `theme` or `settings`. The bytes are in the lent
 * buffer and stay valid until the next dispatch. A lock does not hide a value,
 * and one stays while a newer one is read. A client that cannot use a version
 * keeps the last one that it could use. */
int sophia_service_contents(const struct sophia_service_session *,
                            uint16_t service, uint64_t *generation,
                            struct sophia_service_contents *);

/* Sends one `system` candidate for the demand it was sampled under. An error
 * leaves the session usable unless `error` is set. A candidate is never
 * repeated: if the connection is lost, sign in again and sample afresh. */
int sophia_service_publish(struct sophia_service_session *, uint64_t demand,
                           const struct sophia_service_facts *, uint64_t now);
/* The same for a provider of `battery`. */
int sophia_service_publish_battery(struct sophia_service_session *,
                                   uint64_t demand,
                                   const struct sophia_service_battery_facts *,
                                   uint64_t now);
/* The same for a provider of `volume`. Its interval is shorter, so that a slider
 * can follow. */
int sophia_service_publish_volume(struct sophia_service_session *,
                                  uint64_t demand,
                                  const struct sophia_service_volume_facts *,
                                  uint64_t now);
/* The same for a provider of `network`. */
int sophia_service_publish_network(struct sophia_service_session *,
                                   uint64_t demand,
                                   const struct sophia_service_network_facts *,
                                   uint64_t now);
/* The same for a provider of `power`. Set a bit only if the host would allow the
 * action now without a password. */
int sophia_service_publish_power(struct sophia_service_session *,
                                 uint64_t demand,
                                 const struct sophia_service_choices *,
                                 uint64_t now);
/* The action a provider must perform and then answer. Session waits two seconds
 * for the answer. Check that the device still exists. */
int sophia_service_perform(const struct sophia_service_session *, uint64_t *id,
                           struct sophia_service_action *);
/* The same for a provider of `power`, with an enum sophia_service_power_action.
 * Session has already asked the person. */
int sophia_service_perform_power(const struct sophia_service_session *,
                                 uint64_t *id, unsigned *action);
/* Reports how that action ended, as an enum sophia_service_result. On BUSY,
 * finish the current candidate first: do not perform the action again. */
int sophia_service_answer(struct sophia_service_session *, uint64_t id,
                          unsigned result, uint64_t now);
/* Sends one action on `volume`. `target` is that of the object that the user was
 * looking at. It is never repeated: if the connection is lost, show the state
 * that the next one reports, and let the user decide. */
int sophia_service_act(struct sophia_service_session *, uint64_t target,
                       const struct sophia_service_action *, uint64_t now);
/* Starts an enum sophia_service_session_action. Session asks the person before a
 * log out, so do not ask as well. The result can take more than half a minute.
 * One action of any service is outstanding on a connection. */
int sophia_service_act_session(struct sophia_service_session *,
                               uint64_t target, unsigned action, uint64_t now);
/* The same for `power`. Session asks before both. */
int sophia_service_act_power(struct sophia_service_session *, uint64_t target,
                             unsigned action, uint64_t now);
/* Where the last action stands. Fills `result` when it has ended. None after the
 * session ends, when an unfinished action has no known result. */
enum sophia_service_action_status
sophia_service_action_status(const struct sophia_service_session *,
                             unsigned *result);
enum sophia_service_outcome
sophia_service_outcome(const struct sophia_service_session *);
/* Stops all use of the borrowed connection. The caller closes it. */
void sophia_service_close(struct sophia_service_session *);
#ifdef __cplusplus
}
#endif
#endif
