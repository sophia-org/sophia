/* Sophia's golden records, and one-byte changes that must be refused. The
 * Rust SDK reads the same refusals.tsv. */
#include "sophia_service_files.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>
#define EPOCH 7
struct record {
  char name[32];
  unsigned char bytes[128];
  size_t size;
};
static struct record records[32];
static size_t record_count;

static void load(void) {
  char line[512];
  FILE *f = fopen("spec/golden/sophia-service-files-v1.records", "r");
  assert(f);
  while (fgets(line, sizeof line, f)) {
    struct record *r = &records[record_count];
    char *hex = strchr(line, '|');
    unsigned byte;
    if (*line == '#')
      continue;
    assert(hex && (size_t)(hex - line) < sizeof r->name);
    memcpy(r->name, line, (size_t)(hex - line));
    for (++hex; sscanf(hex, "%2x", &byte) == 1; hex += 2)
      r->bytes[r->size++] = (unsigned char)byte;
    ++record_count;
  }
  fclose(f);
  assert(record_count == 29); /* A new record needs a check here. */
}
static const struct record *golden(const char *name) {
  size_t i;
  for (i = 0; i < record_count; ++i)
    if (!strcmp(records[i].name, name))
      return &records[i];
  assert(!"no such record");
  return NULL;
}
static int accepted(const char *name, const void *bytes, size_t size) {
  struct sophia_service_limits limits;
  struct sophia_service_facts facts;
  struct sophia_service_battery_facts battery;
  struct sophia_service_event event;
  uint64_t generation;
  if (!strcmp(name, "limits"))
    return !sophia_service_decode_limits(bytes, size, EPOCH, &limits);
  if (!strncmp(name, "system_", 7))
    return !sophia_service_decode_system(bytes, size, EPOCH, &generation,
                                         &facts);
  if (!strncmp(name, "battery_", 8) && strcmp(name, "battery_submitted") &&
      strcmp(name, "battery_published"))
    return !sophia_service_decode_battery(bytes, size, EPOCH, &generation,
                                          &battery);
  return !sophia_service_decode_event(bytes, size, EPOCH, &event);
}
static struct sophia_service_facts full(void) {
  struct sophia_service_facts f;
  memset(&f, 0, sizeof f);
  f.state = SOPHIA_SERVICE_AVAILABLE;
  f.present = 15;
  f.cpu_busy_permille = 375;
  f.logical_cpus = 12;
  f.memory_total_bytes = (uint64_t)24 << 30;
  f.memory_used_bytes = (uint64_t)16 << 30;
  f.swap_total_bytes = (uint64_t)2 << 30;
  f.swap_used_bytes = 1 << 20;
  return f;
}
static int equal(const struct sophia_service_facts *a,
                 const struct sophia_service_facts *b) {
  return a->state == b->state && a->present == b->present &&
         a->cpu_busy_permille == b->cpu_busy_permille &&
         a->logical_cpus == b->logical_cpus &&
         a->memory_total_bytes == b->memory_total_bytes &&
         a->memory_used_bytes == b->memory_used_bytes &&
         a->swap_total_bytes == b->swap_total_bytes &&
         a->swap_used_bytes == b->swap_used_bytes;
}
static void system_is(const char *name, struct sophia_service_facts want) {
  const struct record *r = golden(name);
  struct sophia_service_facts got;
  uint64_t generation;
  assert(!sophia_service_decode_system(r->bytes, r->size, EPOCH, &generation,
                                       &got));
  assert(generation == 6 && equal(&got, &want));
}
static struct sophia_service_event event(const char *name, unsigned kind) {
  const struct record *r = golden(name);
  struct sophia_service_event e;
  assert(!sophia_service_decode_event(r->bytes, r->size, EPOCH, &e));
  assert(e.kind == kind && e.sequence == 13);
  return e;
}
static void snapshot_is(const char *name, struct sophia_service_facts facts) {
  const struct record *r = golden(name);
  unsigned char out[88];
  assert(!sophia_service_encode_snapshot(EPOCH, 11, 3, &facts, out));
  assert(r->size == sizeof out && !memcmp(out, r->bytes, sizeof out));
}
static struct sophia_service_battery_facts charge(void) {
  struct sophia_service_battery_facts f = {0};
  f.state = SOPHIA_SERVICE_AVAILABLE;
  f.present = 15;
  f.charge_permille = 805;
  f.flow = SOPHIA_SERVICE_DISCHARGING;
  f.time_left_seconds = 9240;
  return f;
}
static void battery_is(const char *name,
                       struct sophia_service_battery_facts want) {
  const struct record *r = golden(name);
  struct sophia_service_battery_facts got;
  uint64_t generation;
  assert(!sophia_service_decode_battery(r->bytes, r->size, EPOCH, &generation,
                                        &got));
  assert(generation == 6 && got.state == want.state &&
         got.present == want.present &&
         got.charge_permille == want.charge_permille && got.flow == want.flow &&
         got.external_power == want.external_power &&
         got.time_left_seconds == want.time_left_seconds);
}
static void battery_snapshot_is(const char *name,
                                struct sophia_service_battery_facts facts) {
  const struct record *r = golden(name);
  unsigned char out[64];
  assert(!sophia_service_encode_battery_snapshot(EPOCH, 11, 3, &facts, out));
  assert(r->size == sizeof out && !memcmp(out, r->bytes, sizeof out));
}
static void battery_records_match(void) {
  struct sophia_service_battery_facts f = charge(), none = {0};
  struct sophia_service_event e;
  battery_is("battery_available", f);
  battery_snapshot_is("battery_snapshot", f);
  f.present = 7;
  f.flow = SOPHIA_SERVICE_HOLDING;
  f.external_power = 1;
  f.time_left_seconds = 0;
  battery_is("battery_holding", f);
  none.state = SOPHIA_SERVICE_WAITING;
  battery_is("battery_waiting", none);
  none.state = SOPHIA_SERVICE_UNSUPPORTED;
  battery_is("battery_unsupported", none);
  battery_snapshot_is("battery_snapshot_unsupported", none);

  e = event("negotiated_battery_provider", SOPHIA_SERVICE_NEGOTIATED);
  assert(e.revision == 2 && e.profile == SOPHIA_SERVICE_PROVIDER &&
         e.service == SOPHIA_SERVICE_BATTERY);
  e = event("negotiated_reader_2", SOPHIA_SERVICE_NEGOTIATED);
  assert(e.revision == 2 && e.profile == SOPHIA_SERVICE_READER && !e.service);
  e = event("battery_submitted", SOPHIA_SERVICE_SUBMITTED);
  assert(e.submission == 11 && e.candidate_kind == 258);
  e = event("battery_published", SOPHIA_SERVICE_OBJECT_PUBLISHED);
  assert(e.service == SOPHIA_SERVICE_BATTERY && e.generation == 6 &&
         e.qid_path == 91);
}
static void golden_records_match(void) {
  struct sophia_service_facts none = {0}, facts;
  struct sophia_service_limits limits;
  struct sophia_service_event e;
  unsigned char out[40];
  const struct record *r = golden("limits");
  assert(!sophia_service_decode_limits(r->bytes, r->size, EPOCH, &limits));
  assert(limits.assembly_timeout_ms == 12000 &&
         limits.ack_progress_timeout_ms == 2000);
  system_is("system_available", full());
  none.state = SOPHIA_SERVICE_WAITING;
  system_is("system_waiting", none);
  snapshot_is("snapshot_waiting", none);
  none.state = SOPHIA_SERVICE_UNSUPPORTED;
  system_is("system_unsupported", none);
  snapshot_is("snapshot_unsupported", none);
  snapshot_is("snapshot_full", full());
  facts = full();
  facts.present = 14;
  facts.cpu_busy_permille = 0;
  facts.swap_total_bytes = facts.swap_used_bytes = 0;
  snapshot_is("snapshot_first", facts);

  e = event("negotiated_provider", SOPHIA_SERVICE_NEGOTIATED);
  assert(e.revision == 1 && e.profile == SOPHIA_SERVICE_PROVIDER &&
         e.service == SOPHIA_SERVICE_SYSTEM);
  e = event("negotiated_reader", SOPHIA_SERVICE_NEGOTIATED);
  assert(e.revision == 1 && e.profile == SOPHIA_SERVICE_READER);
  event("refused", SOPHIA_SERVICE_REFUSED);
  e = event("submitted", SOPHIA_SERVICE_SUBMITTED);
  assert(e.submission == 11 && e.candidate_kind == 257);
  e = event("object_published", SOPHIA_SERVICE_OBJECT_PUBLISHED);
  assert(e.service == SOPHIA_SERVICE_SYSTEM && e.generation == 6 &&
         e.qid_path == 90);
  e = event("demand_active", SOPHIA_SERVICE_DEMAND);
  assert(e.generation == 3 && e.active == 1);
  e = event("demand_inactive", SOPHIA_SERVICE_DEMAND);
  assert(e.generation == 4 && !e.active);

  assert(!sophia_service_encode_negotiate(EPOCH, 11, out));
  assert(!memcmp(out, golden("negotiate_2")->bytes, 40));
  assert(!sophia_service_encode_submit(EPOCH, 11, 88, out));
  assert(!memcmp(out, golden("submit")->bytes, 24));
  assert(!sophia_service_encode_ack(EPOCH, 13, out));
  assert(!memcmp(out, golden("ack")->bytes, 16));
}
static void changed_and_shortened_records_are_refused(void) {
  char line[128], name[32];
  unsigned at, value, cases = 0;
  size_t i, size;
  FILE *f = fopen("src/tests/service_refusals.tsv", "r");
  assert(f);
  while (fgets(line, sizeof line, f)) {
    struct record copy;
    if (*line == '#')
      continue;
    assert(sscanf(line, "%31s %x %x", name, &at, &value) == 3);
    copy = *golden(name);
    assert(accepted(name, copy.bytes, copy.size));
    assert(at < copy.size && copy.bytes[at] != value);
    copy.bytes[at] = (unsigned char)value;
    if (accepted(name, copy.bytes, copy.size)) {
      fprintf(stderr, "accepted: %s", line);
      assert(0);
    }
    ++cases;
  }
  fclose(f);
  assert(cases == 90);
  for (i = 0; i < record_count; ++i)
    for (size = 0; size < records[i].size; ++size)
      assert(!accepted(records[i].name, records[i].bytes, size));
}
static int encodes(struct sophia_service_facts facts) {
  unsigned char out[88];
  return !sophia_service_encode_snapshot(EPOCH, 1, 1, &facts, out);
}
static void values_outside_the_contract_are_not_encoded(void) {
  struct sophia_service_facts f = full();
  unsigned char out[88];
  assert(encodes(f));
  f.present = 0;
  assert(!encodes(f)); /* No fact, and values without their bits. */
  f = full();
  f.cpu_busy_permille = 1001;
  assert(!encodes(f));
  f = full();
  f.logical_cpus = 0;
  assert(!encodes(f));
  f = full();
  f.memory_total_bytes = f.memory_used_bytes = 0;
  assert(!encodes(f));
  f = full();
  f.memory_used_bytes = f.memory_total_bytes + 1;
  assert(!encodes(f));
  f = full();
  f.swap_used_bytes = f.swap_total_bytes + 1;
  assert(!encodes(f));
  f = full();
  f.present = 7;
  assert(!encodes(f));
  f = full();
  f.state = SOPHIA_SERVICE_WAITING;
  assert(!encodes(f));
  f = full();
  assert(sophia_service_encode_snapshot(EPOCH, 1, 0, &f, out));
  assert(sophia_service_encode_negotiate(0, 1, out));
  assert(sophia_service_encode_negotiate(1, 0, out));
  assert(sophia_service_encode_submit(1, 1, 39, out));
  assert(sophia_service_encode_submit(1, 1, 1025, out));
  assert(sophia_service_encode_ack(1, 0, out));
}
static int encodes_battery(struct sophia_service_battery_facts facts) {
  unsigned char out[64];
  return !sophia_service_encode_battery_snapshot(EPOCH, 1, 1, &facts, out);
}
static void battery_values_outside_the_contract_are_not_encoded(void) {
  struct sophia_service_battery_facts f = charge();
  unsigned char out[64];
  assert(encodes_battery(f));
  assert(sophia_service_encode_battery_snapshot(EPOCH, 1, 0, &f, out));
  f.present = 0;
  assert(!encodes_battery(f));
  f = charge();
  f.charge_permille = 1001;
  assert(!encodes_battery(f));
  f = charge();
  f.flow = SOPHIA_SERVICE_FULL;
  assert(!encodes_battery(f)); /* Nothing is left to wait for. */
  f = charge();
  f.flow = 0;
  assert(!encodes_battery(f));
  f = charge();
  f.external_power = 2;
  assert(!encodes_battery(f));
  f = charge();
  f.state = SOPHIA_SERVICE_WAITING;
  assert(!encodes_battery(f));
}
static int api(const char *line, unsigned profile, uint64_t *epoch) {
  return sophia_service_decode_api(line, strlen(line), (uint16_t)profile,
                                   epoch);
}
static void the_api_line_is_exact(void) {
  static const char *const epochs[] = {"", "0", "07", "+7",
                                       "18446744073709551616"};
  const char *reader =
      "sophia-service-files version=1 role=reader epoch=7 fd_transfer=none\n";
  char line[128];
  uint64_t epoch = 0;
  size_t i;
  assert(!api(reader, SOPHIA_SERVICE_READER, &epoch) && epoch == 7);
  assert(api(reader, SOPHIA_SERVICE_PROVIDER, &epoch));
  assert(api(reader, 3, &epoch));
  for (i = 0; i < sizeof epochs / sizeof *epochs; ++i) {
    snprintf(line, sizeof line,
             "sophia-service-files version=1 role=reader epoch=%s "
             "fd_transfer=none\n",
             epochs[i]);
    assert(api(line, SOPHIA_SERVICE_READER, &epoch));
  }
  assert(sophia_service_decode_api(reader, strlen(reader) - 1,
                                   SOPHIA_SERVICE_READER, &epoch));
  assert(epoch == 7); /* A failure leaves the output alone. */
}
int main(void) {
  load();
  golden_records_match();
  battery_records_match();
  changed_and_shortened_records_are_refused();
  values_outside_the_contract_are_not_encoded();
  battery_values_outside_the_contract_are_not_encoded();
  the_api_line_is_exact();
  return 0;
}
