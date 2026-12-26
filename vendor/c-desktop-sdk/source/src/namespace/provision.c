#define _POSIX_C_SOURCE 200809L
#include "internal.h"
#include "sophia_9p_client.h"
#include <errno.h>
#include <unistd.h>
#ifdef __linux__
#include <inttypes.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>

static const char api[] =
    "sophia_provision_v1\ntransport=9P2000.L\nticket_bytes=32\nrequest=issue,"
    "renew,revoke,revoke-all,list\n";
struct wire {
  struct sophia_9p_client client;
  struct sophia_9p_handle tag;
  uint32_t root;
  uint64_t end;
};
static uint64_t now(void) {
  struct timespec ts;
  if (clock_gettime(CLOCK_MONOTONIC, &ts))
    return UINT64_MAX;
  return (uint64_t)ts.tv_sec * 1000 + (uint64_t)ts.tv_nsec / 1000000;
}
/* Consume one exact response. A result read alone may report EAGAIN. */
static int reply(struct wire *w, unsigned type, unsigned char *data,
                 size_t limit) {
  struct sophia_9p_reply r;
  int rc;
  for (;;) {
    struct pollfd p = {w->client.fd, POLLIN, 0};
    uint64_t t = now();
    if (t >= w->end) {
      errno = ETIMEDOUT;
      return -1;
    }
    if (sophia_9p_service(&w->client, 65536)) {
      errno = EIO;
      return -1;
    }
    rc = sophia_9p_peek(&w->client, &r);
    if (rc != SOPHIA_9P_AGAIN)
      break;
    if (sophia_9p_wants_write(&w->client))
      p.events |= POLLOUT;
    if (poll(&p, 1, (int)(w->end - t)) < 0 && errno != EINTR)
      return -1;
  }
  errno = EPROTO;
  if (rc || r.handle.serial != w->tag.serial || r.handle.slot != w->tag.slot)
    return -1;
  if (r.type == 7 && r.error == SOPHIA_9P_EAGAIN)
    rc = -2;
  else if (r.type != type)
    return -1;
  else if (data) {
    if (r.count > limit)
      return -1;
    if (r.count)
      memcpy(data, r.data, r.count);
    rc = (int)r.count;
  } else if ((type == 111 || type == 119) && r.count != limit)
    return -1;
  if (sophia_9p_consume(&w->client, r.handle))
    return -1;
  return rc;
}
static int open_file(struct wire *w, const char *name, unsigned mode,
                     uint32_t *fid) {
  return sophia_9p_walk(&w->client, w->root, &name, 1, &w->tag, fid) ||
         reply(w, 111, NULL, 1) ||
         sophia_9p_lopen(&w->client, *fid, mode, &w->tag) ||
         reply(w, 13, NULL, 0);
}
static int read_file(struct wire *w, const char *name, unsigned char *buf,
                     uint32_t limit, int retry) {
  uint32_t fid;
  int n;
  if (open_file(w, name, 0, &fid))
    return -1;
  for (;;) {
    if (sophia_9p_read(&w->client, fid, 0, limit + 1, &w->tag))
      return -1;
    n = reply(w, 117, buf, limit);
    if (n != -2 || !retry)
      return n;
    (void)poll(NULL, 0, 2);
  }
}
static int run(struct wire *w, int *issuer, int consume,
               enum sophia_ns_operation op, const char *recipe, uint64_t grant,
               struct sophia_ns_result *out) {
  static const char *const ops[] = {"",       "issue",      "renew",
                                    "revoke", "revoke-all", "list"};
  char data[192], id[24] = "null", name[68] = "null";
  unsigned char packet[112] = {1}, buf[16384];
  uint32_t fid;
  size_t size = 48, k;
  int n;
  errno = EINVAL;
  if (op < 1 || op > 5 ||
      (op == SOPHIA_NS_ISSUE ? !sophia_ns_recipe_valid(recipe)
                             : recipe != NULL) ||
      ((op == SOPHIA_NS_RENEW || op == SOPHIA_NS_REVOKE) != (grant != 0)))
    return -1;
  packet[4] = (unsigned char)op;
  if (recipe) {
    snprintf(name, sizeof name, "\"%s\"", recipe);
    memcpy(packet + 48, recipe, strlen(recipe));
    size += strlen(recipe);
  }
  if (grant)
    snprintf(id, sizeof id, "%" PRIu64, grant);
  for (k = 0; k < 8; k++)
    packet[40 + k] = (unsigned char)(grant >> (8 * k));
  n = snprintf(
      data, sizeof data,
      "{\"version\":1,\"operation\":\"%s\",\"recipe\":%s,\"grant\":%s}",
      ops[op], name, id);
  if (n < 0 || (size_t)n >= sizeof data)
    return -1;
  errno = EPROTO;
  if (sophia_9p_version(&w->client, &w->tag) || reply(w, 101, NULL, 0) ||
      sophia_9p_attach(&w->client, "", "sophia-provision-v1", &w->tag,
                       &w->root) ||
      reply(w, 105, NULL, 0) ||
      read_file(w, "api", buf, sizeof api - 1, 0) != (int)sizeof api - 1 ||
      memcmp(buf, api, sizeof api - 1) || open_file(w, "request", 1, &fid) ||
      sophia_9p_write(&w->client, fid, 0, data, (size_t)n, &w->tag) ||
      reply(w, 119, NULL, (size_t)n) ||
      read_file(w, "ticket", packet + 8, 32, 0) != 32)
    return -1;
  if (now() >= w->end || send(*issuer, packet, size,
                              MSG_NOSIGNAL | MSG_DONTWAIT) != (ssize_t)size) {
    errno = EAGAIN;
    return -1;
  }
  if (consume) {
    close(*issuer);
    *issuer = -1;
  }
  n = read_file(w, "result", buf, sizeof buf, 1);
  if (n < 0)
    return -1;
  return sophia_ns_parse_result(buf, (size_t)n, op, out);
}
#endif

