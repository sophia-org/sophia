#ifndef SOPHIA_SHELL_FILES_CLIENT_H
#define SOPHIA_SHELL_FILES_CLIENT_H
#include "sophia_9p_client.h"
#include "sophia_shell_files.h"

/* The caller explicitly chooses this native file backend and supplies the
 * admitted fd through wire. No discovery, protocol sniffing or fallback.
 * The descriptor profile follows spec/sophia-shell-descriptors.md. */
enum sophia_sf_profile { SOPHIA_SF_BAR, SOPHIA_SF_LAUNCHER, SOPHIA_SF_DOCK,
                         SOPHIA_SF_DESCRIPTOR, SOPHIA_SF_EDGE };
/* Progress of the most recent submission. STAGED: its Tsubmit is not queued or
 * outstanding (transaction writes, or deferred after EAGAIN, which transferred
 * nothing). ISSUED: a Tsubmit is queued, outstanding or accepted without an
 * observed Submitted. CUSTODIED: Submitted observed. REFUSED: after
 * negotiation, any valid Rlerror on submit other than EAGAIN (11), EALREADY
 * (114) or ESTALE (116), unknown errno values included; submit_error holds the
 * errno with no further meaning attached. Nothing was journaled. */
enum sophia_sf_submission {
    SOPHIA_SF_SUBMISSION_NONE,
    SOPHIA_SF_SUBMISSION_STAGED,
    SOPHIA_SF_SUBMISSION_ISSUED,
    SOPHIA_SF_SUBMISSION_CUSTODIED,
    SOPHIA_SF_SUBMISSION_REFUSED
};
struct sophia_sf_operation {
    struct sophia_9p_handle handle;
    uint8_t active;
};
struct sophia_sf_buffers {
    void *objects;
    size_t object_capacity;
    void *transaction;
    size_t transaction_capacity;
};
/* The server's one-line view of this connection when status was opened.
 * available == 0: the server has no status file. The counts are occupancy
 * (unacknowledged events readable by this connection), not remaining credit. */
