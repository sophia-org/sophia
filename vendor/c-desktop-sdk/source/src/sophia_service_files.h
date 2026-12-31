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
/* Only a `theme` or `settings` record may be larger. */
#define SOPHIA_SERVICE_CONTENTS_BYTES 65536u
#define SOPHIA_SERVICE_CONTENTS_RECORD_BYTES 65600u
#define SOPHIA_SERVICE_SNAPSHOT_BYTES 88u
#define SOPHIA_SERVICE_BATTERY_SNAPSHOT_BYTES 64u
#define SOPHIA_SERVICE_VOLUME_SNAPSHOT_BYTES 976u
#define SOPHIA_SERVICE_NETWORK_SNAPSHOT_BYTES 72u
#define SOPHIA_SERVICE_ACTION_BYTES 56u
#define SOPHIA_SERVICE_OUTCOME_BYTES 48u
#define SOPHIA_SERVICE_POWER_SNAPSHOT_BYTES 64u
/* A SessionAction or a PowerAction. */
#define SOPHIA_SERVICE_START_BYTES 48u
/* The newest revision. Battery needs revision 2, volume revision 3, network
 * revision 4, session and power revision 5, and theme and settings revision
 * 6. */
#define SOPHIA_SERVICE_REVISION 6u
/* The least time between two accepted `system`, `battery`, `network` or `power`
 * snapshots. */
#define SOPHIA_SERVICE_INTERVAL_MS 1000u
/* How long a `system` or `network` value may go unreplaced before Session
 * withdraws it. */
#define SOPHIA_SERVICE_SILENCE_MS 3000u
/* The same for `battery` and `power`. */
#define SOPHIA_SERVICE_BATTERY_SILENCE_MS 30000u
/* The longest a `battery` or `power` provider may wait before it submits again. */
#define SOPHIA_SERVICE_BATTERY_REFRESH_MS 10000u
/* The same three for `volume`. */
#define SOPHIA_SERVICE_VOLUME_INTERVAL_MS 100u
#define SOPHIA_SERVICE_VOLUME_SILENCE_MS 30000u
#define SOPHIA_SERVICE_VOLUME_REFRESH_MS 10000u
/* How long a provider has to answer an action. */
#define SOPHIA_SERVICE_ACTION_TIMEOUT_MS 2000u
/* The most devices in one direction, and the longest name. */
#define SOPHIA_SERVICE_VOLUME_DEVICES 8u
#define SOPHIA_SERVICE_VOLUME_NAME_BYTES 48u

enum sophia_service_kind {
  SOPHIA_SERVICE_NEGOTIATED = 16,
  SOPHIA_SERVICE_REFUSED = 17,
  SOPHIA_SERVICE_SUBMITTED = 18,
  SOPHIA_SERVICE_OBJECT_PUBLISHED = 19,
  SOPHIA_SERVICE_ACTION_RESULT = 20,
  SOPHIA_SERVICE_DEMAND = 32,
  SOPHIA_SERVICE_PERFORM = 33,
  SOPHIA_SERVICE_PERFORM_POWER = 34,
  SOPHIA_SERVICE_NEGOTIATE = 256,
  SOPHIA_SERVICE_SYSTEM_SNAPSHOT = 257,
  SOPHIA_SERVICE_BATTERY_SNAPSHOT = 258,
  SOPHIA_SERVICE_VOLUME_SNAPSHOT = 259,
  SOPHIA_SERVICE_VOLUME_ACTION = 260,
  SOPHIA_SERVICE_ACTION_OUTCOME = 261,
  SOPHIA_SERVICE_NETWORK_SNAPSHOT = 262,
  SOPHIA_SERVICE_POWER_SNAPSHOT = 263,
  SOPHIA_SERVICE_SESSION_ACTION = 264,
  SOPHIA_SERVICE_POWER_ACTION = 265
};
/* A provider serves one of these. A reader's service is zero. */
enum sophia_service_id {
  SOPHIA_SERVICE_SYSTEM = 1,
  SOPHIA_SERVICE_BATTERY = 2,
  SOPHIA_SERVICE_VOLUME = 3,
  SOPHIA_SERVICE_NETWORK = 4,
  SOPHIA_SERVICE_SESSION = 5, /* Session itself. It has no provider. */
  SOPHIA_SERVICE_POWER = 6,
  SOPHIA_SERVICE_THEME = 7,   /* Session itself. It has no provider. */
  SOPHIA_SERVICE_SETTINGS = 8 /* The same. */
};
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
/* Bits of an endpoint's `present` and `can_change`. */
enum sophia_service_volume_fact {
  SOPHIA_SERVICE_LEVEL = 1,
  SOPHIA_SERVICE_MUTED = 2,
  SOPHIA_SERVICE_DEFAULT = 4
};
/* A device that the host can make its default. Its nonzero identifier is good
 * for one direction, while the same provider stays connected. */
