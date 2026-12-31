#include "../sophia_service_files.h"
#include <string.h>
enum {
  HEADER = 32,
  LIMITS = 1,
  SYSTEM = 2,
  BATTERY = 3,
  VOLUME = 4,
  NETWORK = 5,
  SESSION = 6,
  POWER = 7,
  THEME = 8,
  SETTINGS = 9,
  ALL_FACTS = 15,
  VOLUME_FACTS = 7,
  ROWS = 48,
  ROW = 8 + SOPHIA_SERVICE_VOLUME_NAME_BYTES,
  HALF = SOPHIA_SERVICE_VOLUME_DEVICES * ROW
};

static uint64_t get(const unsigned char *p, size_t width) {
  uint64_t value = 0;
  while (width--)
    value = value << 8 | p[width];
  return value;
}
static void put(unsigned char *p, uint64_t value, size_t width) {
  size_t i;
  for (i = 0; i < width; ++i)
    p[i] = (unsigned char)(value >> (8 * i));
}
int sophia_service_decode_api(const void *bytes, size_t size, uint16_t profile,
                              uint64_t *epoch) {
  static const char tail[] = " fd_transfer=none\n";
  const char *head = profile == SOPHIA_SERVICE_PROVIDER
                         ? "sophia-service-files version=1 role=provider epoch="
                         : "sophia-service-files version=1 role=reader epoch=";
  const char *p = bytes, *end;
  size_t prefix = strlen(head), suffix = sizeof tail - 1;
  uint64_t value = 0;
  if (!p || !epoch ||
      (profile != SOPHIA_SERVICE_PROVIDER && profile != SOPHIA_SERVICE_READER))
    return -1;
  if (size <= prefix + suffix || memcmp(p, head, prefix) ||
      memcmp(p + size - suffix, tail, suffix))
    return -1;
  end = p + size - suffix;
  p += prefix;
  /* A leading zero also covers the reserved epoch zero. */
  if (*p == '0')
    return -1;
  for (; p != end; ++p) {
    unsigned digit = (unsigned)(*p - '0');
    if (*p < '0' || *p > '9' || value > (UINT64_MAX - digit) / 10)
      return -1;
    value = value * 10 + digit;
  }
  *epoch = value;
  return 0;
}
/* The body of a whole object or event, or NULL. */
static const unsigned char *body(const void *bytes, size_t size, uint64_t epoch,
                                 unsigned *kind) {
  const unsigned char *p = bytes;
  size_t length;
  if (!p || size < HEADER || !epoch)
    return NULL;
  *kind = (unsigned)get(p + 6, 2);
  switch (*kind) {
  case SOPHIA_SERVICE_NEGOTIATED:
  case SOPHIA_SERVICE_REFUSED:
    length = 8;
    break;
  case SOPHIA_SERVICE_SUBMITTED:
  case SOPHIA_SERVICE_ACTION_RESULT:
  case SOPHIA_SERVICE_DEMAND:
  case SOPHIA_SERVICE_PERFORM_POWER:
    length = 16;
    break;
  case SOPHIA_SERVICE_OBJECT_PUBLISHED:
  case SOPHIA_SERVICE_PERFORM:
    length = 24;
    break;
  case LIMITS:
  case BATTERY:
  case SESSION:
  case POWER:
    length = 32;
    break;
  case NETWORK:
    length = 40;
    break;
  case SYSTEM:
    length = 56;
    break;
  case VOLUME:
    length = ROWS + 2 * HALF;
    break;
  case THEME:
  case SETTINGS:
    if (size < HEADER + 32 ||
        get(p + HEADER + 16, 4) > SOPHIA_SERVICE_CONTENTS_BYTES)
      return NULL;
    length = 32 + (size_t)get(p + HEADER + 16, 4);
    break;
  default:
    return NULL;
  }
  /* Objects carry no sequence, events always do. */
  if (size != HEADER + length || get(p, 4) != size || get(p + 4, 2) != 1 ||
      get(p + 8, 8) != epoch || get(p + 16, 8) ||
      !get(p + 24, 8) != (*kind < SOPHIA_SERVICE_NEGOTIATED))
    return NULL;
  return p + HEADER;
}
int sophia_service_decode_limits(const void *bytes, size_t size, uint64_t epoch,
                                 struct sophia_service_limits *out) {
  unsigned kind;
  const unsigned char *p = body(bytes, size, epoch, &kind);
  uint32_t assembly, ack;
  if (!p || !out || kind != LIMITS)
    return -1;
  assembly = (uint32_t)get(p + 16, 4);
  ack = (uint32_t)get(p + 20, 4);
  if (get(p, 4) != 1 || get(p + 4, 4) != 64 || get(p + 8, 4) != 4096 ||
      get(p + 12, 4) != SOPHIA_SERVICE_RECORD_BYTES || !assembly ||
      assembly > 12000 || !ack || ack > 2000 ||
      get(p + 24, 4) != SOPHIA_SERVICE_INTERVAL_MS ||
      get(p + 28, 4) != SOPHIA_SERVICE_SILENCE_MS)
    return -1;
  out->assembly_timeout_ms = assembly;
  out->ack_progress_timeout_ms = ack;
  return 0;
}
/* A fact without its bit must be zero, so none is shown by mistake. */
static int facts_valid(const struct sophia_service_facts *f) {
  uint32_t has = f->present;
  if (f->state < SOPHIA_SERVICE_AVAILABLE ||
      f->state > SOPHIA_SERVICE_UNSUPPORTED || has > ALL_FACTS ||
      (f->state == SOPHIA_SERVICE_AVAILABLE) != (has != 0))
    return 0;
  if (has & SOPHIA_SERVICE_CPU_BUSY ? f->cpu_busy_permille > 1000
                                    : f->cpu_busy_permille != 0)
    return 0;
  if (!(has & SOPHIA_SERVICE_LOGICAL_CPUS) != !f->logical_cpus)
    return 0;
  if (!(has & SOPHIA_SERVICE_MEMORY) != !f->memory_total_bytes)
    return 0;
  if (!(has & SOPHIA_SERVICE_SWAP) && f->swap_total_bytes)
    return 0;
  /* An absent total is zero, which leaves no room for its used amount. */
  return f->memory_used_bytes <= f->memory_total_bytes &&
         f->swap_used_bytes <= f->swap_total_bytes;
}
int sophia_service_decode_system(const void *bytes, size_t size, uint64_t epoch,
                                 uint64_t *generation,
                                 struct sophia_service_facts *out) {
  struct sophia_service_facts f;
  unsigned kind;
  const unsigned char *p = body(bytes, size, epoch, &kind);
  if (!p || !generation || !out || kind != SYSTEM || !get(p, 8) ||
      get(p + 14, 2) || get(p + 20, 4))
    return -1;
  f.state = (uint16_t)get(p + 8, 2);
  f.cpu_busy_permille = (uint16_t)get(p + 10, 2);
  f.logical_cpus = (uint16_t)get(p + 12, 2);
  f.present = (uint32_t)get(p + 16, 4);
  f.memory_total_bytes = get(p + 24, 8);
  f.memory_used_bytes = get(p + 32, 8);
  f.swap_total_bytes = get(p + 40, 8);
  f.swap_used_bytes = get(p + 48, 8);
  if (!facts_valid(&f))
    return -1;
  *generation = get(p, 8);
  *out = f;
  return 0;
}
static int battery_valid(const struct sophia_service_battery_facts *f) {
  uint32_t has = f->present;
  if (f->state < SOPHIA_SERVICE_AVAILABLE ||
      f->state > SOPHIA_SERVICE_UNSUPPORTED || has > ALL_FACTS ||
      (f->state == SOPHIA_SERVICE_AVAILABLE) != (has != 0))
    return 0;
  if (has & SOPHIA_SERVICE_CHARGE ? f->charge_permille > 1000
                                  : f->charge_permille != 0)
    return 0;
  if (!(has & SOPHIA_SERVICE_FLOW) != !f->flow ||
      f->flow > SOPHIA_SERVICE_HOLDING)
    return 0;
  if (has & SOPHIA_SERVICE_EXTERNAL_POWER ? f->external_power > 1
                                          : f->external_power != 0)
    return 0;
  if (has & SOPHIA_SERVICE_TIME_LEFT)
    return f->flow == SOPHIA_SERVICE_DISCHARGING ||
           f->flow == SOPHIA_SERVICE_CHARGING;
  return !f->time_left_seconds;
}
int sophia_service_decode_battery(const void *bytes, size_t size,
                                  uint64_t epoch, uint64_t *generation,
                                  struct sophia_service_battery_facts *out) {
  struct sophia_service_battery_facts f;
  unsigned kind;
  const unsigned char *p = body(bytes, size, epoch, &kind);
  if (!p || !generation || !out || kind != BATTERY || !get(p, 8) ||
      get(p + 24, 8))
    return -1;
  f.state = (uint16_t)get(p + 8, 2);
  f.charge_permille = (uint16_t)get(p + 10, 2);
  f.flow = (uint16_t)get(p + 12, 2);
  f.external_power = (uint16_t)get(p + 14, 2);
  f.present = (uint32_t)get(p + 16, 4);
  f.time_left_seconds = (uint32_t)get(p + 20, 4);
  if (!battery_valid(&f))
    return -1;
  *generation = get(p, 8);
  *out = f;
  return 0;
}
/* The length of a valid name, or zero. The rest of the field must be zero. */
static size_t name_length(const char *name) {
  const unsigned char *s = (const unsigned char *)name;
  size_t i, length = 0;
  while (length < SOPHIA_SERVICE_VOLUME_NAME_BYTES && s[length])
    ++length;
  for (i = length; i <= SOPHIA_SERVICE_VOLUME_NAME_BYTES; ++i)
    if (s[i])
      return 0;
  for (i = 0; i < length;) {
    unsigned c = s[i++], more = c < 0x80 ? 0 : c < 0xe0 ? 1 : c < 0xf0 ? 2 : 3;
    static const unsigned least[4] = {0x20, 0xa0, 0x800, 0x10000};
    unsigned left;
    if ((c >= 0x80 && c < 0xc2) || c > 0xf4)
      return 0;
    c &= more ? 0x3fu >> more : 0x7fu;
    for (left = more; left; --left) {
      if (i == length || (s[i] & 0xc0) != 0x80)
        return 0;
      c = c << 6 | (s[i++] & 0x3fu);
    }
    /* Also refuses control characters, which end below 0x20 and 0xa0. */
    if (c < least[more] || c == 0x7f || c > 0x10ffff ||
        (c >= 0xd800 && c < 0xe000))
      return 0;
  }
  return length;
}
static int endpoint_valid(const struct sophia_service_endpoint *e) {
  uint32_t has = e->present;
  size_t i, j;
  int listed = 0;
  if (has > VOLUME_FACTS || e->can_change > VOLUME_FACTS ||
      e->device_count > SOPHIA_SERVICE_VOLUME_DEVICES)
    return 0;
  for (i = 0; i < e->device_count; ++i) {
    if (!e->devices[i].id || !name_length(e->devices[i].name))
      return 0;
    for (j = 0; j < i; ++j)
      if (e->devices[j].id == e->devices[i].id)
        return 0;
    listed |= e->devices[i].id == e->default_device;
  }
  if (has & SOPHIA_SERVICE_DEFAULT ? !listed : e->default_device != 0)
    return 0;
  if (has & SOPHIA_SERVICE_LEVEL ? e->level_permille > 1000
                                 : e->level_permille != 0)
    return 0;
  if (has & SOPHIA_SERVICE_MUTED ? e->muted > 1 : e->muted != 0)
    return 0;
  /* A level or mute is that of the default device. */
  if (has && !(has & SOPHIA_SERVICE_DEFAULT))
    return 0;
  if (e->can_change & SOPHIA_SERVICE_DEFAULT && !e->device_count)
    return 0;
  return !(e->can_change & ~has &
           (SOPHIA_SERVICE_LEVEL | SOPHIA_SERVICE_MUTED));
}
static int volume_valid(const struct sophia_service_volume_facts *f) {
  const struct sophia_service_endpoint *a = &f->output, *b = &f->input;
  if (f->state < SOPHIA_SERVICE_AVAILABLE ||
      f->state > SOPHIA_SERVICE_UNSUPPORTED || f->linked > 1 ||
      !endpoint_valid(a) || !endpoint_valid(b))
    return 0;
  /* Without a device an endpoint has no facts and accepts no change. */
  if (f->state != SOPHIA_SERVICE_AVAILABLE)
    return !f->linked && !a->device_count && !b->device_count;
  if (!a->device_count && !b->device_count)
    return 0;
  return !f->linked || !a->default_device || !b->default_device ||
         a->default_device == b->default_device;
}
static int all_zero(const unsigned char *p, size_t size) {
  while (size--)
    if (p[size])
      return 0;
  return 1;
}
/* Reads the bytes. The caller checks the values. */
static int get_endpoint(const unsigned char *p, unsigned index,
                        struct sophia_service_endpoint *e) {
  const unsigned char *row = p + ROWS + index * HALF;
  size_t i;
  memset(e, 0, sizeof *e);
  e->present = (uint32_t)get(p + 16, 4) >> 3 * index & VOLUME_FACTS;
  e->can_change = (uint32_t)get(p + 20, 4) >> 3 * index & VOLUME_FACTS;
  e->device_count = (uint16_t)get(p + 12 + 2 * index, 2);
  e->level_permille = (uint16_t)get(p + 32 + 4 * index, 2);
  e->muted = (uint16_t)get(p + 34 + 4 * index, 2);
  e->default_device = (uint32_t)get(p + 40 + 4 * index, 4);
  if (e->device_count > SOPHIA_SERVICE_VOLUME_DEVICES)
    return -1;
  for (i = 0; i < SOPHIA_SERVICE_VOLUME_DEVICES; ++i, row += ROW) {
    if (i >= e->device_count) {
      if (!all_zero(row, ROW))
        return -1;
      continue;
    }
    e->devices[i].id = (uint32_t)get(row, 4);
    memcpy(e->devices[i].name, row + 8, SOPHIA_SERVICE_VOLUME_NAME_BYTES);
    if (get(row + 4, 4) != name_length(e->devices[i].name))
      return -1;
  }
  return 0;
}
int sophia_service_decode_volume(const void *bytes, size_t size, uint64_t epoch,
                                 uint64_t *generation, uint64_t *target,
                                 struct sophia_service_volume_facts *out) {
  struct sophia_service_volume_facts f;
  unsigned kind;
  const unsigned char *p = body(bytes, size, epoch, &kind);
  if (!p || !generation || !target || !out || kind != VOLUME || !get(p, 8) ||
      !get(p + 24, 8) || get(p + 16, 4) > 63 || get(p + 20, 4) > 63)
    return -1;
  f.state = (uint16_t)get(p + 8, 2);
  f.linked = (uint16_t)get(p + 10, 2);
  if (get_endpoint(p, 0, &f.output) || get_endpoint(p, 1, &f.input) ||
      !volume_valid(&f))
    return -1;
  *generation = get(p, 8);
  *target = get(p + 24, 8);
  *out = f;
  return 0;
}
static int network_valid(const struct sophia_service_network_facts *f) {
  uint32_t has = f->present;
  if (f->state < SOPHIA_SERVICE_AVAILABLE ||
      f->state > SOPHIA_SERVICE_UNSUPPORTED ||
      f->connection > SOPHIA_SERVICE_OTHER ||
      (f->state == SOPHIA_SERVICE_AVAILABLE) != (f->connection != 0) ||
      has > (SOPHIA_SERVICE_RECEIVED | SOPHIA_SERVICE_SENT))
    return 0;
  /* Without a connection there is no speed, not even zero. */
  if (f->connection <= SOPHIA_SERVICE_DISCONNECTED && has)
    return 0;
  return (has & SOPHIA_SERVICE_RECEIVED || !f->received_bytes_per_second) &&
         (has & SOPHIA_SERVICE_SENT || !f->sent_bytes_per_second);
}
int sophia_service_decode_network(const void *bytes, size_t size,
                                  uint64_t epoch, uint64_t *generation,
                                  struct sophia_service_network_facts *out) {
  struct sophia_service_network_facts f;
  unsigned kind;
  const unsigned char *p = body(bytes, size, epoch, &kind);
  if (!p || !generation || !out || kind != NETWORK || !get(p, 8) ||
      get(p + 12, 4) || get(p + 20, 4))
    return -1;
  f.state = (uint16_t)get(p + 8, 2);
  f.connection = (uint16_t)get(p + 10, 2);
  f.present = (uint32_t)get(p + 16, 4);
  f.received_bytes_per_second = get(p + 24, 8);
  f.sent_bytes_per_second = get(p + 32, 8);
  if (!network_valid(&f))
    return -1;
  *generation = get(p, 8);
  *out = f;
  return 0;
}
static int choices_valid(const struct sophia_service_choices *f) {
  return f->state >= SOPHIA_SERVICE_AVAILABLE &&
         f->state <= SOPHIA_SERVICE_UNSUPPORTED && f->can_start <= 3 &&
         (f->state == SOPHIA_SERVICE_AVAILABLE || !f->can_start);
}
static int decode_choices(const void *bytes, size_t size, uint64_t epoch,
                          unsigned want, uint64_t *generation, uint64_t *target,
                          struct sophia_service_choices *out) {
  struct sophia_service_choices f;
  unsigned kind;
  const unsigned char *p = body(bytes, size, epoch, &kind);
  if (!p || !generation || !target || !out || kind != want || !get(p, 8) ||
      get(p + 10, 6) || get(p + 20, 4) || !get(p + 24, 8))
    return -1;
  f.state = (uint16_t)get(p + 8, 2);
  f.can_start = (uint32_t)get(p + 16, 4);
  if (!choices_valid(&f))
    return -1;
  *generation = get(p, 8);
  *target = get(p + 24, 8);
  *out = f;
  return 0;
}
int sophia_service_decode_session(const void *bytes, size_t size,
                                  uint64_t epoch, uint64_t *generation,
                                  uint64_t *target,
                                  struct sophia_service_choices *out) {
  return decode_choices(bytes, size, epoch, SESSION, generation, target, out);
}
int sophia_service_decode_power(const void *bytes, size_t size, uint64_t epoch,
                                uint64_t *generation, uint64_t *target,
                                struct sophia_service_choices *out) {
  return decode_choices(bytes, size, epoch, POWER, generation, target, out);
}
int sophia_service_decode_contents(const void *bytes, size_t size,
                                   uint64_t epoch, uint16_t service,
                                   uint64_t *generation,
                                   struct sophia_service_contents *out) {
  struct sophia_service_contents f;
  unsigned kind;
  const unsigned char *p = body(bytes, size, epoch, &kind);
  if (!p || !generation || !out || (kind != THEME && kind != SETTINGS) ||
      service != kind - SYSTEM + SOPHIA_SERVICE_SYSTEM || !get(p, 8) ||
      get(p + 10, 6) || get(p + 20, 4))
    return -1;
  f.state = (uint16_t)get(p + 8, 2);
  f.size = (uint32_t)get(p + 16, 4);
  f.version = get(p + 24, 8);
  f.bytes = p + 32;
  if (f.state != SOPHIA_SERVICE_AVAILABLE) {
    if (f.state != SOPHIA_SERVICE_WAITING || f.size || f.version)
      return -1;
    f.bytes = NULL;
  } else if (!f.version)
    return -1;
  *generation = get(p, 8);
  *out = f;
  return 0;
}
/* The oldest revision that has a provider of this service, or zero. */
static unsigned provider_since(unsigned service) {
  if (service == SOPHIA_SERVICE_POWER)
    return 5;
  return service <= SOPHIA_SERVICE_NETWORK ? service : 0;
}
static int action_valid(const struct sophia_service_action *a) {
  static const uint16_t most[4] = {0, 1000, 1, 0};
  return a->change >= SOPHIA_SERVICE_SET_LEVEL &&
         a->change <= SOPHIA_SERVICE_SET_DEFAULT &&
         a->value <= most[a->change] && a->device &&
         (a->direction == SOPHIA_SERVICE_OUTPUT ||
          a->direction == SOPHIA_SERVICE_INPUT);
}
int sophia_service_decode_event(const void *bytes, size_t size, uint64_t epoch,
                                struct sophia_service_event *out) {
  struct sophia_service_event e;
  unsigned kind;
  const unsigned char *p = body(bytes, size, epoch, &kind);
  if (!p || !out)
    return -1;
  memset(&e, 0, sizeof e);
  e.kind = (uint16_t)kind;
  e.sequence = get((const unsigned char *)bytes + 24, 8);
  switch (kind) {
  case SOPHIA_SERVICE_NEGOTIATED:
    e.revision = (uint16_t)get(p, 2);
    e.profile = (uint16_t)get(p + 2, 2);
    e.service = (uint16_t)get(p + 4, 2);
    if (!e.revision || e.revision > SOPHIA_SERVICE_REVISION || get(p + 6, 2))
      return -1;
    /* A provider names its one service, and its revision must have that
     * service. A reader names none. */
    if (e.profile == SOPHIA_SERVICE_PROVIDER
            ? !provider_since(e.service) ||
                  provider_since(e.service) > e.revision
            : e.profile != SOPHIA_SERVICE_READER || e.service)
      return -1;
    break;
  case SOPHIA_SERVICE_REFUSED:
    if (get(p, 8) != 1)
      return -1;
    break;
  case SOPHIA_SERVICE_SUBMITTED:
    e.submission = get(p, 8);
    e.candidate_kind = (uint16_t)get(p + 8, 2);
    if (!e.submission || get(p + 10, 6) ||
        e.candidate_kind < SOPHIA_SERVICE_NEGOTIATE ||
        e.candidate_kind > SOPHIA_SERVICE_POWER_ACTION)
      return -1;
    break;
  case SOPHIA_SERVICE_OBJECT_PUBLISHED:
    e.generation = get(p + 8, 8);
    e.qid_path = get(p + 16, 8);
    if (get(p, 8) < SYSTEM || get(p, 8) > SETTINGS || !e.generation ||
        !e.qid_path)
      return -1;
    /* Objects are numbered in the order of their services. */
    e.service = (uint16_t)(get(p, 8) - SYSTEM + SOPHIA_SERVICE_SYSTEM);
    break;
  case SOPHIA_SERVICE_DEMAND:
    e.generation = get(p, 8);
    e.active = (uint16_t)get(p + 8, 2);
    if (!e.generation || e.active > 1 || get(p + 10, 6))
      return -1;
    break;
  case SOPHIA_SERVICE_ACTION_RESULT:
    e.submission = get(p, 8);
    e.result = (uint16_t)get(p + 8, 2);
    if (!e.submission || !e.result || e.result > SOPHIA_SERVICE_NOT_KNOWN ||
        get(p + 10, 6))
      return -1;
    break;
  case SOPHIA_SERVICE_PERFORM:
    e.action_id = get(p, 8);
    e.action.change = (uint16_t)get(p + 8, 2);
    e.action.direction = (uint16_t)get(p + 10, 2);
    e.action.device = (uint32_t)get(p + 12, 4);
    e.action.value = (uint16_t)get(p + 16, 2);
    if (!e.action_id || !action_valid(&e.action) || get(p + 18, 6))
      return -1;
    break;
  case SOPHIA_SERVICE_PERFORM_POWER:
    e.action_id = get(p, 8);
    e.power_action = (uint16_t)get(p + 8, 2);
    if (!e.action_id || e.power_action < SOPHIA_SERVICE_RESTART ||
        e.power_action > SOPHIA_SERVICE_SHUT_DOWN || get(p + 10, 6))
      return -1;
    break;
  default:
    return -1;
  }
  *out = e;
  return 0;
}
static void header(unsigned char *out, size_t size, unsigned kind,
                   uint64_t epoch, uint64_t submission) {
  memset(out, 0, size);
  put(out, size, 4);
  put(out + 4, 1, 2);
  put(out + 6, kind, 2);
  put(out + 8, epoch, 8);
  put(out + 16, submission, 8);
}
int sophia_service_encode_negotiate(uint64_t epoch, uint64_t submission,
                                    unsigned char out[40]) {
  if (!epoch || !submission || !out)
    return -1;
  header(out, 40, SOPHIA_SERVICE_NEGOTIATE, epoch, submission);
  put(out + HEADER, 1, 2);
  put(out + HEADER + 2, SOPHIA_SERVICE_REVISION, 2);
  return 0;
}
int sophia_service_encode_snapshot(uint64_t epoch, uint64_t submission,
                                   uint64_t demand,
                                   const struct sophia_service_facts *facts,
                                   unsigned char out[88]) {
  unsigned char *p;
  if (!epoch || !submission || !demand || !facts || !out ||
      !facts_valid(facts))
    return -1;
  header(out, SOPHIA_SERVICE_SNAPSHOT_BYTES, SOPHIA_SERVICE_SYSTEM_SNAPSHOT,
         epoch, submission);
  p = out + HEADER;
  put(p, demand, 8);
  put(p + 8, facts->state, 2);
  put(p + 10, facts->cpu_busy_permille, 2);
  put(p + 12, facts->logical_cpus, 2);
  put(p + 16, facts->present, 4);
  put(p + 24, facts->memory_total_bytes, 8);
  put(p + 32, facts->memory_used_bytes, 8);
  put(p + 40, facts->swap_total_bytes, 8);
  put(p + 48, facts->swap_used_bytes, 8);
  return 0;
}
int sophia_service_encode_battery_snapshot(
    uint64_t epoch, uint64_t submission, uint64_t demand,
    const struct sophia_service_battery_facts *facts, unsigned char out[64]) {
  unsigned char *p;
  if (!epoch || !submission || !demand || !facts || !out ||
      !battery_valid(facts))
    return -1;
  header(out, SOPHIA_SERVICE_BATTERY_SNAPSHOT_BYTES,
         SOPHIA_SERVICE_BATTERY_SNAPSHOT, epoch, submission);
  p = out + HEADER;
  put(p, demand, 8);
  put(p + 8, facts->state, 2);
  put(p + 10, facts->charge_permille, 2);
  put(p + 12, facts->flow, 2);
  put(p + 14, facts->external_power, 2);
  put(p + 16, facts->present, 4);
  put(p + 20, facts->time_left_seconds, 4);
  return 0;
}
static void put_endpoint(unsigned char *p, unsigned index,
                         const struct sophia_service_endpoint *e) {
  unsigned char *row = p + ROWS + index * HALF;
  size_t i;
  put(p + 12 + 2 * index, e->device_count, 2);
  put(p + 32 + 4 * index, e->level_permille, 2);
  put(p + 34 + 4 * index, e->muted, 2);
  put(p + 40 + 4 * index, e->default_device, 4);
  for (i = 0; i < e->device_count; ++i, row += ROW) {
    size_t length = name_length(e->devices[i].name);
    put(row, e->devices[i].id, 4);
    put(row + 4, length, 2);
    memcpy(row + 8, e->devices[i].name, length);
  }
}
int sophia_service_encode_volume_snapshot(
    uint64_t epoch, uint64_t submission, uint64_t demand,
    const struct sophia_service_volume_facts *facts, unsigned char out[976]) {
  unsigned char *p;
  if (!epoch || !submission || !demand || !facts || !out ||
      !volume_valid(facts))
    return -1;
  header(out, SOPHIA_SERVICE_VOLUME_SNAPSHOT_BYTES,
         SOPHIA_SERVICE_VOLUME_SNAPSHOT, epoch, submission);
  p = out + HEADER;
  put(p, demand, 8);
  put(p + 8, facts->state, 2);
  put(p + 10, facts->linked, 2);
  put(p + 16, facts->output.present | facts->input.present << 3, 4);
  put(p + 20, facts->output.can_change | facts->input.can_change << 3, 4);
  put_endpoint(p, 0, &facts->output);
  put_endpoint(p, 1, &facts->input);
  return 0;
}
int sophia_service_encode_network_snapshot(
    uint64_t epoch, uint64_t submission, uint64_t demand,
    const struct sophia_service_network_facts *facts, unsigned char out[72]) {
  unsigned char *p;
  if (!epoch || !submission || !demand || !facts || !out ||
      !network_valid(facts))
    return -1;
  header(out, SOPHIA_SERVICE_NETWORK_SNAPSHOT_BYTES,
         SOPHIA_SERVICE_NETWORK_SNAPSHOT, epoch, submission);
  p = out + HEADER;
  put(p, demand, 8);
  put(p + 8, facts->state, 2);
  put(p + 10, facts->connection, 2);
  put(p + 16, facts->present, 4);
  put(p + 24, facts->received_bytes_per_second, 8);
  put(p + 32, facts->sent_bytes_per_second, 8);
  return 0;
}
int sophia_service_encode_action(uint64_t epoch, uint64_t submission,
                                 uint64_t target,
                                 const struct sophia_service_action *action,
                                 unsigned char out[56]) {
  if (!epoch || !submission || !target || !action || !out ||
      !action_valid(action))
    return -1;
  header(out, SOPHIA_SERVICE_ACTION_BYTES, SOPHIA_SERVICE_VOLUME_ACTION, epoch,
         submission);
  put(out + HEADER, target, 8);
  put(out + HEADER + 8, action->change, 2);
  put(out + HEADER + 10, action->direction, 2);
  put(out + HEADER + 12, action->device, 4);
  put(out + HEADER + 16, action->value, 2);
  return 0;
}
int sophia_service_encode_power_snapshot(
    uint64_t epoch, uint64_t submission, uint64_t demand,
    const struct sophia_service_choices *facts, unsigned char out[64]) {
  unsigned char *p;
  if (!epoch || !submission || !demand || !facts || !out ||
      !choices_valid(facts))
    return -1;
  header(out, SOPHIA_SERVICE_POWER_SNAPSHOT_BYTES, SOPHIA_SERVICE_POWER_SNAPSHOT,
         epoch, submission);
  p = out + HEADER;
  put(p, demand, 8);
  put(p + 8, facts->state, 2);
  put(p + 16, facts->can_start, 4);
  return 0;
}
/* Both services number their two actions 1 and 2. */
static int encode_start(uint64_t epoch, uint64_t submission, uint64_t target,
                        unsigned kind, unsigned action, unsigned char *out) {
  if (!epoch || !submission || !target || !out || action < 1 || action > 2)
    return -1;
  header(out, SOPHIA_SERVICE_START_BYTES, kind, epoch, submission);
  put(out + HEADER, target, 8);
  put(out + HEADER + 8, action, 2);
  return 0;
}
int sophia_service_encode_session_action(uint64_t epoch, uint64_t submission,
                                         uint64_t target, unsigned action,
                                         unsigned char out[48]) {
  return encode_start(epoch, submission, target, SOPHIA_SERVICE_SESSION_ACTION,
                      action, out);
}
int sophia_service_encode_power_action(uint64_t epoch, uint64_t submission,
                                       uint64_t target, unsigned action,
                                       unsigned char out[48]) {
  return encode_start(epoch, submission, target, SOPHIA_SERVICE_POWER_ACTION,
                      action, out);
}
int sophia_service_encode_result(uint64_t epoch, uint64_t submission,
                                 uint64_t action_id, unsigned result,
                                 unsigned char out[48]) {
  if (!epoch || !submission || !action_id || !out ||
      result < SOPHIA_SERVICE_DONE || result > SOPHIA_SERVICE_FAILED)
    return -1;
  header(out, SOPHIA_SERVICE_OUTCOME_BYTES, SOPHIA_SERVICE_ACTION_OUTCOME,
         epoch, submission);
  put(out + HEADER, action_id, 8);
  put(out + HEADER + 8, result, 2);
  return 0;
}
int sophia_service_encode_submit(uint64_t epoch, uint64_t submission,
                                 uint32_t length, unsigned char out[24]) {
  if (!epoch || !submission || length < 40 ||
      length > SOPHIA_SERVICE_RECORD_BYTES || !out)
    return -1;
  put(out, epoch, 8);
  put(out + 8, submission, 8);
  put(out + 16, length, 8);
  return 0;
}
int sophia_service_encode_ack(uint64_t epoch, uint64_t sequence,
                              unsigned char out[16]) {
  if (!epoch || !sequence || !out)
    return -1;
  put(out, epoch, 8);
  put(out + 8, sequence, 8);
  return 0;
}
