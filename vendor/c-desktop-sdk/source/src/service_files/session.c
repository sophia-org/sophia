#include "../sophia_service_session.h"
#include <string.h>
enum {
  API,
  LIMITS,
  EVENTS,
  ACK,
  SUBMIT,
  TRANSACTION,
  SYSTEM,
  BATTERY,
  VOLUME,
  NETWORK,
  SESSION,
  POWER,
  THEME,
  SETTINGS
};
enum { SERVICES = 8 };
/* What the candidate being sent is. */
enum { OFFER, SNAPSHOT, ACTION, ANSWER };
/* RECEIPT waits for the receipt and for its acknowledgement to be accepted. */
enum { IDLE, WALK, OPEN, READ, WRITE, COMMIT, RECEIPT, CLUNK };
/* Between offers while an earlier provider connection has yet to end. */
#define NEGOTIATE_RETRY_MS 50u
/* Between opens while a lock hides the object. A new announcement ends the
 * wait at once, so this only covers one read too late to be announced again. */
#define LOCKED_RETRY_MS 10000u
#define NEVER UINT64_MAX
/* The wire's numbers, whatever the host's own are. */
#define WIRE_EACCES 13u
#define WIRE_EINVAL 22u
static const char *const names[] = {"api",    "limits",      "events",
                                    "ack",    "submit",      "transaction",
                                    "system", "battery",     "volume",
                                    "network", "session",     "power",
                                    "theme",  "settings"};