struct sophia_sf_status {
    uint64_t epoch, selected_capabilities;
    uint32_t journal_records, journal_bytes;
    uint8_t available;
};
#ifdef SOPHIA_TARGET_POINTER
#include "shell_files/r20.h"
#endif
#ifdef SOPHIA_OUTPUT_BAR
#include "r22/requests.h"
struct sf_r22_pixels;
#define SOPHIA_SF_OBJECT_KINDS SF_R22_OUTPUT_BINDINGS
#else
#define SOPHIA_SF_OBJECT_KINDS SOPHIA_SF_FOCUSED_LABELS
#endif
struct sophia_ss_panel;
struct sophia_sf_client {
    struct sophia_ss_image *control_image;
    /* The one loan of shared pixels. Set only by sophia_ss_panel_bind for a bar
     * or sophia_ns_pull_bind for a launcher, where it starts a sophia_ns_pull. */
    struct sophia_ss_panel *panel;
    struct sophia_9p_client *wire;
    uint64_t epoch, next_submission, sequence, consumed_sequence, acked_sequence;
    uint64_t event_offset, ack_pending, object_generation, object_qid;
    /* Retained custody blocks the next transaction open until this is acked. */
    uint64_t submitted_sequence;
    /* Lean (bit 20): the ACK the in-flight complete commit carries in its
     * header word, and the bound a caller sets before queueing one (0: the
     * consumed sequence). sophia_ss sets the bound from its own ACK limit. */
    uint64_t fold_sequence, fold_limit;
    struct sophia_sf_negotiate offer;
    struct sophia_sf_negotiated welcome;
    enum sophia_sf_profile profile;
    uint8_t *object_storage;
    size_t object_capacity;
    uint8_t *tx_storage;
    size_t tx_capacity;
    struct sophia_sf_limits limits;
    uint32_t root, fids[4], object_fid, api_fid, api_iounit;
    uint32_t iounit[4], object_iounit;
    uint16_t object_kind;
    int terminal, object_status;
    uint8_t bootstrap, negotiated, have_limits, event_ready, object_ready;
    uint8_t bootstrap_custody_consumed, welcome_consumed;
    /* 0: discovery pending, 1: reusable writer, 2: legacy ENOENT fallback. */
    uint8_t transaction_mode;
    /* Optional r13 complete-write node: 0 unprobed, 1 available, 2 absent. */
    uint8_t frame_submit_mode, combined_submit;
    uint32_t frame_submit_fid, frame_submit_iounit;
    uint8_t submit_stage, submitted, submit_replied, object_stage, refused;
    /* stale: ESTALE answered transaction, events, submit or ack (not object).
     * object_probe: the exact object was read; the next read must be EOF. */
    uint8_t submit_wait, submit_sent, stale, object_probe;
    /* Final record and submit have separate tags and may answer in either order. */
    uint8_t submit_pair, pair_record_done, pair_record_ok, pair_submit_done, pair_failed;
    uint8_t pair_reply_type, pair_record_type, submit_accepted;
    uint32_t pair_record_error;
    uint32_t pair_reply_count, pair_reply_error;
    uint32_t submit_error;
    size_t tx_size, tx_offset, event_used, object_used, api_used;
    uint32_t remote_error;
    struct sophia_sf_record event, object;
    struct sophia_sf_operation boot_op, event_op, submit_op, ack_op, object_op;
    struct sophia_sf_operation paired_submit_op;
    uint8_t tx[8192], event_bytes[1024], object_bytes[1024];
    /* Set only by an attached shell image adapter (sophia_shell_image.h):
     * shell r9 events and the ImageBegin candidate, and one whole-file read
     * of an image discovery file at a time into adapter storage. */
    uint8_t image_mode, file_stage, file_ready, file_probe;
    /* The read was refused at walk, before any fid existed. */
    uint8_t file_walk_refused;
    int file_status;
    uint32_t file_fid, file_iounit, file_error;
    const char *file_name;
    uint8_t *file_buf;
    size_t file_cap, file_used;
    struct sophia_sf_operation file_op;
    /* Shell r10 owned-ring control file: one write at a time through one
     * fid kept open from the first write until disposal. */
    uint8_t ctl_stage, ctl_ready, ctl_open;
    int ctl_status;
    uint32_t ctl_fid, ctl_error;
    size_t ctl_used;
    uint8_t ctl_bytes[152];
    struct sophia_sf_operation ctl_op;
    /* Optional status line (Sophia t257): read through the shared file
     * reader into this buffer, the contract's 160-byte ceiling. Service
     * validates it as soon as the read completes and frees the reader; the
     * verified value waits here until taken. */
    uint8_t status_pending, status_ready, status_bytes[160];
    struct sophia_sf_status status;
#ifdef SOPHIA_TARGET_POINTER
    struct {
        struct sf_r20_limits limits;
        struct sf_r20_pointer_state state;
        struct sf_r20_pointer pointer;
        uint8_t current, answering;
    } r20;
#endif
#ifdef SOPHIA_OUTPUT_BAR
    struct {
        struct sf_r22_limits limits;
        struct sf_r22_bindings bindings; /* the last file read */
        uint64_t qid;                    /* its qid, 0 before the first */
        struct sf_r22_client client;     /* told of both feeds from Limits on */
        struct sf_r22_requests requests;
        /* pixel-pull-v1, opened once. One SP2D read at a time. */
        struct sophia_sf_operation pull_op;
        uint32_t pull_fid;
        uint8_t pull_stage, discovery_due;
        struct sf_r22_pixels *pixels; /* the loans, once the caller attached its sources */
    } r22;
#endif
};
/* wire must be fresh and exclusively owned by this client until disposal.
 * The epoch is learned from api after attach. The caller supplies its offer.
 * Initialization starts version/attach/api/setup/Negotiate, all nonblocking. */
int sophia_sf_client_init(struct sophia_sf_client *, struct sophia_9p_client *,
                          struct sophia_sf_negotiate);
/* storage is exclusive, caller-owned object scratch (at most 4 MiB), borrowed
 * until disposal; it must not overlap client or wire storage. Decoded row/text
 * views survive until the next object fetch.
 * NULL with capacity 0 selects the inline 1 KiB buffer. The base initializer
 * selects BAR with that buffer. Launcher/dock offers require their exact masks
 * and a revision range containing 7/8. No implicit role/protocol fallback.
 * Edge (opt-in role "edge") requires exactly the range (10,10) and bits 1, 7,
 * 8, 15 (0x8182); api, revision and mask must match. It
 * reads Limits and Outputs only: no catalog, indicators or control ring. A
 * welcome without published Limits, a publication of another object or a
 * catalog, indicator, launcher or descriptor event fails the session; only
 * the ordinary content records (257..265) may be submitted.
 * Descriptor offers require bit 0 and the descriptor revision/dependency rules.
 * The api must explicitly name descriptor. Metadata-only readiness requires
 * consumption of bootstrap Submitted and Negotiated, without a Limits fetch;
 * combined content additionally waits for valid Limits. */
int sophia_sf_client_init_profile(struct sophia_sf_client *, struct sophia_9p_client *,
                                  struct sophia_sf_negotiate, enum sophia_sf_profile, void *storage,
                                  size_t capacity);
