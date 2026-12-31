/* Sophia's golden records, and one-byte changes that must be refused. The
 * Rust SDK reads the same refusals.tsv. */
#include "sophia_service_files.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>
#define EPOCH 7
struct record {
  char name[32];
  unsigned char bytes[976];
  size_t size;
};
static struct record records[80];
static size_t record_count;

static void load(void) {
  char line[2048];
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
  assert(record_count == 76); /* A new record needs a check here. */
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
  struct sophia_service_volume_facts volume;
  struct sophia_service_network_facts network;
  struct sophia_service_choices choices;
  struct sophia_service_contents contents;
  struct sophia_service_event event;
  uint64_t generation, target;
  if (!strcmp(name, "limits"))
    return !sophia_service_decode_limits(bytes, size, EPOCH, &limits);
  if (!strncmp(name, "system_", 7))
    return !sophia_service_decode_system(bytes, size, EPOCH, &generation,
                                         &facts);
  if (!strncmp(name, "battery_", 8) && strcmp(name, "battery_submitted") &&
      strcmp(name, "battery_published"))
    return !sophia_service_decode_battery(bytes, size, EPOCH, &generation,
                                          &battery);
  if (!strcmp(name, "volume_available") || !strcmp(name, "volume_linked") ||
      !strcmp(name, "volume_waiting"))
    return !sophia_service_decode_volume(bytes, size, EPOCH, &generation,
                                         &target, &volume);
  if (!strncmp(name, "network_", 8) && strcmp(name, "network_published"))
    return !sophia_service_decode_network(bytes, size, EPOCH, &generation,
                                          &network);
  if (!strncmp(name, "session_", 8) && strcmp(name, "session_published"))
    return !sophia_service_decode_session(bytes, size, EPOCH, &generation,
                                          &target, &choices);
  if (!strncmp(name, "power_", 6) && strcmp(name, "power_published"))
    return !sophia_service_decode_power(bytes, size, EPOCH, &generation,
                                        &target, &choices);
  if ((!strncmp(name, "theme_", 6) && strcmp(name, "theme_published")) ||
      (!strncmp(name, "settings_", 9) && strcmp(name, "settings_published")))
    return !sophia_service_decode_contents(
        bytes, size, EPOCH,
        *name == 't' ? SOPHIA_SERVICE_THEME : SOPHIA_SERVICE_SETTINGS,
        &generation, &contents);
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
  /* The same record, offering four revisions more. */
  assert(out[34] == 6);
  out[34] = 2;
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
  assert(cases == 193);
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
static struct sophia_service_volume_facts sound(void) {
  struct sophia_service_volume_facts f;
  memset(&f, 0, sizeof f);
  f.state = SOPHIA_SERVICE_AVAILABLE;
  f.output.present = f.output.can_change = 7;
  f.output.default_device = 5;
  f.output.level_permille = 420;
  f.output.device_count = 2;
  f.output.devices[0].id = 4;
  strcpy(f.output.devices[0].name, "Speakers");
  f.output.devices[1].id = 5;
  strcpy(f.output.devices[1].name, "\xc3\x89" "couteurs");
  f.input.present = SOPHIA_SERVICE_DEFAULT;
  f.input.default_device = 5;
  f.input.device_count = 1;
  f.input.devices[0].id = 5;
  strcpy(f.input.devices[0].name, "Microphone");
  return f;
}
static int same_endpoint(const struct sophia_service_endpoint *a,
                         const struct sophia_service_endpoint *b) {
  size_t i;
  for (i = 0; i < SOPHIA_SERVICE_VOLUME_DEVICES; ++i)
    if (a->devices[i].id != b->devices[i].id ||
        strcmp(a->devices[i].name, b->devices[i].name))
      return 0;
  return a->present == b->present && a->can_change == b->can_change &&
         a->default_device == b->default_device &&
         a->level_permille == b->level_permille && a->muted == b->muted &&
         a->device_count == b->device_count;
}
static void volume_is(const char *name,
                      struct sophia_service_volume_facts want) {
  const struct record *r = golden(name);
  struct sophia_service_volume_facts got;
  uint64_t generation, target;
  assert(!sophia_service_decode_volume(r->bytes, r->size, EPOCH, &generation,
                                       &target, &got));
  assert(generation == 6 && target == 2 && got.state == want.state &&
         got.linked == want.linked &&
         same_endpoint(&got.output, &want.output) &&
         same_endpoint(&got.input, &want.input));
}
static void volume_snapshot_is(const char *name,
                               struct sophia_service_volume_facts f) {
  const struct record *r = golden(name);
  unsigned char out[976];
  assert(!sophia_service_encode_volume_snapshot(EPOCH, 11, 3, &f, out));
  assert(r->size == sizeof out && !memcmp(out, r->bytes, sizeof out));
}
static struct sophia_service_action change(unsigned kind, unsigned value) {
  struct sophia_service_action a;
  memset(&a, 0, sizeof a);
  a.change = (uint16_t)kind;
  a.direction = SOPHIA_SERVICE_OUTPUT;
  a.device = 5;
  a.value = (uint16_t)value;
  return a;
}
static void action_is(const char *name, struct sophia_service_action a) {
  const struct record *r = golden(name);
  unsigned char out[56];
  assert(!sophia_service_encode_action(EPOCH, 11, 2, &a, out));
  assert(r->size == sizeof out && !memcmp(out, r->bytes, sizeof out));
}
static void volume_records_match(void) {
  struct sophia_service_volume_facts f = sound(), none;
  struct sophia_service_event e;
  unsigned char out[48];
  volume_is("volume_available", f);
  volume_snapshot_is("volume_snapshot", f);
  f.linked = 1;
  volume_is("volume_linked", f);
  memset(&none, 0, sizeof none);
  none.state = SOPHIA_SERVICE_WAITING;
  volume_is("volume_waiting", none);
  none.state = SOPHIA_SERVICE_UNSUPPORTED;
  volume_snapshot_is("volume_snapshot_unsupported", none);
  action_is("set_level", change(SOPHIA_SERVICE_SET_LEVEL, 375));
  action_is("set_mute", change(SOPHIA_SERVICE_SET_MUTE, 1));
  action_is("set_default", change(SOPHIA_SERVICE_SET_DEFAULT, 0));
  assert(!sophia_service_encode_result(EPOCH, 11, 2, SOPHIA_SERVICE_DONE, out));
  assert(!memcmp(out, golden("outcome_done")->bytes, sizeof out));

  e = event("negotiated_volume_provider", SOPHIA_SERVICE_NEGOTIATED);
  assert(e.revision == 3 && e.service == SOPHIA_SERVICE_VOLUME);
  e = event("volume_published", SOPHIA_SERVICE_OBJECT_PUBLISHED);
  assert(e.service == SOPHIA_SERVICE_VOLUME && e.generation == 6 &&
         e.qid_path == 92);
  e = event("perform", SOPHIA_SERVICE_PERFORM);
  assert(e.action_id == 2 && e.action.change == SOPHIA_SERVICE_SET_LEVEL &&
         e.action.direction == SOPHIA_SERVICE_OUTPUT && e.action.device == 5 &&
         e.action.value == 375);
  e = event("result_unknown", SOPHIA_SERVICE_ACTION_RESULT);
  assert(e.submission == 11 && e.result == SOPHIA_SERVICE_NOT_KNOWN);
}
static int encodes_volume(const struct sophia_service_volume_facts *f) {
  unsigned char out[976];
  return !sophia_service_encode_volume_snapshot(EPOCH, 1, 1, f, out);
}
static int names_a_device(const char *name) {
  struct sophia_service_volume_facts f = sound();
  memset(f.input.devices[0].name, 0, sizeof f.input.devices[0].name);
  memcpy(f.input.devices[0].name, name, strlen(name));
  return encodes_volume(&f);
}
static void volume_values_outside_the_contract_are_not_encoded(void) {
  struct sophia_service_volume_facts f = sound();
  struct sophia_service_action a = change(SOPHIA_SERVICE_SET_LEVEL, 1000);
  unsigned char out[56];
  assert(encodes_volume(&f));
#define REFUSES(edit)                                                          \
  do {                                                                         \
    f = sound();                                                               \
    edit;                                                                      \
    assert(!encodes_volume(&f));                                               \
  } while (0)
  REFUSES(f.output.device_count = f.input.device_count = 0);
  REFUSES(f.state = SOPHIA_SERVICE_WAITING);
  REFUSES(f.output.level_permille = 1001);
  REFUSES(f.output.muted = 2);
  REFUSES(f.output.default_device = 9);
  REFUSES(f.output.present = 3; f.output.default_device = 0);
  REFUSES(f.output.present = 6);
  REFUSES(f.output.devices[0].id = 5);
  REFUSES(f.output.devices[0].id = 0);
  REFUSES(f.output.device_count = 9);
  REFUSES(f.input.can_change = SOPHIA_SERVICE_LEVEL);
  REFUSES(f.input.can_change = SOPHIA_SERVICE_MUTED);
  REFUSES(f.linked = 1; f.output.default_device = 4);
#undef REFUSES
  assert(names_a_device("Mic \xe2\x82\xac \xf0\x9f\x8e\xa4"));
  assert(!names_a_device("") && !names_a_device("a\nb"));
  assert(!names_a_device("\xc2\x85") && !names_a_device("\x7f"));
  assert(!names_a_device("\xc0\xaf") && !names_a_device("\xc3"));
  assert(!names_a_device("\xed\xa0\x80") && !names_a_device("\xf5\x80\x80\x80"));
  assert(!names_a_device("1234567890123456789012345678901234567890123456789"));

  assert(!sophia_service_encode_action(EPOCH, 1, 1, &a, out));
  a.value = 1001;
  assert(sophia_service_encode_action(EPOCH, 1, 1, &a, out));
  a = change(SOPHIA_SERVICE_SET_DEFAULT, 0);
  a.device = 0;
  assert(sophia_service_encode_action(EPOCH, 1, 1, &a, out));
  assert(sophia_service_encode_result(EPOCH, 1, 1, SOPHIA_SERVICE_NOT_KNOWN,
                                      out));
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
static void network_is(const char *name,
                       struct sophia_service_network_facts want) {
  const struct record *r = golden(name);
  struct sophia_service_network_facts got;
  uint64_t generation;
  assert(!sophia_service_decode_network(r->bytes, r->size, EPOCH, &generation,
                                        &got));
  assert(generation == 6 && got.state == want.state &&
         got.connection == want.connection && got.present == want.present &&
         got.received_bytes_per_second == want.received_bytes_per_second &&
         got.sent_bytes_per_second == want.sent_bytes_per_second);
}
static void network_snapshot_is(const char *name,
                                struct sophia_service_network_facts f) {
  const struct record *r = golden(name);
  unsigned char out[72];
  assert(!sophia_service_encode_network_snapshot(EPOCH, 11, 3, &f, out));
  assert(r->size == sizeof out && !memcmp(out, r->bytes, sizeof out));
}
static void network_records_match(void) {
  struct sophia_service_network_facts moving = {0}, f = {0};
  struct sophia_service_event e;
  unsigned char out[72];
  moving.state = SOPHIA_SERVICE_AVAILABLE;
  moving.connection = SOPHIA_SERVICE_WIFI;
  moving.present = SOPHIA_SERVICE_RECEIVED | SOPHIA_SERVICE_SENT;
  moving.received_bytes_per_second = 5u << 20;
  network_is("network_available", moving);
  network_snapshot_is("network_snapshot", moving);
  f.state = SOPHIA_SERVICE_WAITING;
  network_is("network_waiting", f);
  network_snapshot_is("network_snapshot_waiting", f);
  f.state = SOPHIA_SERVICE_UNSUPPORTED;
  network_is("network_unsupported", f);
  f.state = SOPHIA_SERVICE_AVAILABLE;
  f.connection = SOPHIA_SERVICE_WIRED;
  network_snapshot_is("network_snapshot_first", f);
  f.connection = SOPHIA_SERVICE_DISCONNECTED;
  network_is("network_disconnected", f);
  /* Without a connection nothing moves, not even at zero. */
  f.present = SOPHIA_SERVICE_SENT;
  assert(sophia_service_encode_network_snapshot(EPOCH, 1, 1, &f, out));
  assert(sophia_service_encode_network_snapshot(EPOCH, 1, 0, &moving, out));

  e = event("negotiated_network_provider", SOPHIA_SERVICE_NEGOTIATED);
  assert(e.revision == 4 && e.service == SOPHIA_SERVICE_NETWORK);
  e = event("network_published", SOPHIA_SERVICE_OBJECT_PUBLISHED);
  assert(e.service == SOPHIA_SERVICE_NETWORK && e.generation == 6 &&
         e.qid_path == 93);
}
static void choices_are(const char *name, unsigned state, unsigned can_start) {
  const struct record *r = golden(name);
  struct sophia_service_choices got;
  uint64_t generation, target;
  assert(!(*name == 's' ? sophia_service_decode_session
                        : sophia_service_decode_power)(
      r->bytes, r->size, EPOCH, &generation, &target, &got));
  assert(generation == 6 && target == 2 && got.state == state &&
         got.can_start == can_start);
}
static void starts(const char *name, unsigned action) {
  const struct record *r = golden(name);
  int power = !strcmp(name, "restart") || !strcmp(name, "shut_down");
  unsigned char out[48];
  assert(!(power ? sophia_service_encode_power_action
                 : sophia_service_encode_session_action)(EPOCH, 11, 2, action,
                                                         out));
  assert(r->size == sizeof out && !memcmp(out, r->bytes, sizeof out));
}
static void power_snapshot_is(const char *name, unsigned state,
                              unsigned can_start) {
  const struct record *r = golden(name);
  struct sophia_service_choices f = {0};
  unsigned char out[64];
  f.state = (uint16_t)state;
  f.can_start = can_start;
  assert(!sophia_service_encode_power_snapshot(EPOCH, 11, 3, &f, out));
  assert(r->size == sizeof out && !memcmp(out, r->bytes, sizeof out));
}
static void session_and_power_records_match(void) {
  struct sophia_service_choices f = {SOPHIA_SERVICE_WAITING, 1};
  struct sophia_service_event e;
  unsigned char out[64];
  choices_are("session_available", SOPHIA_SERVICE_AVAILABLE,
              SOPHIA_SERVICE_LOCK | SOPHIA_SERVICE_LOG_OUT);
  choices_are("session_none", SOPHIA_SERVICE_AVAILABLE, 0);
  choices_are("session_waiting", SOPHIA_SERVICE_WAITING, 0);
  choices_are("power_available", SOPHIA_SERVICE_AVAILABLE,
              SOPHIA_SERVICE_SHUT_DOWN);
  choices_are("power_waiting", SOPHIA_SERVICE_WAITING, 0);
  choices_are("power_unsupported", SOPHIA_SERVICE_UNSUPPORTED, 0);
  power_snapshot_is("power_snapshot", SOPHIA_SERVICE_AVAILABLE,
                    SOPHIA_SERVICE_SHUT_DOWN);
  power_snapshot_is("power_snapshot_none", SOPHIA_SERVICE_AVAILABLE, 0);
  power_snapshot_is("power_snapshot_unsupported", SOPHIA_SERVICE_UNSUPPORTED,
                    0);
  starts("lock", SOPHIA_SERVICE_LOCK);
  starts("log_out", SOPHIA_SERVICE_LOG_OUT);
  starts("restart", SOPHIA_SERVICE_RESTART);
  starts("shut_down", SOPHIA_SERVICE_SHUT_DOWN);
  /* Nothing can start while the state is not known. */
  assert(sophia_service_encode_power_snapshot(EPOCH, 1, 1, &f, out));
  assert(sophia_service_encode_session_action(EPOCH, 1, 1, 0, out));
  assert(sophia_service_encode_power_action(EPOCH, 1, 1, 3, out));
  assert(sophia_service_encode_power_action(EPOCH, 1, 0, 1, out));

  e = event("negotiated_power_provider", SOPHIA_SERVICE_NEGOTIATED);
  assert(e.revision == 5 && e.service == SOPHIA_SERVICE_POWER);
  e = event("session_published", SOPHIA_SERVICE_OBJECT_PUBLISHED);
  assert(e.service == SOPHIA_SERVICE_SESSION && e.qid_path == 94);
  e = event("power_published", SOPHIA_SERVICE_OBJECT_PUBLISHED);
  assert(e.service == SOPHIA_SERVICE_POWER && e.qid_path == 95);
  e = event("perform_power", SOPHIA_SERVICE_PERFORM_POWER);
  assert(e.action_id == 2 && e.power_action == SOPHIA_SERVICE_SHUT_DOWN);
}
static void contents_are(const char *name, uint16_t service, unsigned state,
                         const char *bytes, size_t size) {
  const struct record *r = golden(name);
  struct sophia_service_contents got;
  uint64_t generation;
  int available = state == SOPHIA_SERVICE_AVAILABLE;
  assert(!sophia_service_decode_contents(r->bytes, r->size, EPOCH, service,
                                         &generation, &got));
  assert(generation == 6 && got.state == state && got.size == size &&
         got.version == (available ? 4 : 0) && !got.bytes == !available);
  assert(!size || !memcmp(got.bytes, bytes, size));
  /* It is not the other service's. */
  assert(sophia_service_decode_contents(r->bytes, r->size, EPOCH,
                                        (uint16_t)(15 - service), &generation,
                                        &got));
}
static void theme_and_settings_records_match(void) {
  static unsigned char record[SOPHIA_SERVICE_CONTENTS_RECORD_BYTES + 1];
  static const char theme[] = "accent \"#7aa2f7\"\n";
  struct sophia_service_contents got;
  struct sophia_service_event e;
  uint64_t generation;
  size_t size = SOPHIA_SERVICE_CONTENTS_RECORD_BYTES;
  contents_are("theme_available", SOPHIA_SERVICE_THEME,
               SOPHIA_SERVICE_AVAILABLE, theme, sizeof theme - 1);
  contents_are("theme_waiting", SOPHIA_SERVICE_THEME, SOPHIA_SERVICE_WAITING,
               NULL, 0);
  contents_are("settings_available", SOPHIA_SERVICE_SETTINGS,
               SOPHIA_SERVICE_AVAILABLE, "\0\377\n", 3);
  contents_are("settings_empty", SOPHIA_SERVICE_SETTINGS,
               SOPHIA_SERVICE_AVAILABLE, NULL, 0);
  contents_are("settings_waiting", SOPHIA_SERVICE_SETTINGS,
               SOPHIA_SERVICE_WAITING, NULL, 0);
  e = event("theme_published", SOPHIA_SERVICE_OBJECT_PUBLISHED);
  assert(e.service == SOPHIA_SERVICE_THEME && e.qid_path == 96);
  e = event("settings_published", SOPHIA_SERVICE_OBJECT_PUBLISHED);
  assert(e.service == SOPHIA_SERVICE_SETTINGS && e.qid_path == 97);
  e = event("negotiated_reader_6", SOPHIA_SERVICE_NEGOTIATED);
  assert(e.revision == 6 && e.profile == SOPHIA_SERVICE_READER);

  /* The largest contents, and one byte more with matching lengths. */
  memcpy(record, golden("theme_available")->bytes, 64);
  record[0] = 0x40, record[1] = 0, record[2] = 1;
  record[48] = 0, record[50] = 1;
  assert(!sophia_service_decode_contents(record, size, EPOCH,
                                         SOPHIA_SERVICE_THEME, &generation,
                                         &got));
  assert(got.size == SOPHIA_SERVICE_CONTENTS_BYTES);
  ++record[0], ++record[48];
  assert(sophia_service_decode_contents(record, size + 1, EPOCH,
                                        SOPHIA_SERVICE_THEME, &generation,
                                        &got));
}
int main(void) {
  load();
  golden_records_match();
  battery_records_match();
  volume_records_match();
  network_records_match();
  session_and_power_records_match();
  theme_and_settings_records_match();
  changed_and_shortened_records_are_refused();
  values_outside_the_contract_are_not_encoded();
  battery_values_outside_the_contract_are_not_encoded();
  volume_values_outside_the_contract_are_not_encoded();
  the_api_line_is_exact();
  return 0;
}
