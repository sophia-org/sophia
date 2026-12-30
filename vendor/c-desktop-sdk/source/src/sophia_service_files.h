#ifndef SOPHIA_SERVICE_FILES_H
#define SOPHIA_SERVICE_FILES_H
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
/* Passive records for sophia_service_fs_v1, defined by
 * spec/sophia-service-files-v1.kdl. A decoded record grants nothing. Only what
 * a client needs is here: it decodes objects and events, and encodes
 * candidates and controls.
 *
 * Every function returns zero on success and nonzero for bytes or values that
 * break the contract. A failure leaves the output unchanged. */
#define SOPHIA_SERVICE_RECORD_BYTES 1024u
#define SOPHIA_SERVICE_SNAPSHOT_BYTES 88u
/* The least time between two accepted candidates. */
#define SOPHIA_SERVICE_INTERVAL_MS 1000u
/* How long a value may go unreplaced before Session withdraws it. */
#define SOPHIA_SERVICE_SILENCE_MS 3000u

enum sophia_service_kind {
  SOPHIA_SERVICE_NEGOTIATED = 16,
  SOPHIA_SERVICE_REFUSED = 17,
  SOPHIA_SERVICE_SUBMITTED = 18,
  SOPHIA_SERVICE_OBJECT_PUBLISHED = 19,
  SOPHIA_SERVICE_DEMAND = 32,
  SOPHIA_SERVICE_NEGOTIATE = 256,
  SOPHIA_SERVICE_SYSTEM_SNAPSHOT = 257
};
/* Session fixes the profile before launch. A provider serves `system`. */
enum sophia_service_profile {
  SOPHIA_SERVICE_PROVIDER = 1,
  SOPHIA_SERVICE_READER = 2
};
enum sophia_service_state {
  SOPHIA_SERVICE_AVAILABLE = 1,
  SOPHIA_SERVICE_WAITING = 2,    /* No current facts. Some may arrive. */
  SOPHIA_SERVICE_UNSUPPORTED = 3 /* This host cannot supply the service. */
};
enum sophia_service_presence {
  SOPHIA_SERVICE_CPU_BUSY = 1,
  SOPHIA_SERVICE_LOGICAL_CPUS = 2,
  SOPHIA_SERVICE_MEMORY = 4,
  SOPHIA_SERVICE_SWAP = 8
};
/* `present` is nonzero exactly when `state` is available. A fact without its
 * bit was not measured: never show it as zero. */
struct sophia_service_facts {
  uint16_t state;
  uint16_t cpu_busy_permille; /* Time not idle over all online processors. */
  uint16_t logical_cpus;
  uint32_t present;
  uint64_t memory_total_bytes, memory_used_bytes;
  uint64_t swap_total_bytes, swap_used_bytes; /* Zero total: no swap. */
};
/* The two limits an owner may choose. The rest are fixed, and checked. */
struct sophia_service_limits {
  uint32_t assembly_timeout_ms, ack_progress_timeout_ms;
};
/* Fields outside an event's own kind are zero. */
struct sophia_service_event {
  uint64_t sequence;
  uint64_t submission; /* Submitted */
  uint64_t generation; /* ObjectPublished, Demand */
  uint64_t qid_path;   /* ObjectPublished */
  uint16_t kind;
  uint16_t profile;        /* Negotiated */
  uint16_t candidate_kind; /* Submitted */
  uint16_t active;         /* Demand */
};

/* Checks the whole `api` file against the expected profile. */
int sophia_service_decode_api(const void *, size_t, uint16_t profile,
                              uint64_t *epoch);
int sophia_service_decode_limits(const void *, size_t, uint64_t epoch,
                                 struct sophia_service_limits *);
int sophia_service_decode_system(const void *, size_t, uint64_t epoch,
                                 uint64_t *generation,
                                 struct sophia_service_facts *);
int sophia_service_decode_event(const void *, size_t, uint64_t epoch,
                                struct sophia_service_event *);
/* Offers revision 1, the only one there is. */
int sophia_service_encode_negotiate(uint64_t epoch, uint64_t submission,
                                    unsigned char out[40]);
/* `demand` is the generation of the active demand that the facts answer. */
int sophia_service_encode_snapshot(uint64_t epoch, uint64_t submission,
                                   uint64_t demand,
                                   const struct sophia_service_facts *,
                                   unsigned char out[88]);
/* The control that transfers custody of one assembled candidate. */
int sophia_service_encode_submit(uint64_t epoch, uint64_t submission,
                                 uint32_t length, unsigned char out[24]);
/* Acknowledges every event up to and including `sequence`. */
int sophia_service_encode_ack(uint64_t epoch, uint64_t sequence,
                              unsigned char out[16]);
#ifdef __cplusplus
}
#endif
#endif
