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
#define SOPHIA_SERVICE_BATTERY_SNAPSHOT_BYTES 64u
/* The newest revision. Battery needs revision 2. */
#define SOPHIA_SERVICE_REVISION 2u
/* The least time between two accepted candidates. */
#define SOPHIA_SERVICE_INTERVAL_MS 1000u
/* How long a `system` value may go unreplaced before Session withdraws it. */
#define SOPHIA_SERVICE_SILENCE_MS 3000u
/* The same for `battery`. */
#define SOPHIA_SERVICE_BATTERY_SILENCE_MS 30000u
/* The longest a `battery` provider may wait before it submits again. */
#define SOPHIA_SERVICE_BATTERY_REFRESH_MS 10000u

enum sophia_service_kind {
  SOPHIA_SERVICE_NEGOTIATED = 16,
  SOPHIA_SERVICE_REFUSED = 17,
  SOPHIA_SERVICE_SUBMITTED = 18,
  SOPHIA_SERVICE_OBJECT_PUBLISHED = 19,
  SOPHIA_SERVICE_DEMAND = 32,
  SOPHIA_SERVICE_NEGOTIATE = 256,
  SOPHIA_SERVICE_SYSTEM_SNAPSHOT = 257,
  SOPHIA_SERVICE_BATTERY_SNAPSHOT = 258
};
/* A provider serves one of these. A reader's service is zero. */
enum sophia_service_id { SOPHIA_SERVICE_SYSTEM = 1, SOPHIA_SERVICE_BATTERY = 2 };
/* Session fixes the profile before launch. */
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
enum sophia_service_battery_presence {
  SOPHIA_SERVICE_CHARGE = 1,
  SOPHIA_SERVICE_FLOW = 2,
  SOPHIA_SERVICE_EXTERNAL_POWER = 4,
  SOPHIA_SERVICE_TIME_LEFT = 8
};
enum sophia_service_flow {
  SOPHIA_SERVICE_DISCHARGING = 1,
  SOPHIA_SERVICE_CHARGING = 2,
  SOPHIA_SERVICE_FULL = 3,
  SOPHIA_SERVICE_HOLDING = 4 /* On external power, neither of the above. */
};
/* All batteries that power the host, as one. The rules for `present` are those
 * of sophia_service_facts. */
struct sophia_service_battery_facts {
  uint16_t state;
  uint16_t charge_permille; /* Energy left out of the full capacity now. */
  uint16_t flow;
  uint16_t external_power; /* Zero or one. */
  uint32_t present;
  /* Until empty while discharging, or until full while charging. */
  uint32_t time_left_seconds;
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
  uint16_t revision;       /* Negotiated */
  uint16_t service;        /* Negotiated by a provider, ObjectPublished */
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
int sophia_service_decode_battery(const void *, size_t, uint64_t epoch,
                                  uint64_t *generation,
                                  struct sophia_service_battery_facts *);
int sophia_service_decode_event(const void *, size_t, uint64_t epoch,
                                struct sophia_service_event *);
/* Offers every revision up to SOPHIA_SERVICE_REVISION. */
int sophia_service_encode_negotiate(uint64_t epoch, uint64_t submission,
                                    unsigned char out[40]);
/* `demand` is the generation of the active demand that the facts answer. */
int sophia_service_encode_snapshot(uint64_t epoch, uint64_t submission,
                                   uint64_t demand,
                                   const struct sophia_service_facts *,
                                   unsigned char out[88]);
int sophia_service_encode_battery_snapshot(
    uint64_t epoch, uint64_t submission, uint64_t demand,
    const struct sophia_service_battery_facts *, unsigned char out[64]);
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
