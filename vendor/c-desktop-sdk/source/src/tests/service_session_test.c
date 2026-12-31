/* Both profiles against a scripted peer and a supplied clock. The Rust SDK's
 * tests/session.rs runs the same scenarios. */
#include "sophia_service_session.h"
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>
#define START 100u
#define DEADLINE 10000u
#define PROVIDER SOPHIA_SERVICE_PROVIDER
#define READER SOPHIA_SERVICE_READER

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
struct reading {
  unsigned tag, active;
  size_t offset, count;
};
/* The files of one connection, answered only when the test says so. */
struct peer {
  int fd;
  unsigned char input[16384];
  size_t used;
  struct {
    uint32_t fid;
    char name[16];
  } names[4]; /* The root is the fifth fid. */
  uint32_t iounit;
  char api[2001];
  unsigned answer_kind; /* What answers negotiation. */
  uint64_t answer;
  unsigned char journal[8192];
  size_t journal_size;
  uint64_t sequence;
  struct reading reading;
  unsigned char staged[976];
  size_t staged_size;
  /* Every candidate that reached `submit`, accepted or not. */
  unsigned char submitted[16][976];
  unsigned submissions;
  /* An error for each of the next submits. */
  uint32_t refusals[16];
  unsigned refusal_count, refused;
  /* `system`: its bytes, or the error an open gets. */
  unsigned char system[88], battery[64], volume[976], network[72];
  unsigned char session[64], power[64];
  unsigned char contents[2][SOPHIA_SERVICE_CONTENTS_RECORD_BYTES + 1];
  size_t contents_size[2];
  uint32_t contents_error[2];
  unsigned char pinned[SOPHIA_SERVICE_CONTENTS_RECORD_BYTES + 1];
  size_t pinned_size;
  uint32_t system_error, battery_error, volume_error, network_error;
  uint32_t session_error, power_error;
  struct reading stalled;
  unsigned stall, opens;
  uint64_t acknowledged;
  uint32_t ack_count;
};
struct rig {
  struct peer peer;
  struct sophia_9p_client wire;
  struct sophia_service_session session;
  unsigned char storage[4096 * 7];
  int fd;
  uint64_t now;
};
static struct rig R;

