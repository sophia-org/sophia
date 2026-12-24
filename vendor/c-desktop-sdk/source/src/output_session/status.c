#include "internal.h"

/* The optional status line (Sophia t257). It has its own fid and stage so a
 * status read never delays the topology fetch an announcement owes, and a
 * result nobody took holds no wire resource. */
static int number(const uint8_t **p, const uint8_t *end, const char *prefix,
                  uint64_t *out) {
  size_t n = strlen(prefix);
  const uint8_t *first;
  uint64_t x = 0;
  if ((size_t)(end - *p) < n || memcmp(*p, prefix, n))
    return -1;
  *p += n;
  first = *p;
  while (*p != end && **p >= '0' && **p <= '9') {
    unsigned d = **p - '0';
    if (x > (UINT64_MAX - d) / 10)
      return -1;
    x = x * 10 + d;
    ++*p;
  }
  if (*p == first || (*p - first > 1 && *first == '0'))
    return -1;
  *out = x;
  return 0;
}
/* Requests need a Ready session, so `selected=none` is a contradiction. */
static int line(struct sophia_os *s) {
  const uint8_t *p = s->status_bytes, *end = p + s->status_used;
  uint64_t epoch, selected, records, bytes;
  if (number(&p, end, "sophia-output-status version=1 epoch=", &epoch) ||
      number(&p, end, " selected=", &selected) ||
      number(&p, end, " journal_records=", &records) ||
      number(&p, end, " journal_bytes=", &bytes) || end - p != 1 ||
      *p != '\n' || epoch != s->epoch || selected != s->selected ||
      records > s->limits.journal_records || bytes > s->limits.journal_bytes ||
      !records != !bytes || bytes < records * SOPHIA_OF_HEADER_BYTES)
    return SOPHIA_9P_INVALID;
  s->status = (struct sophia_os_status){epoch, selected, (uint32_t)records,
                                        (uint32_t)bytes, 1};
  return 0;
}
int sophia_os_request_status(struct sophia_os *s) {
  if (!s)
    return SOPHIA_9P_ARGUMENT;
  if (os_final(s))
    return s->terminal;
  if (s->state != SOPHIA_OS_READY)
    return SOPHIA_9P_ARGUMENT;
  if (s->status_stage != OS_STATUS_IDLE || s->status_ready)
    return SOPHIA_9P_BUSY;
  s->status_used = 0;
  s->status_stage = OS_STATUS_WALK;
  s->drive_pending = 1;
  return 0;
}
int sophia_os_take_status(struct sophia_os *s, struct sophia_os_status *out) {
  if (!s || !out)
    return SOPHIA_9P_ARGUMENT;
  if (os_final(s))
    return s->terminal;
  if (s->status_stage != OS_STATUS_IDLE)
    return SOPHIA_9P_AGAIN;
  if (!s->status_ready)
    return SOPHIA_9P_ARGUMENT;
  *out = s->status;
  s->status_ready = 0;
  return 0;
}
int os_status_drive(struct sophia_os *s) {
  int r;
  if (s->status_op.active || s->status_stage == OS_STATUS_IDLE)
    return 0;
  if (s->status_stage == OS_STATUS_WALK) {
    const char *name = "status";
    r = sophia_9p_walk(s->wire, s->root, &name, 1, &s->status_op.handle,
                       &s->status_fid);
  } else if (s->status_stage == OS_STATUS_OPEN)
    r = sophia_9p_lopen(s->wire, s->status_fid, 0, &s->status_op.handle);
  else if (s->status_stage == OS_STATUS_READ) {
    size_t n = sizeof(s->status_bytes) - s->status_used;
    if (!n)
      n = 1; /* EOF probe at the cap, never appended. */
    if (n > s->wire->msize - 11u)
      n = s->wire->msize - 11u;
    if (s->status_iounit && n > s->status_iounit)
      n = s->status_iounit;
    r = sophia_9p_read(s->wire, s->status_fid, s->status_used, (uint32_t)n,
                       &s->status_op.handle);
  } else
    r = sophia_9p_clunk(s->wire, s->status_fid, &s->status_op.handle);
  return os_started(&s->status_op, r);
}
int os_status_reply(struct sophia_os *s, const struct sophia_9p_reply *r) {
  if (r->type == 7) {
    s->remote_error = r->error;
    /* Only a walk that finds no such name is an older server. */
    if (s->status_stage != OS_STATUS_WALK || r->error != 2)
      return SOPHIA_9P_INVALID;
    s->status = (struct sophia_os_status){0};
    s->status_ready = 1;
    s->status_stage = OS_STATUS_IDLE;
    return 0;
  }
  switch (s->status_stage) {
  case OS_STATUS_WALK:
    if (r->type != 111 || r->count != 1 || r->qid.type)
      return SOPHIA_9P_INVALID;
    s->status_stage = OS_STATUS_OPEN;
    break;
  case OS_STATUS_OPEN:
    if (r->type != 13 || r->qid.type)
      return SOPHIA_9P_INVALID;
    s->status_iounit = r->iounit;
    s->status_stage = OS_STATUS_READ;
    break;
  case OS_STATUS_READ:
    if (r->type != 117 ||
        r->count > sizeof(s->status_bytes) - s->status_used)
      return SOPHIA_9P_INVALID;
    if (r->count) {
      memcpy(s->status_bytes + s->status_used, r->data, r->count);
      s->status_used += r->count;
      break;
    }
    /* Refused here, at dispatch, whether or not anyone takes it. */
    if (line(s))
      return SOPHIA_9P_INVALID;
    s->status_stage = OS_STATUS_CLUNK;
    break;
  case OS_STATUS_CLUNK:
    if (r->type != 121)
      return SOPHIA_9P_INVALID;
    s->status_ready = 1;
    s->status_stage = OS_STATUS_IDLE;
    break;
  default:
    return SOPHIA_9P_INVALID;
  }
  return 0;
}