static int exchange(int dir, int issuer, int consume,
                    enum sophia_ns_operation op, const char *recipe,
                    uint64_t grant, struct sophia_ns_result *out) {
#ifdef __linux__
  struct wire w;
  size_t bytes = sophia_9p_storage_bytes(65536, 1);
  int rc = -1, fd = -1, saved;
  void *storage = NULL;
  w.end = now() + 5000;
  errno = EINVAL;
  if (dir < 0 || issuer < 0 || !out || issuer == dir)
    goto done;
  fd = sophia_ns_connect_path(dir, "provision");
  if (fd < 0)
    goto done;
  storage = malloc(bytes);
  if (!storage || sophia_9p_init(&w.client, fd, 65536, 1, 8, storage, bytes))
    goto done;
  rc = run(&w, &issuer, consume, op, recipe, grant, out);
  if (!rc && op == SOPHIA_NS_ISSUE) {
    out->relay = fd;
    fd = -1;
  }
done:
  saved = errno;
  free(storage);
  if (fd >= 0)
    close(fd);
  if (consume && issuer >= 0)
    close(issuer);
  errno = saved;
  return rc;
#else
  (void)dir;
  (void)op;
  (void)recipe;
  (void)grant;
  (void)out;
  if (consume && issuer >= 0)
    close(issuer);
  errno = ENOTSUP;
  return -1;
#endif
}
int sophia_ns_provision(int d, int i, enum sophia_ns_operation op,
                        const char *r, uint64_t g,
                        struct sophia_ns_result *out) {
  return exchange(d, i, 1, op, r, g, out);
}
int sophia_ns_provision_borrowed(int d, int i, enum sophia_ns_operation op,
                                 const char *r, uint64_t g,
                                 struct sophia_ns_result *out) {
  return exchange(d, i, 0, op, r, g, out);
}
