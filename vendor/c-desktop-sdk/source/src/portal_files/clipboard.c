#include "../sophia_portal_clipboard.h"
#include <string.h>

enum {
  P_WALK = 1,
  P_OPEN,
  P_READ,
  IDLE,
  T_WALK,
  T_OPEN,
  T_READ,
  T_CLUNK,
  R_CLUNK,
  READY
};
static int disjoint(const void *a, size_t an, const void *b, size_t bn) {
  uintptr_t av = (uintptr_t)a, bv = (uintptr_t)b;
  return av <= UINTPTR_MAX - an && bv <= UINTPTR_MAX - bn &&
         (av + an <= bv || bv + bn <= av);
}
static int wire_error(struct sophia_pcv *s, int r) {
  s->wire_error = r;
  return SOPHIA_PO_WIRE_ERROR;
}
static uint32_t bound(uint32_t count, uint32_t msize, uint32_t iounit) {
  if (count > msize - 11)
    count = msize - 11;
  return iounit && count > iounit ? iounit : count;
}
static int drive(struct sophia_pcv *s) {
  struct sophia_9p_client *w = s->opening->wire;
  const char *name = NULL;
  uint32_t fid = SOPHIA_9P_NOFID;
  int r;
  if (s->active || s->stage == IDLE || s->stage == READY)
    return 0;
  s->sent = 0;
  switch (s->stage) {
  case P_WALK:
  case T_WALK:
    name = s->stage == P_WALK ? "clipboard-v2" : "transfer-v2";
    r = sophia_9p_walk(w, s->opening->root, &name, 1, &s->pending, &fid);
    if (!r)
      *(s->stage == P_WALK ? &s->reader : &s->transfer) = fid;
    break;
  case P_OPEN:
  case T_OPEN:
    r = sophia_9p_lopen(w, s->stage == P_OPEN ? s->reader : s->transfer, 0,
                        &s->pending);
    break;
  case P_READ:
    s->sent = bound((uint32_t)(sizeof s->profile - s->profile_used), w->msize,
                    s->iounit);
    r = sophia_9p_read(w, s->reader, s->profile_used, s->sent, &s->pending);
    break;
  case T_READ:
    /* One more byte than the maximum makes EOF the only valid final reply. */
    s->sent = bound((uint32_t)(SOPHIA_PCV_MAX_BYTES + 1 - s->used), w->msize,
                    s->iounit);
    if (s->sent > SOPHIA_PCV_RANGE_BYTES)
      s->sent = SOPHIA_PCV_RANGE_BYTES;
    r = sophia_9p_read(w, s->transfer, s->used, s->sent, &s->pending);
    break;
  case T_CLUNK:
  case R_CLUNK:
    r = sophia_9p_clunk(w, s->stage == T_CLUNK ? s->transfer : s->reader,
                        &s->pending);
    break;
  default:
    return SOPHIA_PS_INVALID;
  }
  if (r)
    return wire_error(s, r);
  s->active = 1;
  return 0;
}
/* Discard any partial bytes and release the fids still held. */
static int discard(struct sophia_pcv *s, int failure) {
  s->failure = failure;
  s->used = 0;
  switch (s->stage) {
  case P_WALK:
    return failure;
  case P_OPEN:
  case P_READ:
  case T_WALK:
    s->stage = R_CLUNK;
    return 0;
  case T_OPEN:
  case T_READ:
    s->stage = T_CLUNK;
    return 0;
  default:
    return failure;
  }
}
static int accept(struct sophia_pcv *s, const struct sophia_9p_reply *r) {
  size_t length = sizeof SOPHIA_PCV_PROFILE - 1;
  if (r->type == 7 && s->stage != T_CLUNK && s->stage != R_CLUNK) {
    s->remote_error = r->error;
    return discard(s, SOPHIA_PS_REMOTE);
  }
  switch (s->stage) {
  case P_WALK:
  case T_WALK:
    if (r->type != 111 || r->count != 1 || r->qid.type)
      return SOPHIA_PS_INVALID;
    ++s->stage;
    return 0;
  case P_OPEN:
  case T_OPEN:
    if (r->type != 13 || r->qid.type)
      return SOPHIA_PS_INVALID;
    s->iounit = r->iounit;
    ++s->stage;
    return 0;
  case P_READ:
    if (r->type != 117 || r->count > s->sent || (r->count && !r->data))
      return SOPHIA_PS_INVALID;
    if (r->count > length - s->profile_used)
      return discard(s, SOPHIA_PS_INVALID);
    if (r->count) {
      memcpy(s->profile + s->profile_used, r->data, r->count);
      s->profile_used += r->count;
    } else if (s->profile_used != length ||
               memcmp(s->profile, SOPHIA_PCV_PROFILE, length))
      return discard(s, SOPHIA_PS_INVALID);
    else {
      s->iounit = 0;
      s->stage = IDLE;
    }
    return 0;
  case T_READ:
    if (r->type != 117 || r->count > s->sent || (r->count && !r->data))
      return SOPHIA_PS_INVALID;
    if (r->count > SOPHIA_PCV_MAX_BYTES - s->used)
      return discard(s, SOPHIA_PS_INVALID);
    if (!r->count) {
      s->stage = T_CLUNK;
      return 0;
    }
    memcpy(s->bytes + s->used, r->data, r->count);
    s->used += r->count;
    return 0;
  case T_CLUNK:
  case R_CLUNK:
    if (r->type != 121)
      return r->type == 7 ? (s->remote_error = r->error, SOPHIA_PS_REMOTE)
                          : SOPHIA_PS_INVALID;
    if (s->stage == T_CLUNK)
      s->stage = R_CLUNK;
    else if (s->failure)
      return s->failure;
    else
      s->stage = READY;
    return 0;
  default:
    return SOPHIA_PS_INVALID;
  }
}
int sophia_pcv_init(struct sophia_pcv *s, struct sophia_po *o, uint64_t now,
                    uint64_t deadline) {
  struct sophia_9p_client *w;
  size_t bytes, i;
  if (!s || !o || !sophia_po_ready(o))
    return SOPHIA_PS_INVALID;
  if (now < o->now)
    return SOPHIA_PS_CLOCK_REGRESSION;
  if (deadline <= now)
    return SOPHIA_PS_DEADLINE;
  w = o->wire;
  if (!w || w->terminal || w->phase != 2 || w->fid_count != 1 ||
      w->fids[0] != o->root || o->root == SOPHIA_9P_NOFID || w->rx_used ||
      w->capacity < 2 || w->capacity > SOPHIA_9P_REQUESTS || w->fid_limit < 3 ||
      w->msize < 512 || w->msize > 65536)
    return SOPHIA_PS_INVALID;
  bytes = sophia_9p_storage_bytes(w->offered, w->capacity);
  if (!bytes || !disjoint(s, sizeof *s, o, sizeof *o) ||
      !disjoint(s, sizeof *s, w, sizeof *w) ||
      !disjoint(s, sizeof *s, w->storage, bytes))
    return SOPHIA_PS_INVALID;
  for (i = 0; i < 2u * w->capacity; ++i)
    if (w->slots[i].state)
      return SOPHIA_PS_INVALID;
  memset(s, 0, sizeof *s);
  s->opening = o;
  s->now = now;
  s->deadline = deadline;
  s->reader = s->transfer = SOPHIA_9P_NOFID;
  s->stage = P_WALK;
  sophia_po_close(o);
  return s->error = drive(s);
}
int sophia_pcv_open(const struct sophia_pcv *s) {
  return s && !s->error && s->stage == IDLE;
}
int sophia_pcv_fetch(struct sophia_pcv *s, void *storage, size_t capacity,
                     uint64_t now, uint64_t deadline) {
  struct sophia_9p_client *w;
  size_t bytes;
  if (!sophia_pcv_open(s) || !storage || capacity < SOPHIA_PCV_MAX_BYTES)
    return SOPHIA_PS_INVALID;
  if (now < s->now)
    return SOPHIA_PS_CLOCK_REGRESSION;
  /* The init deadline bounds the whole reader, idle time included. */
  if (now >= s->deadline)
    return s->error = SOPHIA_PS_DEADLINE;
  if (deadline <= now)
    return SOPHIA_PS_DEADLINE;
  w = s->opening->wire;
  bytes = sophia_9p_storage_bytes(w->offered, w->capacity);
  if (!disjoint(storage, capacity, s, sizeof *s) ||
      !disjoint(storage, capacity, s->opening, sizeof *s->opening) ||
      !disjoint(storage, capacity, w, sizeof *w) ||
      !disjoint(storage, capacity, w->storage, bytes))
    return SOPHIA_PS_INVALID;
  s->bytes = storage;
  s->capacity = capacity;
  s->now = now;
  if (deadline < s->deadline)
    s->deadline = deadline;
  s->stage = T_WALK;
  return s->error = drive(s);
}
int sophia_pcv_result(const struct sophia_pcv *s, const void **bytes,
                      size_t *length) {
  if (!s || !bytes || !length || s->error || s->stage != READY)
    return 0;
  *bytes = s->bytes;
  *length = s->used;
  return 1;
}
int sophia_pcv_dispatch(struct sophia_pcv *s, uint64_t now, size_t budget) {
  struct sophia_9p_reply reply;
  struct sophia_9p_client *w;
  int r;
  if (!s)
    return SOPHIA_PS_INVALID;
  if (now < s->now)
    return SOPHIA_PS_CLOCK_REGRESSION;
  if (s->error)
    return s->error;
  s->now = now;
  if (s->stage == READY)
    return 0;
  if (now >= s->deadline)
    return s->error = SOPHIA_PS_DEADLINE;
  if (s->stage == IDLE)
    return 0;
  w = s->opening->wire;
  r = sophia_9p_service(w, budget);
  if (r < 0)
    return s->error = wire_error(s, r);
  r = sophia_9p_peek(w, &reply);
  if (r == SOPHIA_9P_AGAIN)
    return 0;
  if (r)
    return s->error = wire_error(s, r);
  if (!s->active || reply.handle.slot != s->pending.slot ||
      reply.handle.serial != s->pending.serial)
    return s->error = SOPHIA_PS_INVALID;
  r = accept(s, &reply);
  if (r)
    return s->error = r;
  r = sophia_9p_consume(w, reply.handle);
  if (r)
    return s->error = wire_error(s, r);
  s->active = 0;
  return s->error = drive(s);
}
int sophia_pcv_wants_write(const struct sophia_pcv *s) {
  return s && !s->error && s->opening &&
         sophia_9p_wants_write(s->opening->wire);
}
size_t sophia_pcv_received(const struct sophia_pcv *s) {
  return s ? s->used : 0;
}
int sophia_pcv_finish(struct sophia_pcv *s, const void **bytes,
                      size_t *length) {
  if (!sophia_pcv_result(s, bytes, length))
    return SOPHIA_PS_INVALID;
  s->opening->now = s->now;
  s->opening->error = 0;
  s->opening = NULL;
  s->error = SOPHIA_PS_CLOSED;
  return 0;
}
void sophia_pcv_close(struct sophia_pcv *s) {
  if (s && !s->error)
    s->error = SOPHIA_PS_CLOSED;
}