static void send_frame(struct peer *p, unsigned kind, unsigned tag,
                       const void *body, size_t size) {
  unsigned char out[4096];
  ssize_t sent;
  put(out, size + 7, 4);
  out[4] = (unsigned char)kind;
  put(out + 5, tag, 2);
  if (size)
    memcpy(out + 7, body, size);
  sent = write(p->fd, out, size + 7);
  assert(sent == (ssize_t)size + 7 || (sent < 0 && errno == EPIPE));
}
static void send_error(struct peer *p, unsigned tag, uint32_t error) {
  unsigned char out[4];
  put(out, error, 4);
  send_frame(p, 7, tag, out, 4);
}
static void send_slice(struct peer *p, struct reading r, const void *bytes,
                       size_t size) {
  unsigned char out[4096];
  size_t offset = r.offset < size ? r.offset : size;
  size_t count = r.count < size - offset ? r.count : size - offset;
  put(out, count, 4);
  memcpy(out + 4, (const unsigned char *)bytes + offset, count);
  send_frame(p, 117, r.tag, out, count + 4);
}
static void wake(struct peer *p) {
  if (p->reading.active && p->reading.offset < p->journal_size) {
    p->reading.active = 0;
    send_slice(p, p->reading, p->journal, p->journal_size);
  }
}
static size_t record(unsigned char *out, unsigned kind, uint64_t sequence,
                     const uint64_t *words, size_t count) {
  size_t i, size = 32 + 8 * count;
  memset(out, 0, 32);
  put(out, size, 4);
  put(out + 4, 1, 2);
  put(out + 6, kind, 2);
  put(out + 8, 7, 8);
  put(out + 24, sequence, 8);
  for (i = 0; i < count; ++i)
    put(out + 32 + 8 * i, words[i], 8);
  return size;
}
static void event(struct peer *p, unsigned kind, uint64_t a, uint64_t b,
                  uint64_t c, size_t count) {
  uint64_t words[3];
  words[0] = a;
  words[1] = b;
  words[2] = c;
  p->journal_size += record(p->journal + p->journal_size, kind, ++p->sequence,
                            words, count);
  wake(p);
}
static void demand(uint64_t generation, uint64_t active) {
  event(&R.peer, 32, generation, active, 0, 2);
}
static void announce(uint64_t generation) {
  event(&R.peer, 19, 2, generation, 90 + generation, 3);
}
static struct sophia_service_facts facts(unsigned state, unsigned busy) {
  struct sophia_service_facts f;
  memset(&f, 0, sizeof f);
  f.state = (uint16_t)state;
  f.present = state == SOPHIA_SERVICE_AVAILABLE ? SOPHIA_SERVICE_CPU_BUSY : 0;
  f.cpu_busy_permille = (uint16_t)busy;
  return f;
}
static struct sophia_service_facts busy(unsigned permille) {
  return facts(SOPHIA_SERVICE_AVAILABLE, permille);
}
static struct sophia_service_facts waiting(void) {
  return facts(SOPHIA_SERVICE_WAITING, 0);
}
static void set_system(uint64_t generation, struct sophia_service_facts f) {
  /* A snapshot has the same body, with the generation in the same place. */
  assert(!sophia_service_encode_snapshot(7, 1, generation, &f, R.peer.system));
  put(R.peer.system + 6, 2, 2);
  put(R.peer.system + 16, 0, 8);
  R.peer.system_error = 0;
}
static struct sophia_service_battery_facts charge(unsigned permille) {
  struct sophia_service_battery_facts f;
  memset(&f, 0, sizeof f);
  f.state = SOPHIA_SERVICE_AVAILABLE;
  f.present = SOPHIA_SERVICE_CHARGE | SOPHIA_SERVICE_FLOW;
  f.charge_permille = (uint16_t)permille;
  f.flow = SOPHIA_SERVICE_CHARGING;
  return f;
}
static void set_battery(uint64_t generation, unsigned permille) {
  struct sophia_service_battery_facts f = charge(permille);
  assert(!sophia_service_encode_battery_snapshot(7, 1, generation, &f,
                                                 R.peer.battery));
  put(R.peer.battery + 6, 3, 2);
  put(R.peer.battery + 16, 0, 8);
  R.peer.battery_error = 0;
  event(&R.peer, 19, 3, generation, 190 + generation, 3);
}
static const char *name_of(struct peer *p, uint32_t fid) {
  size_t i;
  for (i = 0; i < 4; ++i)
    if (p->names[i].fid == fid)
      return p->names[i].name;
  return "";
}
/* A service's bytes and the error an open gets, or NULL for another file. */
static const unsigned char *object(const struct peer *p, const char *name,
                                   size_t *size, uint32_t *error) {
  const struct {
    const char *name;
    const unsigned char *bytes;
    size_t size;
    uint32_t error;
  } all[] = {{"system", p->system, sizeof p->system, p->system_error},
             {"battery", p->battery, sizeof p->battery, p->battery_error},
             {"volume", p->volume, sizeof p->volume, p->volume_error},
             {"network", p->network, sizeof p->network, p->network_error},
             {"session", p->session, sizeof p->session, p->session_error},
             {"power", p->power, sizeof p->power, p->power_error},
             {"theme", p->contents[0], p->contents_size[0],
              p->contents_error[0]},
             {"settings", p->contents[1], p->contents_size[1],
              p->contents_error[1]}};
  size_t i;
  for (i = 0; i < sizeof all / sizeof *all; ++i)
    if (!strcmp(name, all[i].name)) {
      *size = all[i].size;
      *error = all[i].error;
      return all[i].bytes;
    }
  return NULL;
}
static void answer(struct peer *p, unsigned kind, unsigned tag,
                   const unsigned char *b, size_t size) {
  unsigned char out[32] = {0};
  const char *name = name_of(p, (uint32_t)get(b, 4));
  const unsigned char *bytes;
  struct reading r;
  uint32_t error;
  size_t i, length;
  r.tag = tag;
  r.active = 1;
  r.offset = r.count = 0;
  if (kind == 116 || kind == 118) {
    r.offset = (size_t)get(b + 4, 8);
    r.count = (size_t)get(b + 12, 4);
  }
  switch (kind) {
  case 100:
    send_frame(p, 101, tag, b, size);
    return;
  case 104:
    out[0] = 128;
    send_frame(p, 105, tag, out, 13);
    return;
  case 110:
    for (i = 0; i < 4 && p->names[i].fid; ++i)
      assert(p->names[i].fid != get(b + 4, 4));
    assert(i < 4 && size - 12 < sizeof p->names[i].name);
    p->names[i].fid = (uint32_t)get(b + 4, 4);
    memset(p->names[i].name, 0, sizeof p->names[i].name);
    memcpy(p->names[i].name, b + 12, size - 12);
    out[0] = 1;
    send_frame(p, 111, tag, out, 15);
    return;
  case 12:
    assert(get(b + 4, 4) ==
           (!strcmp(name, "transaction")                          ? 2u
            : !strcmp(name, "submit") || !strcmp(name, "ack")     ? 1u
                                                                  : 0u));
    if (!strcmp(name, "transaction"))
      p->staged_size = 0;
    bytes = object(p, name, &length, &error);
    if (bytes) {
      ++p->opens;
      if (error) {
        send_error(p, tag, error);
        return;
      }
      p->pinned_size = length;
      memcpy(p->pinned, bytes, length);
    }
    put(out + 13, p->iounit, 4);
    send_frame(p, 13, tag, out, 17);
    return;
  case 116:
    assert(!p->iounit || r.count <= p->iounit);
    if (!strcmp(name, "events")) {
      assert(!p->reading.active);
      p->reading = r;
      wake(p);
    } else if (object(p, name, &length, &error)) {
      if (p->stall)
        p->stalled = r;
      else
        send_slice(p, r, p->pinned, p->pinned_size);
    } else if (!strcmp(name, "api"))
      send_slice(p, r, p->api, strlen(p->api));
    else {
      static const uint64_t words[4] = {
          (uint64_t)64 << 32 | 1, (uint64_t)1024 << 32 | 4096,
          (uint64_t)2000 << 32 | 12000, (uint64_t)3000 << 32 | 1000};
      unsigned char limits[64];
      assert(!strcmp(name, "limits"));
      send_slice(p, r, limits, record(limits, 1, 0, words, 4));
    }
    return;
  case 118:
    b += 16;
    assert(size - 16 == r.count);
    if (!strcmp(name, "transaction")) {
      assert(r.offset == p->staged_size &&
             r.count <= sizeof p->staged - p->staged_size);
      memcpy(p->staged + p->staged_size, b, r.count);
      p->staged_size += r.count;
    } else if (!strcmp(name, "submit")) {
      unsigned candidate = (unsigned)get(p->staged + 6, 2);
      assert(get(b + 16, 8) == p->staged_size);
      assert(!memcmp(b + 8, p->staged + 16, 8));
      assert(p->submissions < 16);
      memcpy(p->submitted[p->submissions++], p->staged, sizeof p->staged);
      if (p->refused < p->refusal_count) {
        send_error(p, tag, p->refusals[p->refused++]);
        return;
      }
      event(p, 18, get(p->staged + 16, 8), candidate, 0, 2);
      if (candidate == 256)
        event(p, p->answer_kind, p->answer, 0, 0, 1);
    } else {
      uint64_t sequence = get(b + 8, 8);
      assert(!strcmp(name, "ack"));
      assert(sequence > p->acknowledged && sequence <= p->sequence);
      p->acknowledged = sequence;
      r.count = p->ack_count;
    }
    put(out, r.count, 4);
    send_frame(p, 119, tag, out, 4);
    return;
  case 120:
    for (i = 0; i < 4; ++i)
      if (p->names[i].fid == get(b, 4))
        p->names[i].fid = 0;
    send_frame(p, 121, tag, NULL, 0);
    return;
  default:
    assert(!"unexpected request");
  }
}
/* Answers every whole request received. Returns whether there was one. */
static int serve(struct peer *p) {
  int served = 0;
  ssize_t n;
  while ((n = read(p->fd, p->input + p->used, sizeof p->input - p->used)) > 0)
    p->used += (size_t)n;
  while (p->used >= 7) {
    size_t size = (size_t)get(p->input, 4);
    unsigned char frame[4096];
    if (p->used < size)
      break;
    assert(size <= sizeof frame);
    memcpy(frame, p->input, size);
    p->used -= size;
    memmove(p->input, p->input + size, p->used);
    answer(p, frame[4], (unsigned)get(frame + 5, 2), frame + 7, size - 7);
    served = 1;
  }
  return served;
}
static void wait_reply(struct sophia_9p_reply *reply, unsigned type) {
  do {
    assert(sophia_9p_service(&R.wire, 65536) >= 0);
    serve(&R.peer);
  } while (sophia_9p_peek(&R.wire, reply) == SOPHIA_9P_AGAIN);
  assert(reply->type == type);
  assert(!sophia_9p_consume(&R.wire, reply->handle));
}
static void finish(void) {
  if (R.fd > 0) {
    close(R.fd);
    close(R.peer.fd);
  }
  memset(&R, 0, sizeof R);
}
/* A peer whose defaults a test may change before `start`. */
static void setup(unsigned profile) {
  int fds[2];
  finish();
  assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, fds));
  assert(!fcntl(fds[0], F_SETFL, O_NONBLOCK));
  assert(!fcntl(fds[1], F_SETFL, O_NONBLOCK));
  R.fd = fds[0];
  R.peer.fd = fds[1];
  R.peer.system_error = R.peer.battery_error = R.peer.volume_error =
      R.peer.network_error = R.peer.session_error = R.peer.power_error = 11;
  R.peer.ack_count = 16;
  R.peer.answer_kind = 16;
  R.peer.answer =
      profile == PROVIDER ? (uint64_t)1 << 32 | 1u << 16 | 1 : 2u << 16 | 1;
  snprintf(R.peer.api, sizeof R.peer.api,
           "sophia-service-files version=1 role=%s epoch=7 fd_transfer=none\n",
           profile == PROVIDER ? "provider" : "reader");
}
static void start_as(unsigned profile, unsigned service) {
  struct sophia_9p_handle tag;
  struct sophia_9p_reply reply;
  uint32_t root;
  assert(sophia_9p_storage_bytes(4096, 3) <= sizeof R.storage);
  assert(!sophia_9p_init(&R.wire, R.fd, 4096, 3, 5, R.storage,
                         sizeof R.storage));
  assert(!sophia_9p_version(&R.wire, &tag));
  wait_reply(&reply, 101);
  assert(!sophia_9p_attach(&R.wire, "", "", &tag, &root));
  wait_reply(&reply, 105);
  R.now = START;
  assert(!sophia_service_init(&R.session, &R.wire, root, (uint16_t)profile,
                              (uint16_t)service, START, DEADLINE));
}
static void start(unsigned profile) {
  start_as(profile, profile == PROVIDER ? SOPHIA_SERVICE_SYSTEM : 0);
}
/* Runs both sides until neither has anything to do. */
static int settle(void) {
  unsigned quiet = 0;
  int e;
  while (quiet < 3) {
    quiet = serve(&R.peer) ? 0 : quiet + 1;
    e = sophia_service_dispatch(&R.session, R.now, 65536);
    if (e)
      return e;
  }
  return 0;
}
static int at(uint64_t now) {
  R.now = now;
  return settle();
}
static int publish(uint64_t generation, struct sophia_service_facts f) {
  return sophia_service_publish(&R.session, generation, &f, R.now);
}
static int demand_is(uint64_t generation, int active) {
  uint64_t g = 0;
  int a = -1;
  return sophia_service_demand(&R.session, &g, &a) && g == generation &&
         a == active;
}
static int publish_at_is(uint64_t when) {
  uint64_t value;
  return sophia_service_publish_at(&R.session, &value) && value == when;
}
static int never_publishes(void) {
  uint64_t value;
  return !sophia_service_publish_at(&R.session, &value);
}
static int wakes_at(uint64_t when) {
  uint64_t value;
  return sophia_service_next_wake(&R.session, &value) && value == when;
}
static int never_wakes(void) {
  uint64_t value;
  return !sophia_service_next_wake(&R.session, &value);
}
static int system_is(uint64_t generation, struct sophia_service_facts want) {
  struct sophia_service_facts f;
  uint64_t g;
  return sophia_service_system(&R.session, &g, &f) && g == generation &&
         f.state == want.state && f.present == want.present &&
         f.cpu_busy_permille == want.cpu_busy_permille;
}
static int system_hidden(void) {
  struct sophia_service_facts f;
  uint64_t g;
  return !sophia_service_system(&R.session, &g, &f);
}
static void ready(unsigned profile) {
  setup(profile);
  start(profile);
  assert(!settle());
  assert(sophia_service_ready(&R.session));
  assert(R.peer.acknowledged == 2 && never_wakes());
}