static uint64_t after(const struct sophia_service_session *s, uint64_t delay) {
  return s->now > NEVER - delay ? NEVER : s->now + delay;
}
/* The first error wins. */
static int fail(struct sophia_service_session *s, int error) {
  if (!s->error)
    s->error = error;
  return s->error;
}
static int wire_error(struct sophia_service_session *s, int error) {
  s->wire_error = error;
  return SOPHIA_SERVICE_WIRE;
}
static int remote_error(struct sophia_service_session *s, uint32_t error) {
  s->remote_error = error;
  return SOPHIA_SERVICE_REMOTE;
}
static uint64_t least(uint64_t a, uint64_t b) { return a < b ? a : b; }
static uint64_t expiry(const struct sophia_service_session *s) {
  return least(s->ready ? NEVER : s->deadline, least(s->due, s->ack_due));
}
static int advance(struct sophia_service_session *s, uint64_t now) {
  if (!s)
    return SOPHIA_SERVICE_INVALID;
  if (s->error)
    return s->error;
  if (now < s->now)
    return SOPHIA_SERVICE_CLOCK;
  s->now = now;
  return now >= expiry(s) ? fail(s, SOPHIA_SERVICE_DEADLINE) : 0;
}
static void begin(struct sophia_service_session *s, unsigned file) {
  s->file = file;
  s->step = WALK;
  s->retry_at = NEVER;
  s->due = s->ready ? after(s, SOPHIA_SERVICE_SILENCE_MS) : NEVER;
}
/* The candidate is already in the buffer, under the next submission number. */
static void stage(struct sophia_service_session *s, size_t length) {
  s->length = length;
  s->written = 0;
  s->receipt = 0;
  ++s->submission;
  begin(s, TRANSACTION);
}
static void pause(struct sophia_service_session *s) {
  /* Session's interval began before now. One more millisecond covers a
   * caller's clock that rounds down. */
  s->interval_end = after(s, (s->service == SOPHIA_SERVICE_VOLUME
                                  ? SOPHIA_SERVICE_VOLUME_INTERVAL_MS
                                  : SOPHIA_SERVICE_INTERVAL_MS) +
                                 1);
}
static uint32_t bounded(size_t count, uint32_t iounit) {
  return count < iounit ? (uint32_t)count : iounit;
}
/* The service whose file is being worked on. */
static struct sophia_service_progress *
progress_of(struct sophia_service_session *s) {
  return &s->progress[s->file - SYSTEM];
}
/* The buffer of a service that has contents, or NULL for another file. */
static const struct sophia_service_lent *
lent_to(const struct sophia_service_session *s, unsigned file) {
  return file >= THEME ? &s->lent[file - THEME] : NULL;
}
/* Whether service `i` has a newer object that the caller can store. */
static int behind(const struct sophia_service_session *s, unsigned i) {
  const struct sophia_service_lent *lent = lent_to(s, SYSTEM + i);
  return s->progress[i].announced > s->progress[i].fetched &&
         (!lent || lent->buffer);
}
/* Where the current read goes. Contents fill the half that is not in use. */
static unsigned char *reading(struct sophia_service_session *s,
                              size_t *limit) {
  const struct sophia_service_lent *lent = lent_to(s, s->file);
  *limit = lent ? SOPHIA_SERVICE_CONTENTS_RECORD_BYTES
                : SOPHIA_SERVICE_RECORD_BYTES;
  return lent ? lent->buffer + (lent->half ? 0 : *limit) : s->buffer;
}
/* Begins the next read that is due. Returns whether there was one. */
static int read_next(struct sophia_service_session *s) {
  unsigned i;
  for (i = 0; i < SERVICES; ++i) {
    struct sophia_service_progress *p = &s->progress[i];
    if (behind(s, i) && (p->retry_at == NEVER || s->now >= p->retry_at)) {
      p->expected = p->announced;
      p->retry_at = NEVER;
      begin(s, SYSTEM + i);
      return 1;
    }
  }
  return 0;
}
static int drive_work(struct sophia_service_session *s) {
  unsigned char control[24];
  size_t limit;
  int e;
  if (s->active)
    return 0;
  if (s->step == IDLE && !read_next(s))
    return 0;
  if (s->step == RECEIPT) {
    /* Session admits no other candidate before this. */
    if (!s->negotiated || !s->receipt || s->acknowledged < s->receipt)
      return 0;
    s->step = CLUNK;
  }
  switch (s->step) {
  case WALK:
    e = sophia_9p_walk(s->wire, s->root, &names[s->file], 1, &s->tag, &s->fid);
    break;
  case OPEN:
    e = sophia_9p_lopen(s->wire, s->fid,
                        s->file == TRANSACTION                ? 2
                        : s->file == ACK || s->file == SUBMIT ? 1
                                                              : 0,
                        &s->tag);
    break;
  case READ:
    /* One byte past the limit shows a file that is too long. */
    reading(s, &limit);
    e = sophia_9p_read(s->wire, s->fid, s->length,
                       bounded(limit + 1 - s->length, s->iounit), &s->tag);
    break;
  case WRITE:
    e = sophia_9p_write(s->wire, s->fid, s->written, s->buffer + s->written,
                        bounded(s->length - s->written, s->iounit), &s->tag);
    break;
  case COMMIT:
    if (s->retry_at != NEVER && s->now < s->retry_at)
      return 0;
    s->retry_at = NEVER;
    if (sophia_service_encode_submit(s->epoch, s->submission,
                                     (uint32_t)s->length, control))
      return SOPHIA_SERVICE_PROTOCOL;
    e = sophia_9p_write(s->wire, s->submit, 0, control, sizeof control,
                        &s->tag);
    break;
  default:
    e = sophia_9p_clunk(s->wire, s->fid, &s->tag);
  }
  if (e)
    return wire_error(s, e);
  s->active = 1;
  return 0;
}
/* Queues whatever the three requests can do next. */
static int drive(struct sophia_service_session *s) {
  unsigned char ack[16];
  int e;
  if (s->ack != SOPHIA_9P_NOFID && !s->ack_active &&
      s->observed > s->acknowledged) {
    if (sophia_service_encode_ack(s->epoch, s->observed, ack))
      return SOPHIA_SERVICE_PROTOCOL;
    e = sophia_9p_write(s->wire, s->ack, 0, ack, sizeof ack, &s->ack_tag);
    if (e)
      return wire_error(s, e);
    s->ack_active = 1;
    s->ack_due = after(s, SOPHIA_SERVICE_SILENCE_MS);
    s->acking = s->observed;
  }
  if (s->events != SOPHIA_9P_NOFID && !s->events_active) {
    e = sophia_9p_read(
        s->wire, s->events, s->offset,
        bounded(sizeof s->journal - s->journal_length, s->events_iounit),
        &s->events_tag);
    if (e)
      return wire_error(s, e);
    s->events_active = 1;
  }
  return drive_work(s);
}
static int observe(struct sophia_service_session *s,
                   const struct sophia_service_event *e) {
  int provider = s->profile == SOPHIA_SERVICE_PROVIDER;
  struct sophia_service_progress *p;
  switch (e->kind) {
  case SOPHIA_SERVICE_SUBMITTED:
    if (s->file != TRANSACTION || (s->step != COMMIT && s->step != RECEIPT) ||
        s->receipt || e->submission != s->submission ||
        e->candidate_kind != (s->buffer[6] | s->buffer[7] << 8))
      return SOPHIA_SERVICE_PROTOCOL;
    s->receipt = e->sequence;
    if (s->sending == SNAPSHOT) {
      s->outcome = SOPHIA_SERVICE_ACCEPTED;
      pause(s);
    }
    return 0;
  case SOPHIA_SERVICE_NEGOTIATED:
    if (s->negotiated || !s->receipt || e->profile != s->profile ||
        e->service != s->service)
      return SOPHIA_SERVICE_PROTOCOL;
    s->negotiated = 1;
    s->revision = e->revision;
    return 0;
  case SOPHIA_SERVICE_REFUSED:
    return s->negotiated || !s->receipt ? SOPHIA_SERVICE_PROTOCOL
                                        : SOPHIA_SERVICE_UNSUPPORTED_REVISION;
  case SOPHIA_SERVICE_DEMAND:
    if (!s->negotiated || !provider || e->generation <= s->demand)
      return SOPHIA_SERVICE_PROTOCOL;
    s->demand = e->generation;
    s->demand_active = e->active;
    return 0;
  case SOPHIA_SERVICE_OBJECT_PUBLISHED:
    p = &s->progress[e->service - 1];
    if (!s->negotiated || provider || e->generation <= p->announced)
      return SOPHIA_SERVICE_PROTOCOL;
    p->announced = e->generation;
    p->retry_at = NEVER;
    return 0;
  case SOPHIA_SERVICE_ACTION_RESULT:
    if (s->action_status != SOPHIA_SERVICE_ACTION_PENDING ||
        e->submission != s->action ||
        (s->submission == s->action && !s->receipt))
      return SOPHIA_SERVICE_PROTOCOL;
    s->action_status = SOPHIA_SERVICE_ACTION_ENDED;
    s->action_result = e->result;
    return 0;
  case SOPHIA_SERVICE_PERFORM:
    if (!provider || s->service != SOPHIA_SERVICE_VOLUME)
      return SOPHIA_SERVICE_PROTOCOL;
    /* Session has at most one outstanding. A new one means that it gave up on
     * the last. */
    s->perform_id = e->action_id;
    s->perform = e->action;
    return 0;
  case SOPHIA_SERVICE_PERFORM_POWER:
    if (!provider || s->service != SOPHIA_SERVICE_POWER)
      return SOPHIA_SERVICE_PROTOCOL;
    s->perform_id = e->action_id;
    s->perform_power = e->power_action;
    return 0;
  default:
    return SOPHIA_SERVICE_PROTOCOL;
  }
}
static int receive(struct sophia_service_session *s, const uint8_t *bytes,
                   size_t count) {
  struct sophia_service_event event;
  size_t start = 0, left;
  int e;
  if (!count || count > sizeof s->journal - s->journal_length)
    return SOPHIA_SERVICE_PROTOCOL;
  memcpy(s->journal + s->journal_length, bytes, count);
  s->journal_length += count;
  s->offset += count;
  while ((left = s->journal_length - start) >= 4) {
    const unsigned char *p = s->journal + start;
    size_t length = p[0] | (size_t)p[1] << 8 | (size_t)p[2] << 16 |
                    (size_t)p[3] << 24;
    if (length < 32 || length > sizeof s->journal)
      return SOPHIA_SERVICE_PROTOCOL;
    if (left < length)
      break;
    if (sophia_service_decode_event(p, length, s->epoch, &event) ||
        event.sequence != s->observed + 1)
      return SOPHIA_SERVICE_PROTOCOL;
    e = observe(s, &event);
    if (e)
      return e;
    s->observed = event.sequence;
    start += length;
  }
  s->journal_length -= start;
  memmove(s->journal, s->journal + start, s->journal_length);
  return 0;
}
static int opened(struct sophia_service_session *s, uint32_t iounit) {
  /* A write carries a longer header than a read's reply. */
  uint32_t most = s->wire->msize - 23;
  if (!iounit || iounit > most)
    iounit = most;
  s->iounit = iounit;
  switch (s->file) {
  case EVENTS:
    s->events = s->fid;
    s->events_iounit = iounit;
    begin(s, ACK);
    return 0;
  case ACK:
    if (iounit < 16)
      return SOPHIA_SERVICE_PROTOCOL;
    s->ack = s->fid;
    begin(s, SUBMIT);
    return 0;
  case SUBMIT:
    if (iounit < 24 || sophia_service_encode_negotiate(
                           s->epoch, s->submission + 1, s->buffer))
      return SOPHIA_SERVICE_PROTOCOL;
    s->submit = s->fid;
    stage(s, 40);
    return 0;
  case TRANSACTION:
    s->step = WRITE;
    return 0;
  default:
    s->length = 0;
    s->step = READ;
    return 0;
  }
}
static int finish_read(struct sophia_service_session *s) {
  struct sophia_service_limits limits;
  struct sophia_service_lent *lent;
  uint64_t generation;
  size_t limit;
  int e;
  switch (s->file) {
  case API:
    e = sophia_service_decode_api(s->buffer, s->length, s->profile, &s->epoch);
    break;
  case LIMITS:
    e = sophia_service_decode_limits(s->buffer, s->length, s->epoch, &limits);
    break;
  default:
    lent = s->file >= THEME ? &s->lent[s->file - THEME] : NULL;
    e = lent ? sophia_service_decode_contents(
                   reading(s, &limit), s->length, s->epoch,
                   (uint16_t)(s->file - SYSTEM + SOPHIA_SERVICE_SYSTEM),
                   &generation, &lent->value)
        : s->file == SYSTEM
            ? sophia_service_decode_system(s->buffer, s->length, s->epoch,
                                           &generation, &s->system)
        : s->file == BATTERY
            ? sophia_service_decode_battery(s->buffer, s->length, s->epoch,
                                            &generation, &s->battery)
        : s->file == VOLUME
            ? sophia_service_decode_volume(s->buffer, s->length, s->epoch,
                                           &generation, &s->volume_target,
                                           &s->volume)
        : s->file == NETWORK
            ? sophia_service_decode_network(s->buffer, s->length, s->epoch,
                                            &generation, &s->network)
        : s->file == SESSION
            ? sophia_service_decode_session(s->buffer, s->length, s->epoch,
                                            &generation, &s->session_target,
                                            &s->session)
            : sophia_service_decode_power(s->buffer, s->length, s->epoch,
                                          &generation, &s->power_target,
                                          &s->power);
    /* It may be newer than the announcement that prompted the read, never
     * older. One made since then prompts another read. */
    if (!e && generation < progress_of(s)->expected)
      e = -1;
    if (!e) {
      progress_of(s)->fetched = generation;
      progress_of(s)->has = 1;
      if (lent)
        lent->half = !lent->half;
    }
  }
  if (e)
    return SOPHIA_SERVICE_PROTOCOL;
  s->step = CLUNK;
  return 0;
}
static int commit_refused(struct sophia_service_session *s, uint32_t error) {
  if (s->receipt)
    return remote_error(s, error);
  if (s->sending == ACTION) {
    if (error == SOPHIA_9P_EAGAIN)
      s->action_status = SOPHIA_SERVICE_ACTION_BUSY;
    else if (error == SOPHIA_9P_ESTALE)
      s->action_status = SOPHIA_SERVICE_ACTION_STALE;
    else if (error == WIRE_EACCES || error == WIRE_EINVAL)
      s->action_status = SOPHIA_SERVICE_ACTION_NOT_ALLOWED;
    else
      return remote_error(s, error);
    s->step = CLUNK;
    return 0;
  }
  if (s->sending == ANSWER) {
    if (error != SOPHIA_9P_ESTALE)
      return remote_error(s, error);
    /* Session stopped waiting for it and reported that nothing is known. */
    s->step = CLUNK;
    return 0;
  }
  if (!s->ready && error == SOPHIA_9P_EAGAIN) {
    s->retry_at = after(s, NEGOTIATE_RETRY_MS);
    return 0;
  }
  if (s->ready && error == SOPHIA_9P_EAGAIN) {
    s->outcome = SOPHIA_SERVICE_TOO_SOON;
    pause(s);
  } else if (s->ready && error == SOPHIA_9P_ESTALE) {
    s->outcome = SOPHIA_SERVICE_STALE_DEMAND;
    /* Session already ended the demand this answered. The event that says so
     * may still be on its way. */
    if (s->demand == s->answering)
      s->demand_active = 0;
  } else
    return remote_error(s, error);
  s->step = CLUNK;
  return 0;
}
/* Takes the reply to the current step of the current file. */
static int progress(struct sophia_service_session *s,
                    const struct sophia_9p_reply *r) {
  unsigned char *into;
  size_t limit;
  if (r->type == 7) {
    if (s->step == COMMIT)
      return commit_refused(s, r->error);
    if (s->step == OPEN && s->file >= SYSTEM && r->error == SOPHIA_9P_EAGAIN) {
      struct sophia_service_progress *p = progress_of(s);
      /* A lock hides facts, but not the look that a client already has. */
      if (s->file < THEME)
        p->has = 0;
      /* One announced since then ends the wait at once. */
      if (p->announced == p->expected)
        p->retry_at = after(s, LOCKED_RETRY_MS);
      s->step = CLUNK;
      return 0;
    }
    return remote_error(s, r->error);
  }
  switch (s->step) {
  case WALK:
    if (r->type != 111 || r->count != 1 || r->qid.type)
      break;
    s->step = OPEN;
    return 0;
  case OPEN:
    if (r->type != 13 || r->qid.type)
      break;
    return opened(s, r->iounit);
  case READ:
    into = reading(s, &limit);
    if (r->type != 117 || r->count > limit - s->length)
      break;
    if (!r->count)
      return finish_read(s);
    memcpy(into + s->length, r->data, r->count);
    s->length += r->count;
    /* Contents take many replies, so each one has the time limit. */
    if (s->file >= THEME)
      s->due = after(s, SOPHIA_SERVICE_SILENCE_MS);
    return 0;
  case WRITE:
    if (r->type != 119 || !r->count || r->count > s->length - s->written)
      break;
    s->written += r->count;
    if (s->written == s->length)
      s->step = COMMIT;
    return 0;
  case COMMIT:
    if (r->type != 119 || r->count != 24)
      break;
    s->step = RECEIPT;
    return 0;
  case CLUNK:
    if (r->type != 121)
      break;
    if (s->file == API || s->file == LIMITS)
      begin(s, s->file + 1);
    else {
      s->ready = 1;
      s->step = IDLE;
      s->due = NEVER;
    }
    return 0;
  default:
    break;
  }
  return SOPHIA_SERVICE_PROTOCOL;
}
static int same(struct sophia_9p_handle a, struct sophia_9p_handle b) {
  return a.slot == b.slot && a.serial == b.serial;
}
static int accept_reply(struct sophia_service_session *s,
                        const struct sophia_9p_reply *r) {
  if (s->events_active && same(s->events_tag, r->handle)) {
    s->events_active = 0;
    if (r->type == 7)
      return remote_error(s, r->error);
    return r->type == 117 ? receive(s, r->data, r->count)
                          : SOPHIA_SERVICE_PROTOCOL;
  }
  if (s->ack_active && same(s->ack_tag, r->handle)) {
    s->ack_active = 0;
    s->ack_due = NEVER;
    if (r->type == 7)
      return remote_error(s, r->error);
    if (r->type != 119 || r->count != 16)
      return SOPHIA_SERVICE_PROTOCOL;
    s->acknowledged = s->acking;
    return 0;
  }
  if (s->active && same(s->tag, r->handle)) {
    s->active = 0;
    return progress(s, r);
  }
  return SOPHIA_SERVICE_PROTOCOL;
}
static int disjoint(const void *a, size_t an, const void *b, size_t bn) {
  uintptr_t av = (uintptr_t)a, bv = (uintptr_t)b;
  return av <= UINTPTR_MAX - an && bv <= UINTPTR_MAX - bn &&
         (av + an <= bv || bv + bn <= av);
}
int sophia_service_init(struct sophia_service_session *s,
                        struct sophia_9p_client *wire, uint32_t root,
                        uint16_t profile, uint16_t service, uint64_t now,
                        uint64_t deadline) {
  size_t bytes, i;
  int e;
  if (!s || !wire || wire->terminal || wire->phase != 2 ||
      root == SOPHIA_9P_NOFID || wire->fid_count != 1 ||
      wire->fids[0] != root || wire->rx_used || wire->capacity < 3 ||
      wire->capacity > SOPHIA_9P_REQUESTS || wire->fid_limit < 5 ||
      wire->msize < 512 || wire->msize > 65536 ||
      (profile == SOPHIA_SERVICE_PROVIDER
           ? service < SOPHIA_SERVICE_SYSTEM ||
                 service > SOPHIA_SERVICE_POWER ||
                 service == SOPHIA_SERVICE_SESSION
           : profile != SOPHIA_SERVICE_READER || service))
    return SOPHIA_SERVICE_INVALID;
  bytes = sophia_9p_storage_bytes(wire->offered, wire->capacity);
  if (!bytes || !disjoint(s, sizeof *s, wire, sizeof *wire) ||
      !disjoint(s, sizeof *s, wire->storage, bytes))
    return SOPHIA_SERVICE_INVALID;
  for (i = 0; i < 2u * wire->capacity; ++i)
    if (wire->slots[i].state)
      return SOPHIA_SERVICE_INVALID;
  if (deadline <= now)
    return SOPHIA_SERVICE_DEADLINE;
  memset(s, 0, sizeof *s);
  s->wire = wire;
  s->root = root;
  s->profile = profile;
  s->service = service;
  for (i = 0; i < SERVICES; ++i)
    s->progress[i].retry_at = NEVER;
  s->now = now;
  s->deadline = deadline;
  s->ack_due = NEVER;
  s->events = s->ack = s->submit = SOPHIA_9P_NOFID;
  begin(s, API);
  e = drive(s);
  return e ? fail(s, e) : 0;
}
static int exchange(struct sophia_service_session *s, size_t budget) {
  struct sophia_9p_reply reply;
  unsigned i;
  int e = drive(s);
  if (e)
    return e;
  e = sophia_9p_service(s->wire, budget);
  if (e < 0)
    return wire_error(s, e);
  for (i = 0; i < 32; ++i) {
    e = sophia_9p_peek(s->wire, &reply);
    if (e == SOPHIA_9P_AGAIN)
      return 0;
    if (e)
      return wire_error(s, e);
    e = accept_reply(s, &reply);
    if (e)
      return e;
    e = sophia_9p_consume(s->wire, reply.handle);
    if (e)
      return wire_error(s, e);
    e = drive(s);
    if (e)
      return e;
  }
  return 0;
}
int sophia_service_dispatch(struct sophia_service_session *s, uint64_t now,
                            size_t budget) {
  int e = advance(s, now);
  if (e)
    return e;
  e = exchange(s, budget);
  return e ? fail(s, e) : 0;
}
int sophia_service_ready(const struct sophia_service_session *s) {
  return s && !s->error && s->ready;
}
int sophia_service_wants_write(const struct sophia_service_session *s) {
  return s && !s->error && sophia_9p_wants_write(s->wire);
}
int sophia_service_next_wake(const struct sophia_service_session *s,
                             uint64_t *out) {
  uint64_t at;
  unsigned i;
  if (!s || !out || s->error)
    return 0;
  at = least(expiry(s), s->retry_at);
  for (i = 0; i < SERVICES; ++i)
    if (behind(s, i))
      at = least(at, s->progress[i].retry_at);
  if (at == NEVER)
    return 0;
  *out = at;
  return 1;
}
int sophia_service_demand(const struct sophia_service_session *s,
                          uint64_t *generation, int *active) {
  if (!s || !generation || !active || s->error || !s->demand)
    return 0;
  *generation = s->demand;
  *active = (int)s->demand_active;
  return 1;
}
int sophia_service_publish_at(const struct sophia_service_session *s,
                              uint64_t *out) {
  if (!out || !sophia_service_ready(s) || !s->demand_active ||
      s->step != IDLE)
    return 0;
  *out = s->interval_end;
  return 1;
}
int sophia_service_system(const struct sophia_service_session *s,
                          uint64_t *generation,
                          struct sophia_service_facts *out) {
  if (!s || !generation || !out || s->error || !s->progress[0].has)
    return 0;
  *generation = s->progress[0].fetched;
  *out = s->system;
  return 1;
}
int sophia_service_battery(const struct sophia_service_session *s,
                           uint64_t *generation,
                           struct sophia_service_battery_facts *out) {
  if (!s || !generation || !out || s->error || !s->progress[1].has)
    return 0;
  *generation = s->progress[1].fetched;
  *out = s->battery;
  return 1;
}
int sophia_service_volume(const struct sophia_service_session *s,
                          uint64_t *generation, uint64_t *target,
                          struct sophia_service_volume_facts *out) {
  if (!s || !generation || !target || !out || s->error || !s->progress[2].has)
    return 0;
  *generation = s->progress[2].fetched;
  *target = s->volume_target;
  *out = s->volume;
  return 1;
}
int sophia_service_network(const struct sophia_service_session *s,
                           uint64_t *generation,
                           struct sophia_service_network_facts *out) {
  if (!s || !generation || !out || s->error || !s->progress[3].has)
    return 0;
  *generation = s->progress[3].fetched;
  *out = s->network;
  return 1;
}
int sophia_service_session_choices(const struct sophia_service_session *s,
                                   uint64_t *generation, uint64_t *target,
                                   struct sophia_service_choices *out) {
  if (!s || !generation || !target || !out || s->error || !s->progress[4].has)
    return 0;
  *generation = s->progress[4].fetched;
  *target = s->session_target;
  *out = s->session;
  return 1;
}
int sophia_service_power_choices(const struct sophia_service_session *s,
                                 uint64_t *generation, uint64_t *target,
                                 struct sophia_service_choices *out) {
  if (!s || !generation || !target || !out || s->error || !s->progress[5].has)
    return 0;
  *generation = s->progress[5].fetched;
  *target = s->power_target;
  *out = s->power;
  return 1;
}
int sophia_service_lend(struct sophia_service_session *s, uint16_t service,
                        unsigned char *buffer, size_t size) {
  size_t wire;
  unsigned i;
  int e;
  if (!s || !buffer || size < SOPHIA_SERVICE_LENT_BYTES ||
      (service != SOPHIA_SERVICE_THEME && service != SOPHIA_SERVICE_SETTINGS))
    return SOPHIA_SERVICE_INVALID;
  if (s->error)
    return s->error;
  i = service - SOPHIA_SERVICE_THEME;
  wire = sophia_9p_storage_bytes(s->wire->offered, s->wire->capacity);
  if (s->profile != SOPHIA_SERVICE_READER || s->lent[i].buffer ||
      !disjoint(buffer, size, s, sizeof *s) ||
      !disjoint(buffer, size, s->wire, sizeof *s->wire) ||
      !disjoint(buffer, size, s->wire->storage, wire) ||
      (s->lent[!i].buffer && !disjoint(buffer, size, s->lent[!i].buffer,
                                       SOPHIA_SERVICE_LENT_BYTES)))
    return SOPHIA_SERVICE_INVALID;
  s->lent[i].buffer = buffer;
  /* The service may have been announced already. */
  e = drive(s);
  return e ? fail(s, e) : 0;
}
int sophia_service_contents(const struct sophia_service_session *s,
                            uint16_t service, uint64_t *generation,
                            struct sophia_service_contents *out) {
  if (!s || !generation || !out || s->error ||
      (service != SOPHIA_SERVICE_THEME &&
       service != SOPHIA_SERVICE_SETTINGS) ||
      !s->progress[service - 1].has)
    return 0;
  *generation = s->progress[service - 1].fetched;
  *out = s->lent[service - SOPHIA_SERVICE_THEME].value;
  return 1;
}
/* Whether a candidate for `service` may be sent now. */
static int admit(struct sophia_service_session *s, unsigned service,
                 uint64_t demand, uint64_t now) {
  int e = advance(s, now);
  if (e)
    return e;
  if (s->profile != SOPHIA_SERVICE_PROVIDER || s->service != service)
    return SOPHIA_SERVICE_INVALID;
  if (!s->ready || s->step != IDLE)
    return SOPHIA_SERVICE_BUSY;
  if (!s->demand_active || demand != s->demand)
    return SOPHIA_SERVICE_STALE;
  return now < s->interval_end ? SOPHIA_SERVICE_BUSY : 0;
}
/* The candidate is already in the buffer. */
static int send(struct sophia_service_session *s, unsigned sending,
                size_t length) {
  int e;
  s->sending = sending;
  stage(s, length);
  e = drive(s);
  return e ? fail(s, e) : 0;
}
static int offer(struct sophia_service_session *s, uint64_t demand,
                 size_t length) {
  s->outcome = SOPHIA_SERVICE_PENDING;
  s->answering = demand;
  return send(s, SNAPSHOT, length);
}
int sophia_service_publish(struct sophia_service_session *s, uint64_t demand,
                           const struct sophia_service_facts *facts,
                           uint64_t now) {
  int e = admit(s, SOPHIA_SERVICE_SYSTEM, demand, now);
  if (e)
    return e;
  if (sophia_service_encode_snapshot(s->epoch, s->submission + 1, demand,
                                     facts, s->buffer))
    return SOPHIA_SERVICE_INVALID;
  return offer(s, demand, SOPHIA_SERVICE_SNAPSHOT_BYTES);
}
int sophia_service_publish_battery(
    struct sophia_service_session *s, uint64_t demand,
    const struct sophia_service_battery_facts *facts, uint64_t now) {
  int e = admit(s, SOPHIA_SERVICE_BATTERY, demand, now);
  if (e)
    return e;
  if (sophia_service_encode_battery_snapshot(s->epoch, s->submission + 1,
                                             demand, facts, s->buffer))
    return SOPHIA_SERVICE_INVALID;
  return offer(s, demand, SOPHIA_SERVICE_BATTERY_SNAPSHOT_BYTES);
}
int sophia_service_publish_volume(
    struct sophia_service_session *s, uint64_t demand,
    const struct sophia_service_volume_facts *facts, uint64_t now) {
  int e = admit(s, SOPHIA_SERVICE_VOLUME, demand, now);
  if (e)
    return e;
  if (sophia_service_encode_volume_snapshot(s->epoch, s->submission + 1, demand,
                                            facts, s->buffer))
    return SOPHIA_SERVICE_INVALID;
  return offer(s, demand, SOPHIA_SERVICE_VOLUME_SNAPSHOT_BYTES);
}
int sophia_service_publish_network(
    struct sophia_service_session *s, uint64_t demand,
    const struct sophia_service_network_facts *facts, uint64_t now) {
  int e = admit(s, SOPHIA_SERVICE_NETWORK, demand, now);
  if (e)
    return e;
  if (sophia_service_encode_network_snapshot(s->epoch, s->submission + 1,
                                             demand, facts, s->buffer))
    return SOPHIA_SERVICE_INVALID;
  return offer(s, demand, SOPHIA_SERVICE_NETWORK_SNAPSHOT_BYTES);
}
int sophia_service_publish_power(struct sophia_service_session *s,
                                 uint64_t demand,
                                 const struct sophia_service_choices *facts,
                                 uint64_t now) {
  int e = admit(s, SOPHIA_SERVICE_POWER, demand, now);
  if (e)
    return e;
  if (sophia_service_encode_power_snapshot(s->epoch, s->submission + 1, demand,
                                           facts, s->buffer))
    return SOPHIA_SERVICE_INVALID;
  return offer(s, demand, SOPHIA_SERVICE_POWER_SNAPSHOT_BYTES);
}
int sophia_service_perform_power(const struct sophia_service_session *s,
                                 uint64_t *id, unsigned *action) {
  if (!s || !id || !action || s->error || !s->perform_id ||
      s->service != SOPHIA_SERVICE_POWER)
    return 0;
  *id = s->perform_id;
  *action = s->perform_power;
  return 1;
}
int sophia_service_perform(const struct sophia_service_session *s, uint64_t *id,
                           struct sophia_service_action *out) {
  if (!s || !id || !out || s->error || !s->perform_id ||
      s->service != SOPHIA_SERVICE_VOLUME)
    return 0;
  *id = s->perform_id;
  *out = s->perform;
  return 1;
}
int sophia_service_answer(struct sophia_service_session *s, uint64_t id,
                          unsigned result, uint64_t now) {
  int e = advance(s, now);
  if (e)
    return e;
  if (!id || id != s->perform_id)
    return SOPHIA_SERVICE_STALE;
  if (!s->ready || s->step != IDLE)
    return SOPHIA_SERVICE_BUSY;
  if (sophia_service_encode_result(s->epoch, s->submission + 1, id, result,
                                   s->buffer))
    return SOPHIA_SERVICE_INVALID;
  s->perform_id = 0;
  return send(s, ANSWER, SOPHIA_SERVICE_OUTCOME_BYTES);
}
/* Whether an action that needs `revision` may be sent now. */
static int admit_action(struct sophia_service_session *s, unsigned revision,
                        uint64_t now) {
  int e = advance(s, now);
  if (e)
    return e;
  if (s->profile != SOPHIA_SERVICE_READER ||
      (s->ready && s->revision < revision))
    return SOPHIA_SERVICE_INVALID;
  return s->action_status == SOPHIA_SERVICE_ACTION_PENDING || !s->ready ||
                 s->step != IDLE
             ? SOPHIA_SERVICE_BUSY
             : 0;
}
/* The action is already in the buffer. */
static int send_action(struct sophia_service_session *s, size_t length) {
  s->action = s->submission + 1;
  s->action_status = SOPHIA_SERVICE_ACTION_PENDING;
  return send(s, ACTION, length);
}
int sophia_service_act(struct sophia_service_session *s, uint64_t target,
                       const struct sophia_service_action *action,
                       uint64_t now) {
  int e = admit_action(s, 3, now);
  if (e)
    return e;
  if (sophia_service_encode_action(s->epoch, s->submission + 1, target, action,
                                   s->buffer))
    return SOPHIA_SERVICE_INVALID;
  return send_action(s, SOPHIA_SERVICE_ACTION_BYTES);
}
int sophia_service_act_session(struct sophia_service_session *s,
                               uint64_t target, unsigned action, uint64_t now) {
  int e = admit_action(s, 5, now);
  if (e)
    return e;
  if (sophia_service_encode_session_action(s->epoch, s->submission + 1, target,
                                           action, s->buffer))
    return SOPHIA_SERVICE_INVALID;
  return send_action(s, SOPHIA_SERVICE_START_BYTES);
}
int sophia_service_act_power(struct sophia_service_session *s, uint64_t target,
                             unsigned action, uint64_t now) {
  int e = admit_action(s, 5, now);
  if (e)
    return e;
  if (sophia_service_encode_power_action(s->epoch, s->submission + 1, target,
                                         action, s->buffer))
    return SOPHIA_SERVICE_INVALID;
  return send_action(s, SOPHIA_SERVICE_START_BYTES);
}
enum sophia_service_action_status
sophia_service_action_status(const struct sophia_service_session *s,
                             unsigned *result) {
  if (!s || s->error)
    return SOPHIA_SERVICE_ACTION_NONE;
  if (result && s->action_status == SOPHIA_SERVICE_ACTION_ENDED)
    *result = s->action_result;
  return s->action_status;
}
enum sophia_service_outcome
sophia_service_outcome(const struct sophia_service_session *s) {
  return s ? s->outcome : SOPHIA_SERVICE_PENDING;
}
void sophia_service_close(struct sophia_service_session *s) {
  if (s)
    fail(s, SOPHIA_SERVICE_CLOSED);
}
