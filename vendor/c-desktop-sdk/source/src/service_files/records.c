#include "../sophia_service_files.h"
#include <string.h>
enum { HEADER = 32, LIMITS = 1, SYSTEM = 2, ALL_FACTS = 15 };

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
  case SOPHIA_SERVICE_DEMAND:
    length = 16;
    break;
  case SOPHIA_SERVICE_OBJECT_PUBLISHED:
    length = 24;
    break;
  case LIMITS:
    length = 32;
    break;
  case SYSTEM:
    length = 56;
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
    e.profile = (uint16_t)get(p + 2, 2);
    /* A provider names its one service, `system`. A reader names none. */
    if (get(p, 2) != 1 || get(p + 6, 2) ||
        (e.profile != SOPHIA_SERVICE_PROVIDER &&
         e.profile != SOPHIA_SERVICE_READER) ||
        get(p + 4, 2) != (e.profile == SOPHIA_SERVICE_PROVIDER))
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
        (e.candidate_kind != SOPHIA_SERVICE_NEGOTIATE &&
         e.candidate_kind != SOPHIA_SERVICE_SYSTEM_SNAPSHOT))
      return -1;
    break;
  case SOPHIA_SERVICE_OBJECT_PUBLISHED:
    e.generation = get(p + 8, 8);
    e.qid_path = get(p + 16, 8);
    if (get(p, 8) != SYSTEM || !e.generation || !e.qid_path)
      return -1;
    break;
  case SOPHIA_SERVICE_DEMAND:
    e.generation = get(p, 8);
    e.active = (uint16_t)get(p + 8, 2);
    if (!e.generation || e.active > 1 || get(p + 10, 6))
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
  put(out + HEADER + 2, 1, 2);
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