struct sophia_service_device {
  uint32_t id;
  /* 1 to 48 bytes of UTF-8 without control characters, then zeros. It can name
   * a person. */
  char name[SOPHIA_SERVICE_VOLUME_NAME_BYTES + 1];
};
/* The default device of one direction, and those that could replace it. A fact
 * without its bit is one the host does not have: never show it as zero. */
struct sophia_service_endpoint {
  uint32_t present, can_change;
  uint32_t default_device;
  uint16_t level_permille; /* The host's own control. Not decibels. */
  uint16_t muted;          /* No proof that a microphone is off. */
  uint16_t device_count;
  struct sophia_service_device devices[SOPHIA_SERVICE_VOLUME_DEVICES];
};
/* Everything but `state` is zero unless it is available. */
struct sophia_service_volume_facts {
  uint16_t state;
  uint16_t linked; /* One default serves both, so a choice changes both. */
  struct sophia_service_endpoint output, input;
};
enum sophia_service_direction {
  SOPHIA_SERVICE_OUTPUT = 1,
  SOPHIA_SERVICE_INPUT = 2
};
enum sophia_service_change {
  SOPHIA_SERVICE_SET_LEVEL = 1,  /* `value` is up to 1000. */
  SOPHIA_SERVICE_SET_MUTE = 2,   /* `value` is zero or one. */
  SOPHIA_SERVICE_SET_DEFAULT = 3 /* `value` is zero. */
};
/* States a final value. The contract has no toggle or step. */
struct sophia_service_action {
  uint16_t change, direction;
  uint32_t device;
  uint16_t value;
};
/* How an action ended. It never says what the state now is. */
enum sophia_service_result {
  SOPHIA_SERVICE_DONE = 1,        /* The host accepted the request. */
  SOPHIA_SERVICE_NOT_DONE = 2,    /* Refused: nothing was attempted. */
  SOPHIA_SERVICE_FAILED = 3,      /* The host reported an error. */
  SOPHIA_SERVICE_NOT_KNOWN = 4    /* No answer came, and the change may have
                                   * happened. Do not repeat it. Only Session
                                   * reports this. */
};
enum sophia_service_network_presence {
  SOPHIA_SERVICE_RECEIVED = 1,
  SOPHIA_SERVICE_SENT = 2
};
enum sophia_service_connection {
  SOPHIA_SERVICE_DISCONNECTED = 1, /* No interface has a default route. */
  SOPHIA_SERVICE_WIRED = 2,
  SOPHIA_SERVICE_WIFI = 3,
  SOPHIA_SERVICE_OTHER = 4 /* Connected, by a kind that is not known. */
};
/* The host's main connection. It does not prove that the internet is
 * reachable. A speed without its bit is not known yet: never show it as zero. */
struct sophia_service_network_facts {
  uint16_t state;
  uint16_t connection; /* Zero unless available. */
  uint32_t present;    /* Zero without a connection. */
  uint64_t received_bytes_per_second, sent_bytes_per_second;
};
/* Bits of `can_start` for `session`, and the actions themselves. */
enum sophia_service_session_action {
  SOPHIA_SERVICE_LOCK = 1,
  SOPHIA_SERVICE_LOG_OUT = 2
};
/* The same for `power`. */
enum sophia_service_power_action {
  SOPHIA_SERVICE_RESTART = 1,
  SOPHIA_SERVICE_SHUT_DOWN = 2
};
/* What `session` or `power` could start now. An available service may have no
 * bits. A bit is no promise: the host can still refuse. */