static void a_provider_publishes_only_while_demanded(void) {
  struct sophia_service_facts f = busy(375), empty = busy(0);
  unsigned char want[88];
  ready(PROVIDER);
  assert(!demand_is(0, 0) && never_publishes());
  assert(publish(1, busy(1)) == SOPHIA_SERVICE_STALE);

  demand(1, 1);
  assert(!settle());
  assert(demand_is(1, 1) && publish_at_is(0));
  empty.present = 0;
  assert(publish(1, empty) == SOPHIA_SERVICE_INVALID);
  assert(!publish(1, f));
  assert(sophia_service_outcome(&R.session) == SOPHIA_SERVICE_PENDING);
  assert(publish(1, busy(376)) == SOPHIA_SERVICE_BUSY);
  assert(!settle());
  assert(sophia_service_outcome(&R.session) == SOPHIA_SERVICE_ACCEPTED);
  assert(!sophia_service_encode_snapshot(7, 2, 1, &f, want));
  assert(!memcmp(R.peer.submitted[1], want, sizeof want));

  /* One interval between candidates, plus a millisecond of rounding. */
  assert(publish_at_is(START + 1001));
  assert(!at(START + 1000));
  assert(publish(1, busy(2)) == SOPHIA_SERVICE_BUSY);
  assert(!at(START + 1001));
  assert(!publish(1, waiting()));
  assert(!settle());

  demand(2, 0);
  assert(!settle());
  assert(demand_is(2, 0) && never_publishes());
  assert(publish(2, busy(3)) == SOPHIA_SERVICE_STALE);
  demand(5, 1);
  assert(!at(START + 5000));
  assert(publish(1, busy(3)) == SOPHIA_SERVICE_STALE);
  assert(!publish(5, facts(SOPHIA_SERVICE_UNSUPPORTED, 0)));
  assert(!settle());
  assert(sophia_service_outcome(&R.session) == SOPHIA_SERVICE_ACCEPTED);
  assert(R.peer.submissions == 4);
  assert(R.peer.acknowledged == R.peer.sequence);
}
static void refuse(unsigned count, uint32_t error) {
  unsigned i;
  R.peer.refused = 0;
  R.peer.refusal_count = count;
  for (i = 0; i < count; ++i)
    R.peer.refusals[i] = error;
}
static void a_refused_candidate_is_dropped_and_the_session_continues(void) {
  unsigned i;
  ready(PROVIDER);
  demand(1, 1);
  assert(!settle());
  refuse(1, 11);
  assert(!publish(1, busy(1)));
  assert(!settle());
  assert(sophia_service_outcome(&R.session) == SOPHIA_SERVICE_TOO_SOON);
  assert(publish_at_is(START + 1001));

  refuse(1, 116);
  assert(!at(START + 1001));
  assert(!publish(1, busy(2)));
  assert(!settle());
  assert(sophia_service_outcome(&R.session) == SOPHIA_SERVICE_STALE_DEMAND);
  /* The event has not arrived, but this demand is known to be over. */
  assert(demand_is(1, 0) && never_publishes());
  demand(3, 1);
  assert(!settle());
  assert(!publish(3, busy(3)));
  assert(!settle());
  assert(sophia_service_outcome(&R.session) == SOPHIA_SERVICE_ACCEPTED);
  /* Each attempt had its own number. */
  assert(R.peer.submissions == 4);
  for (i = 0; i < 4; ++i)
    assert(get(R.peer.submitted[i] + 16, 8) == i + 1);
}
static void a_reader_keeps_the_newest_object(void) {
  ready(READER);
  assert(system_hidden());
  set_system(1, waiting());
  announce(1);
  assert(!settle());
  assert(system_is(1, waiting()));

  /* The object can be newer than its announcement, which then needs no
   * read. */
  set_system(4, busy(4));
  announce(3);
  assert(!settle());
  assert(system_is(4, busy(4)));
  announce(4);
  assert(!settle());
  assert(R.peer.opens == 2);
  assert(publish(1, busy(1)) == SOPHIA_SERVICE_INVALID);
}
static void an_announcement_during_a_read_prompts_another(void) {
  ready(READER);
  set_system(1, busy(1));
  R.peer.stall = 1;
  announce(1);
  assert(!settle());
  set_system(2, waiting());
  announce(2);
  assert(!settle());
  R.peer.stall = 0;
  assert(R.peer.stalled.active);
  send_slice(&R.peer, R.peer.stalled, R.peer.pinned, R.peer.pinned_size);
  assert(!settle());
  assert(R.peer.opens == 2 && system_is(2, waiting()));
}
static void a_lock_hides_the_value(void) {
  ready(READER);
  set_system(1, busy(1));
  announce(1);
  assert(!settle());
  R.peer.system_error = 11;
  announce(2);
  assert(!settle());
  assert(system_hidden() && wakes_at(START + 10000));
  assert(!at(START + 9999));
  assert(R.peer.opens == 2);
  /* Without another announcement it looks again. */
  assert(!at(START + 10000));
  assert(R.peer.opens == 3);
  /* With one, it looks at once. */
  set_system(3, busy(3));
  announce(3);
  assert(!settle());
  assert(system_is(3, busy(3)) && never_wakes());
}
static void negotiation_waits_for_an_earlier_provider(void) {
  setup(PROVIDER);
  refuse(2, 11);
  start(PROVIDER);
  assert(!settle());
  assert(!sophia_service_ready(&R.session) && wakes_at(START + 50));
  assert(!at(START + 50));
  assert(!at(START + 100));
  assert(sophia_service_ready(&R.session));
  assert(R.peer.submissions == 3);
  assert(!memcmp(R.peer.submitted[0], R.peer.submitted[1], 40));
  assert(!memcmp(R.peer.submitted[0], R.peer.submitted[2], 40));
}
static void small_reads_and_writes_carry_the_same_records(void) {
  setup(PROVIDER);
  R.peer.iounit = 24;
  start(PROVIDER);
  assert(!settle());
  demand(1, 1);
  assert(!settle());
  assert(!publish(1, busy(9)));
  assert(!settle());
  assert(sophia_service_outcome(&R.session) == SOPHIA_SERVICE_ACCEPTED);
  setup(READER);
  R.peer.iounit = 24;
  start(READER);
  set_system(1, busy(9));
  assert(!settle());
  announce(1);
  assert(!settle());
  assert(system_is(1, busy(9)));
}
static void faulted(int want) {
  uint64_t generation;
  int active, e = settle();
  assert(e == want && R.session.error == want);
  /* Nothing learned earlier outlives the connection. */
  assert(system_hidden() && never_wakes() && never_publishes());
  assert(!sophia_service_demand(&R.session, &generation, &active));
  assert(!sophia_service_ready(&R.session));
  assert(sophia_service_dispatch(&R.session, R.now, 1) == want);
}
static void before_fault(unsigned profile) {
  ready(profile);
  set_system(2, busy(1));
  if (profile == READER)
    announce(2);
  else
    demand(2, 1);
  assert(!settle());
}
static void a_broken_or_unsupported_owner_ends_the_session(void) {
  setup(PROVIDER); /* Answers as a provider's files. */
  start(READER);
  faulted(SOPHIA_SERVICE_PROTOCOL);
  setup(READER);
  memset(R.peer.api, 'x', 2000);
  start(READER);
  faulted(SOPHIA_SERVICE_PROTOCOL);
  setup(READER);
  R.peer.answer = (uint64_t)1 << 32 | 1u << 16 | 1;
  start(READER);
  faulted(SOPHIA_SERVICE_PROTOCOL);
  setup(PROVIDER);
  R.peer.answer_kind = 17;
  R.peer.answer = 1;
  start(PROVIDER);
  faulted(SOPHIA_SERVICE_UNSUPPORTED_REVISION);
  setup(PROVIDER);
  refuse(1, 13);
  start(PROVIDER);
  faulted(SOPHIA_SERVICE_REMOTE);
  assert(R.session.remote_error == 13);
  setup(PROVIDER);
  R.peer.ack_count = 8;
  start(PROVIDER);
  faulted(SOPHIA_SERVICE_PROTOCOL);
  setup(PROVIDER);
  R.peer.iounit = 8;
  start(PROVIDER);
  faulted(SOPHIA_SERVICE_PROTOCOL);

  /* A gap in the sequence. */
  before_fault(PROVIDER);
  ++R.peer.sequence;
  demand(3, 0);
  faulted(SOPHIA_SERVICE_PROTOCOL);
  /* Another connection's epoch. */
  before_fault(PROVIDER);
  R.peer.reading.active = 0;
  demand(3, 0);
  R.peer.journal[R.peer.journal_size - 48 + 8] = 8;
  R.peer.reading.active = 1;
  wake(&R.peer);
  faulted(SOPHIA_SERVICE_PROTOCOL);
  before_fault(PROVIDER);
  demand(2, 0);
  faulted(SOPHIA_SERVICE_PROTOCOL);
  before_fault(PROVIDER);
  announce(3);
  faulted(SOPHIA_SERVICE_PROTOCOL);
  before_fault(READER);
  demand(3, 1);
  faulted(SOPHIA_SERVICE_PROTOCOL);
  before_fault(READER);
  announce(2);
  faulted(SOPHIA_SERVICE_PROTOCOL);
  /* An object older than the announcement that prompted the read. */
  before_fault(READER);
  announce(3);
  faulted(SOPHIA_SERVICE_PROTOCOL);
  /* A receipt nobody asked for. */
  before_fault(PROVIDER);
  event(&R.peer, 18, 2, 257, 0, 2);
  faulted(SOPHIA_SERVICE_PROTOCOL);
  before_fault(READER);
  assert(!shutdown(R.peer.fd, SHUT_RDWR));
  faulted(SOPHIA_SERVICE_WIRE);
}
static int publish_battery(struct sophia_service_battery_facts f) {
  return sophia_service_publish_battery(&R.session, 1, &f, R.now);
}
static void a_battery_provider_publishes_only_its_own_service(void) {
  struct sophia_service_battery_facts f = charge(805), empty = charge(0);
  unsigned char want[64];
  setup(PROVIDER); /* Session assigned another service. */
  start_as(PROVIDER, SOPHIA_SERVICE_BATTERY);
  faulted(SOPHIA_SERVICE_PROTOCOL);

  setup(PROVIDER);
  R.peer.answer = (uint64_t)2 << 32 | 1u << 16 | 2;
  start_as(PROVIDER, SOPHIA_SERVICE_BATTERY);
  assert(!settle());
  demand(1, 1);
  assert(!settle());
  assert(publish(1, busy(1)) == SOPHIA_SERVICE_INVALID);
  empty.present = 0;
  assert(publish_battery(empty) == SOPHIA_SERVICE_INVALID);
  assert(!publish_battery(f));
  assert(!settle());
  assert(sophia_service_outcome(&R.session) == SOPHIA_SERVICE_ACCEPTED);
  assert(!sophia_service_encode_battery_snapshot(7, 2, 1, &f, want));
  assert(!memcmp(R.peer.submitted[1], want, sizeof want));

  ready(PROVIDER);
  demand(1, 1);
  assert(!settle());
  assert(publish_battery(f) == SOPHIA_SERVICE_INVALID);
}
static int battery_is(uint64_t generation, unsigned permille) {
  struct sophia_service_battery_facts f;
  uint64_t g;
  return sophia_service_battery(&R.session, &g, &f) && g == generation &&
         f.state == SOPHIA_SERVICE_AVAILABLE && f.charge_permille == permille &&
         f.flow == SOPHIA_SERVICE_CHARGING;
}
static void a_reader_follows_two_services_separately(void) {
  struct sophia_service_battery_facts f;
  uint64_t g;
  setup(READER);
  R.peer.answer = 2u << 16 | 2;
  start(READER);
  assert(!settle());
  set_system(1, busy(1));
  announce(1);
  set_battery(1, 800);
  assert(!settle());
  assert(system_is(1, busy(1)) && battery_is(1, 800));

  /* One service's lock retry delays nothing else. */
  R.peer.system_error = 11;
  announce(2);
  assert(!settle());
  assert(system_hidden());
  set_battery(2, 801);
  assert(!settle());
  assert(battery_is(2, 801) && wakes_at(START + 10000));
  set_system(2, busy(2));
  assert(!at(START + 10000));
  assert(system_is(2, busy(2)) && never_wakes());
  /* Each service counts its own generations. */
  set_battery(2, 802);
  faulted(SOPHIA_SERVICE_PROTOCOL);
  assert(!sophia_service_battery(&R.session, &g, &f));
}
static struct sophia_service_network_facts wired(void) {
  struct sophia_service_network_facts f;
  memset(&f, 0, sizeof f);
  f.state = SOPHIA_SERVICE_AVAILABLE;
  f.connection = SOPHIA_SERVICE_WIRED;
  f.present = SOPHIA_SERVICE_RECEIVED;
  f.received_bytes_per_second = 2048;
  return f;
}
static void set_network(uint64_t generation,
                        struct sophia_service_network_facts f) {
  assert(!sophia_service_encode_network_snapshot(7, 1, generation, &f,
                                                 R.peer.network));
  put(R.peer.network + 6, 5, 2);
  put(R.peer.network + 16, 0, 8);
  R.peer.network_error = 0;
  event(&R.peer, 19, 5, generation, 390 + generation, 3);
}
static void network_facts_go_from_a_provider_to_a_reader(void) {
  struct sophia_service_network_facts f = wired(), got;
  unsigned char want[72];
  uint64_t g, when;
  setup(PROVIDER);
  R.peer.answer = (uint64_t)4 << 32 | 1u << 16 | 4;
  start_as(PROVIDER, SOPHIA_SERVICE_NETWORK);
  assert(!settle());
  demand(1, 1);
  assert(!settle());
  assert(publish(1, busy(1)) == SOPHIA_SERVICE_INVALID);
  assert(!sophia_service_publish_network(&R.session, 1, &f, START));
  assert(!settle());
  assert(sophia_service_outcome(&R.session) == SOPHIA_SERVICE_ACCEPTED);
  assert(!sophia_service_encode_network_snapshot(7, 2, 1, &f, want));
  assert(!memcmp(R.peer.submitted[1], want, sizeof want));
  assert(sophia_service_publish_at(&R.session, &when) && when == START + 1001);

  setup(READER);
  R.peer.answer = 2u << 16 | 4;
  start(READER);
  assert(!settle());
  set_network(1, f);
  assert(!settle());
  assert(sophia_service_network(&R.session, &g, &got) && g == 1 &&
         got.connection == SOPHIA_SERVICE_WIRED &&
         got.present == SOPHIA_SERVICE_RECEIVED &&
         got.received_bytes_per_second == 2048);
  memset(&f, 0, sizeof f);
  f.state = SOPHIA_SERVICE_WAITING;
  set_network(2, f);
  assert(!settle());
  assert(sophia_service_network(&R.session, &g, &got) && g == 2 &&
         got.state == SOPHIA_SERVICE_WAITING);
  /* A lock hides it. */
  set_network(3, wired());
  R.peer.network_error = 11;
  assert(!settle());
  assert(!sophia_service_network(&R.session, &g, &got));
}
static void
an_announcement_while_a_lock_refuses_the_read_is_not_delayed(void) {
  ready(READER);
  announce(1);
  /* The session has asked to open the object, and the answer is a refusal. */
  while (!R.peer.opens) {
    assert(!sophia_service_dispatch(&R.session, R.now, 65536));
    serve(&R.peer);
  }
  /* The unlock is announced before the refusal arrives. */
  set_system(2, busy(2));
  announce(2);
  assert(!settle());
  assert(system_is(2, busy(2)));
}
static void silence_from_the_owner_is_bounded(void) {
  setup(PROVIDER);
  refuse(9, 11);
  start(PROVIDER);
  assert(!settle());
  assert(!at(DEADLINE - 1));
  assert(at(DEADLINE) == SOPHIA_SERVICE_DEADLINE);

  ready(READER);
  set_system(1, busy(1));
  R.peer.stall = 1;
  announce(1);
  assert(!settle());
  assert(wakes_at(START + 3000));
  assert(sophia_service_dispatch(&R.session, START - 1, 1) ==
         SOPHIA_SERVICE_CLOCK);
  assert(!at(START + 2999));
  assert(at(START + 3000) == SOPHIA_SERVICE_DEADLINE);

  /* A quiet owner is not a silent one: nothing is owed. */
  ready(READER);
  assert(!at(START + 86400000u));
  sophia_service_close(&R.session);
  assert(R.session.error == SOPHIA_SERVICE_CLOSED);
}
static struct sophia_service_volume_facts sound(unsigned level) {
  struct sophia_service_volume_facts f;
  memset(&f, 0, sizeof f);
  f.state = SOPHIA_SERVICE_AVAILABLE;
  f.output.present = SOPHIA_SERVICE_LEVEL | SOPHIA_SERVICE_DEFAULT;
  f.output.can_change = SOPHIA_SERVICE_LEVEL;
  f.output.default_device = 5;
  f.output.level_permille = (uint16_t)level;
  f.output.device_count = 1;
  f.output.devices[0].id = 5;
  strcpy(f.output.devices[0].name, "Speakers");
  return f;
}
static const struct sophia_service_action set = {
    SOPHIA_SERVICE_SET_LEVEL, SOPHIA_SERVICE_OUTPUT, 5, 375};