/* Optional caller-owned scratch for both objects and the outgoing transaction.
 * NULL buffers or a NULL/0 pair selects that inline buffer (1 KiB / 8 KiB).
 * External object capacity is 296..SOPHIA_SF_MAX_RECORD; transaction capacity
 * is 8192..SOPHIA_SF_MAX_RECORD. All buffers must be disjoint from each other,
 * client, wire and wire storage, and remain exclusive until disposal. Larger
 * scratch changes no negotiated role or capability. Submit copies the record
 * before returning, so input rows may be released after successful admission.
 * Failed validation/capacity checks queue nothing and allocate no id. */
int sophia_sf_client_init_buffers(struct sophia_sf_client *, struct sophia_9p_client *,
                                  struct sophia_sf_negotiate, enum sophia_sf_profile,
                                  const struct sophia_sf_buffers *);
/* Borrow a live, quiescent admitted wire with only root retained, at least eight
 * request slots and eight fids. Starts api immediately; no Tversion or Tattach.
 * The wire and all buffers stay exclusive to this client until disposal. */
int sophia_sf_client_init_attached(struct sophia_sf_client *, struct sophia_9p_client *, uint32_t root,
                                  struct sophia_sf_negotiate, enum sophia_sf_profile,
                                  const struct sophia_sf_buffers *);
int sophia_sf_client_service(struct sophia_sf_client *, size_t byte_budget);
int sophia_sf_client_ready(const struct sophia_sf_client *);
/* Validated welcome, or NULL before negotiation. Borrowed until disposal. */
const struct sophia_sf_negotiated *sophia_sf_client_welcome(const struct sophia_sf_client *);
/* Copies one whole value; header epoch/submission are assigned here. Return
 * BUSY preserves caller ownership. Submitted means custody only. The next
 * transaction stays unavailable until the caller acknowledges that Submitted;
 * service continues events/object work while waiting. */
int sophia_sf_client_submit(struct sophia_sf_client *, const struct sophia_sf_record *);
/* Copies one complete encoded candidate whose header carries the live epoch,
 * submission 0 and sequence 0; the id is assigned here and the whole record
 * is validated. Negotiate is refused. BUSY preserves caller ownership. */
int sophia_sf_client_submit_bytes(struct sophia_sf_client *, const void *, size_t);
/* id is the latest submission (0 before any). Negotiate is submission 1. */
int sophia_sf_client_submission(const struct sophia_sf_client *, uint64_t *id,
                                enum sophia_sf_submission *);
/* API change: a submit refused with EAGAIN is no longer re-sent by service.
 * It waits, unsent (submit_wait), until this call, which callers make only
 * after event/ack progress or a bounded backoff. The retry reuses its epoch,
 * id and staged transaction. ARGUMENT when none waits. */
int sophia_sf_client_submit_retry(struct sophia_sf_client *);
/* Borrow until event_consume. Consumption advances local processing; ack is a
 * separate explicit operation releasing only server journal retention. */
int sophia_sf_client_event(struct sophia_sf_client *, const struct sophia_sf_record **);
int sophia_sf_client_event_consume(struct sophia_sf_client *);
int sophia_sf_client_ack(struct sophia_sf_client *);
/* Acknowledge through a consumed sequence at most event consumption. */
int sophia_sf_client_ack_through(struct sophia_sf_client *, uint64_t sequence);
/* Fetch the announced object through a fresh pin; compare generation and qid.
 * A superseded announcement returns AGAIN via object_result, ready to retry. */
int sophia_sf_client_object(struct sophia_sf_client *, uint16_t kind, uint64_t generation,
                            uint64_t qid);
int sophia_sf_client_object_result(struct sophia_sf_client *, const struct sophia_sf_record **);
/* Optional status on a negotiated client, read on the existing connection;
 * it moves neither the event nor the acknowledgement cursor. request returns
 * BUSY while a status read is in flight, a result is untaken, or an image
 * discovery pass holds the shared file reader; discovery in turn waits for a
 * status read in flight, never for an untaken result. Service normally; take
 * returns AGAIN until complete, then copies the result once. Only ENOENT on
 * walk means the server has no such file (available == 0). Any other refusal,
 * a malformed line, or one that disagrees with the negotiated epoch or
 * capabilities makes the client terminal during service, taken or not.
 * There is no deadline: as with an object fetch, a server that never answers
 * leaves the request in flight until the connection ends. No automatic request. */
int sophia_sf_client_request_status(struct sophia_sf_client *);
int sophia_sf_client_take_status(struct sophia_sf_client *, struct sophia_sf_status *);
#endif