struct sophia_service_choices {
  uint16_t state;
  uint32_t can_start; /* Zero unless available. */
};
/* One whole version of the session's theme file, or of the component's own
 * settings file. Session does not check what the bytes say. Everything but
 * `state` is zero unless it is available, and it is never unsupported. */
struct sophia_service_contents {
  uint16_t state;
  uint32_t size;    /* Zero for an empty file, which is valid. */
  uint64_t version; /* Grows whenever the bytes change. */
  const unsigned char *bytes;
};
/* The two limits an owner may choose. The rest are fixed, and checked. */
struct sophia_service_limits {
  uint32_t assembly_timeout_ms, ack_progress_timeout_ms;
};
/* Fields outside an event's own kind are zero. */
struct sophia_service_event {
  uint64_t sequence;
  uint64_t submission; /* Submitted, ActionResult */
  uint64_t generation; /* ObjectPublished, Demand */
  uint64_t qid_path;   /* ObjectPublished */
  uint16_t kind;
  uint16_t profile;        /* Negotiated */
  uint16_t revision;       /* Negotiated */
  uint16_t service;        /* Negotiated by a provider, ObjectPublished */
  uint16_t candidate_kind; /* Submitted */
  uint16_t active;         /* Demand */
  uint16_t result;         /* ActionResult */
  uint64_t action_id;      /* Perform, PerformPower */
  struct sophia_service_action action; /* Perform */
  uint16_t power_action;               /* PerformPower */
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
/* An action must name `target`. It changes with the devices, a default or the
 * provider, but not with a level. */
int sophia_service_decode_volume(const void *, size_t, uint64_t epoch,
                                 uint64_t *generation, uint64_t *target,
                                 struct sophia_service_volume_facts *);
int sophia_service_decode_network(const void *, size_t, uint64_t epoch,
                                  uint64_t *generation,
                                  struct sophia_service_network_facts *);
/* An action must name `target`, which changes whenever a bit does. */
int sophia_service_decode_session(const void *, size_t, uint64_t epoch,
                                  uint64_t *generation, uint64_t *target,
                                  struct sophia_service_choices *);
int sophia_service_decode_power(const void *, size_t, uint64_t epoch,
                                uint64_t *generation, uint64_t *target,
                                struct sophia_service_choices *);
/* `service` is `theme` or `settings`. The bytes stay in the record. */
int sophia_service_decode_contents(const void *, size_t, uint64_t epoch,
                                   uint16_t service, uint64_t *generation,
                                   struct sophia_service_contents *);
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
int sophia_service_encode_volume_snapshot(
    uint64_t epoch, uint64_t submission, uint64_t demand,
    const struct sophia_service_volume_facts *, unsigned char out[976]);
int sophia_service_encode_network_snapshot(
    uint64_t epoch, uint64_t submission, uint64_t demand,
    const struct sophia_service_network_facts *, unsigned char out[72]);
int sophia_service_encode_power_snapshot(uint64_t epoch, uint64_t submission,
                                         uint64_t demand,
                                         const struct sophia_service_choices *,
                                         unsigned char out[64]);
/* `target` is that of the object that the client showed. */
int sophia_service_encode_action(uint64_t epoch, uint64_t submission,
                                 uint64_t target,
                                 const struct sophia_service_action *,
                                 unsigned char out[56]);
int sophia_service_encode_session_action(uint64_t epoch, uint64_t submission,
                                         uint64_t target, unsigned action,
                                         unsigned char out[48]);
int sophia_service_encode_power_action(uint64_t epoch, uint64_t submission,
                                       uint64_t target, unsigned action,
                                       unsigned char out[48]);
/* Answers one Perform or PerformPower. NOT_KNOWN is not a provider's to report. */
int sophia_service_encode_result(uint64_t epoch, uint64_t submission,
                                 uint64_t action_id, unsigned result,
                                 unsigned char out[48]);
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