static void set_volume(uint64_t generation, uint64_t target, unsigned level) {
  struct sophia_service_volume_facts f = sound(level);
  assert(!sophia_service_encode_volume_snapshot(7, 1, generation, &f,
                                                R.peer.volume));
  put(R.peer.volume + 6, 4, 2);
  put(R.peer.volume + 16, 0, 8);
  put(R.peer.volume + 56, target, 8);
  R.peer.volume_error = 0;
  event(&R.peer, 19, 4, generation, 290 + generation, 3);
}
static void ask(uint64_t id) {
  /* An action record has the same body as a Perform. */
  unsigned char out[56];
  assert(!sophia_service_encode_action(7, 1, id, &set, out));
  event(&R.peer, 33, get(out + 32, 8), get(out + 40, 8), get(out + 48, 8), 3);
}
static int performs(uint64_t want) {
  struct sophia_service_action a;
  uint64_t id;
  return sophia_service_perform(&R.session, &id, &a) && id == want &&
         a.change == set.change && a.direction == set.direction &&
         a.device == set.device && a.value == set.value;
}
static int performs_nothing(void) {
  struct sophia_service_action a;
  uint64_t id;
  return !sophia_service_perform(&R.session, &id, &a);
}
static void a_volume_provider_performs_each_action_once(void) {
  struct sophia_service_volume_facts f = sound(400);
  unsigned char want[48];
  setup(PROVIDER);
  R.peer.answer = (uint64_t)3 << 32 | 1u << 16 | 3;
  start_as(PROVIDER, SOPHIA_SERVICE_VOLUME);
  assert(!settle());
  demand(1, 1);
  assert(!settle());
  assert(!sophia_service_publish_volume(&R.session, 1, &f, START));
  assert(!settle());
  assert(sophia_service_outcome(&R.session) == SOPHIA_SERVICE_ACCEPTED);
  /* A slider can follow: the interval is a tenth of the others. */
  assert(publish_at_is(START + 101) && performs_nothing());

  ask(1);
  assert(!settle());
  assert(performs(1));
  assert(sophia_service_answer(&R.session, 2, SOPHIA_SERVICE_DONE, START) ==
         SOPHIA_SERVICE_STALE);
  assert(sophia_service_answer(&R.session, 1, SOPHIA_SERVICE_NOT_KNOWN,
                               START) == SOPHIA_SERVICE_INVALID);
  /* An answer waits for no interval, and there is only one. */
  assert(!sophia_service_answer(&R.session, 1, SOPHIA_SERVICE_DONE, START));
  assert(sophia_service_answer(&R.session, 1, SOPHIA_SERVICE_DONE, START) ==
         SOPHIA_SERVICE_STALE);
  assert(!settle());
  assert(performs_nothing() && R.peer.submissions == 3);
  assert(!sophia_service_encode_result(7, 3, 1, SOPHIA_SERVICE_DONE, want));
  assert(!memcmp(R.peer.submitted[2], want, sizeof want));

  /* Session gave up on the second action before the answer arrived. */
  ask(2);
  assert(!settle());
  refuse(1, 116);
  assert(!sophia_service_answer(&R.session, 2, SOPHIA_SERVICE_FAILED, START));
  assert(!settle());
  /* The demand and the last snapshot are untouched by either. */
  assert(performs_nothing() && demand_is(1, 1));
  assert(sophia_service_outcome(&R.session) == SOPHIA_SERVICE_ACCEPTED);
}
static void ready_to_act(void) {
  setup(READER);
  R.peer.answer = 2u << 16 | 3;
  start(READER);
  assert(!settle());
}
static enum sophia_service_action_status status(void) {
  return sophia_service_action_status(&R.session, NULL);
}
static int level_is(unsigned level) {
  struct sophia_service_volume_facts f;
  uint64_t generation, target;
  return sophia_service_volume(&R.session, &generation, &target, &f) &&
         generation == 1 && target == 2 && f.output.level_permille == level;
}
static void a_reader_acts_once_and_learns_the_result(void) {
  static const struct {
    uint32_t error;
    enum sophia_service_action_status status;
  } refused[] = {{11, SOPHIA_SERVICE_ACTION_BUSY},
                 {116, SOPHIA_SERVICE_ACTION_STALE},
                 {13, SOPHIA_SERVICE_ACTION_NOT_ALLOWED},
                 {22, SOPHIA_SERVICE_ACTION_NOT_ALLOWED}};
  unsigned char want[56];
  unsigned result = 0;
  size_t i;
  ready_to_act();
  set_volume(1, 2, 400);
  assert(!settle());
  assert(level_is(400) && status() == SOPHIA_SERVICE_ACTION_NONE);
  assert(!sophia_service_act(&R.session, 2, &set, START));
  assert(!settle());
  assert(status() == SOPHIA_SERVICE_ACTION_PENDING);
  assert(!sophia_service_encode_action(7, 2, 2, &set, want));
  assert(!memcmp(R.peer.submitted[1], want, sizeof want));
  assert(sophia_service_act(&R.session, 2, &set, START) == SOPHIA_SERVICE_BUSY);
  assert(R.peer.submissions == 2);
  /* The result changes no value. Only an object does. */
  event(&R.peer, 20, 2, SOPHIA_SERVICE_DONE, 0, 2);
  assert(!settle());
  assert(sophia_service_action_status(&R.session, &result) ==
             SOPHIA_SERVICE_ACTION_ENDED &&
         result == SOPHIA_SERVICE_DONE && level_is(400));

  for (i = 0; i < sizeof refused / sizeof *refused; ++i) {
    ready_to_act();
    refuse(1, refused[i].error);
    assert(!sophia_service_act(&R.session, 2, &set, START));
    assert(!settle());
    assert(!at(START + 60000));
    assert(status() == refused[i].status);
    assert(R.peer.submissions == 2); /* Not sent again. */
  }
  /* A result for an action that was never sent. */
  ready_to_act();
  event(&R.peer, 20, 2, SOPHIA_SERVICE_DONE, 0, 2);
  assert(settle() == SOPHIA_SERVICE_PROTOCOL);
}
static void actions_need_revision_3_and_a_reader(void) {
  ready(READER);
  assert(sophia_service_act(&R.session, 1, &set, START) ==
         SOPHIA_SERVICE_INVALID);
  ready(PROVIDER);
  assert(sophia_service_act(&R.session, 1, &set, START) ==
         SOPHIA_SERVICE_INVALID);
  /* No provider of revision 1 may be asked to act. */
  ask(1);
  assert(settle() == SOPHIA_SERVICE_PROTOCOL);
}
static void set_choices(unsigned service, uint64_t generation,
                        unsigned can_start) {
  struct sophia_service_choices f = {SOPHIA_SERVICE_AVAILABLE, 0};
  int power = service == SOPHIA_SERVICE_POWER;
  unsigned char *out = power ? R.peer.power : R.peer.session;
  f.can_start = can_start;
  assert(!sophia_service_encode_power_snapshot(7, 1, generation, &f, out));
  put(out + 6, service + 1, 2);
  put(out + 16, 0, 8);
  put(out + 56, 20 + generation, 8);
  if (power)
    R.peer.power_error = 0;
  else
    R.peer.session_error = 0;
  event(&R.peer, 19, service + 1, generation, 490 + generation, 3);
}
static void a_menu_acts_and_waits_for_the_person(void) {
  struct sophia_service_choices f;
  unsigned char want[48];
  uint64_t g, target;
  unsigned result = 0;
  setup(READER);
  R.peer.answer = 2u << 16 | 5;
  start(READER);
  assert(!settle());
  assert(!sophia_service_session_choices(&R.session, &g, &target, &f));
  set_choices(SOPHIA_SERVICE_SESSION, 1,
              SOPHIA_SERVICE_LOCK | SOPHIA_SERVICE_LOG_OUT);
  set_choices(SOPHIA_SERVICE_POWER, 1, SOPHIA_SERVICE_RESTART);
  assert(!settle());
  assert(sophia_service_session_choices(&R.session, &g, &target, &f) &&
         g == 1 && target == 21 &&
         f.can_start == (SOPHIA_SERVICE_LOCK | SOPHIA_SERVICE_LOG_OUT));
  assert(sophia_service_act_session(&R.session, 21, 3, START) ==
         SOPHIA_SERVICE_INVALID);
  assert(!sophia_service_act_session(&R.session, 21, SOPHIA_SERVICE_LOG_OUT,
                                     START));
  assert(!settle());
  assert(!sophia_service_encode_session_action(7, 2, 21, SOPHIA_SERVICE_LOG_OUT,
                                               want));
  assert(!memcmp(R.peer.submitted[1], want, sizeof want));
  /* The person takes most of the thirty seconds, then cancels. */
  assert(!at(START + 29000) && status() == SOPHIA_SERVICE_ACTION_PENDING);
  assert(sophia_service_act_power(&R.session, 21, SOPHIA_SERVICE_RESTART,
                                  START + 29000) == SOPHIA_SERVICE_BUSY);
  event(&R.peer, 20, 2, SOPHIA_SERVICE_NOT_DONE, 0, 2);
  assert(!settle());
  assert(sophia_service_action_status(&R.session, &result) ==
             SOPHIA_SERVICE_ACTION_ENDED &&
         result == SOPHIA_SERVICE_NOT_DONE);

  assert(sophia_service_power_choices(&R.session, &g, &target, &f) &&
         target == 21 && f.can_start == SOPHIA_SERVICE_RESTART);
  assert(!sophia_service_act_power(&R.session, 21, SOPHIA_SERVICE_RESTART,
                                   START + 29000));
  assert(!settle());
  assert(!sophia_service_encode_power_action(7, 3, 21, SOPHIA_SERVICE_RESTART,
                                             want));
  assert(!memcmp(R.peer.submitted[2], want, sizeof want));

  /* An owner of revision 4 has neither service. */
  setup(READER);
  R.peer.answer = 2u << 16 | 4;
  start(READER);
  assert(!settle());
  assert(sophia_service_act_session(&R.session, 1, SOPHIA_SERVICE_LOCK,
                                    START) == SOPHIA_SERVICE_INVALID);
  assert(sophia_service_act_power(&R.session, 1, SOPHIA_SERVICE_RESTART,
                                  START) == SOPHIA_SERVICE_INVALID);
}
static void a_power_provider_performs_only_power_actions(void) {
  struct sophia_service_choices f = {SOPHIA_SERVICE_AVAILABLE,
                                     SOPHIA_SERVICE_SHUT_DOWN};
  unsigned char want[64];
  unsigned action = 0;
  uint64_t id = 0;
  setup(PROVIDER);
  R.peer.answer = (uint64_t)6 << 32 | 1u << 16 | 5;
  start_as(PROVIDER, SOPHIA_SERVICE_POWER);
  assert(!settle());
  demand(1, 1);
  assert(!settle());
  assert(publish(1, busy(1)) == SOPHIA_SERVICE_INVALID);
  assert(!sophia_service_publish_power(&R.session, 1, &f, START));
  assert(!settle());
  assert(!sophia_service_encode_power_snapshot(7, 2, 1, &f, want));
  assert(!memcmp(R.peer.submitted[1], want, sizeof want));
  assert(publish_at_is(START + 1001));
  assert(!sophia_service_perform_power(&R.session, &id, &action));
  event(&R.peer, 34, 1, SOPHIA_SERVICE_SHUT_DOWN, 0, 2);
  assert(!settle());
  assert(performs_nothing()); /* Not an action on volume. */
  assert(sophia_service_perform_power(&R.session, &id, &action) && id == 1 &&
         action == SOPHIA_SERVICE_SHUT_DOWN);
  assert(!sophia_service_answer(&R.session, 1, SOPHIA_SERVICE_DONE, START));
  assert(!sophia_service_perform_power(&R.session, &id, &action));
  assert(!settle());
  assert(R.peer.submissions == 3);
  ask(2);
  assert(settle() == SOPHIA_SERVICE_PROTOCOL);
}
static unsigned char lent[2][SOPHIA_SERVICE_LENT_BYTES];
/* A version of `size` bytes, each with the value of the version. */
static void set_contents(unsigned service, uint64_t generation,
                         uint64_t version, size_t size) {
  unsigned i = service - SOPHIA_SERVICE_THEME;
  uint64_t words[4] = {0};
  words[0] = generation;
  words[1] = SOPHIA_SERVICE_AVAILABLE;
  words[2] = size;
  words[3] = version;
  record(R.peer.contents[i], service + 1, 0, words, 4);
  put(R.peer.contents[i], 64 + size, 4);
  memset(R.peer.contents[i] + 64, (int)version, size);
  R.peer.contents_size[i] = 64 + size;
  R.peer.contents_error[i] = 0;
  event(&R.peer, 19, service + 1, generation, 590 + generation, 3);
}
static int contents_are(unsigned service, uint64_t generation,
                        uint64_t version, size_t size) {
  struct sophia_service_contents f;
  uint64_t g = 0;
  size_t i;
  if (!sophia_service_contents(&R.session, (uint16_t)service, &g, &f) ||
      g != generation || f.state != SOPHIA_SERVICE_AVAILABLE ||
      f.version != version || f.size != size)
    return 0;
  for (i = 0; i < size; ++i)
    if (f.bytes[i] != version)
      return 0;
  return 1;
}
static void a_reader_follows_the_theme_and_its_settings(void) {
  enum { THEME = SOPHIA_SERVICE_THEME, SETTINGS = SOPHIA_SERVICE_SETTINGS };
  const size_t most = SOPHIA_SERVICE_CONTENTS_BYTES;
  struct sophia_service_contents f;
  uint64_t g;
  setup(READER);
  R.peer.answer = 2u << 16 | 6;
  start(READER);
  assert(!settle());
  assert(sophia_service_lend(&R.session, SOPHIA_SERVICE_SYSTEM, lent[0],
                             sizeof lent[0]) == SOPHIA_SERVICE_INVALID);
  assert(sophia_service_lend(&R.session, THEME, lent[0],
                             sizeof lent[0] - 1) == SOPHIA_SERVICE_INVALID);
  /* Without storage it is not read, and nothing is due. */
  set_contents(THEME, 1, 1, most);
  assert(!settle() && !R.peer.opens);
  assert(!sophia_service_next_wake(&R.session, &g));
  assert(!sophia_service_lend(&R.session, THEME, lent[0], sizeof lent[0]));
  assert(sophia_service_lend(&R.session, THEME, lent[1], sizeof lent[1]) ==
         SOPHIA_SERVICE_INVALID);
  assert(sophia_service_lend(&R.session, SETTINGS, lent[0], sizeof lent[0]) ==
         SOPHIA_SERVICE_INVALID);
  assert(!sophia_service_contents(&R.session, THEME, &g, &f));
  assert(!settle());
  assert(contents_are(THEME, 1, 1, most) && R.peer.opens == 1);

  assert(!sophia_service_lend(&R.session, SETTINGS, lent[1], sizeof lent[1]));
  set_contents(SETTINGS, 1, 1, 0);
  assert(!settle());
  assert(contents_are(SETTINGS, 1, 1, 0) && contents_are(THEME, 1, 1, most));

  /* The last version stays while a slow owner sends the next one. Each reply
   * may take almost three seconds. */
  R.peer.stall = 1;
  set_contents(THEME, 2, 2, most);
  assert(!settle());
  assert(!at(START + 2900));
  send_slice(&R.peer, R.peer.stalled, R.peer.pinned, R.peer.pinned_size);
  assert(!settle());
  assert(!at(START + 5800));
  assert(contents_are(THEME, 1, 1, most));
  R.peer.stall = 0;
  send_slice(&R.peer, R.peer.stalled, R.peer.pinned, R.peer.pinned_size);
  assert(!settle());
  assert(contents_are(THEME, 2, 2, most));

  /* A lock can delay a version, but does not take the last one away. */
  R.peer.contents_error[0] = 11;
  event(&R.peer, 19, THEME + 1, 3, 593, 3);
  assert(!settle() && contents_are(THEME, 2, 2, most));
  set_contents(THEME, 4, 3, 5);
  assert(!settle() && contents_are(THEME, 4, 3, 5));

  /* One byte past the limit ends the session. */
  set_contents(THEME, 5, 4, most + 1);
  assert(settle() == SOPHIA_SERVICE_PROTOCOL);
  assert(!sophia_service_contents(&R.session, SETTINGS, &g, &f));

  ready(PROVIDER);
  assert(sophia_service_lend(&R.session, THEME, lent[0], sizeof lent[0]) ==
         SOPHIA_SERVICE_INVALID);
}
int main(void) {
  signal(SIGPIPE, SIG_IGN);
  alarm(60);
  a_provider_publishes_only_while_demanded();
  a_refused_candidate_is_dropped_and_the_session_continues();
  a_reader_keeps_the_newest_object();
  an_announcement_during_a_read_prompts_another();
  a_lock_hides_the_value();
  negotiation_waits_for_an_earlier_provider();
  small_reads_and_writes_carry_the_same_records();
  a_broken_or_unsupported_owner_ends_the_session();
  a_battery_provider_publishes_only_its_own_service();
  a_reader_follows_two_services_separately();
  network_facts_go_from_a_provider_to_a_reader();
  an_announcement_while_a_lock_refuses_the_read_is_not_delayed();
  silence_from_the_owner_is_bounded();
  a_volume_provider_performs_each_action_once();
  a_reader_acts_once_and_learns_the_result();
  actions_need_revision_3_and_a_reader();
  a_menu_acts_and_waits_for_the_person();
  a_power_provider_performs_only_power_actions();
  a_reader_follows_the_theme_and_its_settings();
  finish();
  return 0;
}
