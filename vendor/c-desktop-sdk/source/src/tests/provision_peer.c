#define _POSIX_C_SOURCE 200809L
#include "sophia_launch_auth.h"
#include "sophia_namespace.h"
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdint.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>
static uint64_t now(void) {
  struct timespec t;
  assert(clock_gettime(CLOCK_MONOTONIC, &t) == 0);
  return (uint64_t)t.tv_sec * 1000 + (uint64_t)t.tv_nsec / 1000000;
}
static int answer(struct sophia_9p_client *p, unsigned type) {
  struct sophia_9p_reply r;
  uint64_t end = now() + 3000;
  while (now() < end) {
    struct pollfd f = {p->fd, POLLIN, 0};
    int rc;
    if (sophia_9p_service(p, 65536))
      return 0;
    rc = sophia_9p_peek(p, &r);
    if (!rc) {
      int ok = r.type == type && (type != 117 || r.count > 0);
      assert(!sophia_9p_consume(p, r.handle));
      return ok;
    }
    assert(rc == SOPHIA_9P_AGAIN);
    if (sophia_9p_wants_write(p))
      f.events |= POLLOUT;
    assert(poll(&f, 1, 10) >= 0);
  }
  assert(0 && "response deadline");
  return 0;
}
int main(void) {
  struct sophia_ns_discovery names;
  struct sophia_ns_result r;
  struct sophia_la_client auth;
  struct sophia_9p_client role, relay;
  struct sophia_9p_handle tag;
  uint32_t fid;
  const char *file = "snapshot";
  size_t n = sophia_9p_storage_bytes(65536, 2);
  void *a = malloc(n), *b = malloc(n);
  int root = sophia_ns_open(getenv(SOPHIA_NS_DIRECTORY_ENV), &names);
  int directory, fd, channel, copy;
  uint64_t grant, deadline;
  assert(root >= 0 && a && b);
  assert(sophia_ns_provision_borrowed(root, 0, SOPHIA_NS_ISSUE, "forbidden", 0,
                                      &r) < 0 &&
         errno == EACCES);
  assert(!sophia_ns_provision_borrowed(root, 0, SOPHIA_NS_ISSUE, "inspect", 0,
                                       &r));
  grant = r.grant;
  channel = r.relay;
  directory = sophia_ns_open(r.directory, &names);
  assert(directory >= 0);
  assert(!sophia_ns_provision_borrowed(root, 0, SOPHIA_NS_LIST, NULL, 0, &r));
  assert(r.count == 1 && r.grants[0].grant == grant);
  assert(sophia_ns_provision_borrowed(root, 0, SOPHIA_NS_ISSUE, "inspect", 0,
                                      &r) < 0 &&
         errno == EACCES);
  assert(
      !sophia_ns_provision_borrowed(root, 0, SOPHIA_NS_RENEW, NULL, grant, &r));
  fd = sophia_ns_connect(directory, &names, "roles/status");
  assert(fd >= 0);
  assert(!sophia_9p_init(&role, fd, 65536, 2, 8, a, n));
  assert(!sophia_9p_init(&relay, channel, 65536, 2, 8, b, n));
  assert(!sophia_la_init(&auth, &role, &relay, "namespace-client", "inspection",
                         now()));
  deadline = now() + 5000;
  while (!sophia_la_ready(&auth)) {
    struct pollfd f[2] = {
        {fd, POLLIN | (sophia_9p_wants_write(&role) ? POLLOUT : 0), 0},
        {channel, POLLIN | (sophia_9p_wants_write(&relay) ? POLLOUT : 0), 0}};
    assert(now() < deadline && poll(f, 2, 10) >= 0);
    assert(!sophia_la_service(&auth, now(), 65536));
  }
  assert(!sophia_9p_walk(&role, sophia_la_root(&auth), &file, 1, &tag, &fid) &&
         answer(&role, 111));
  assert(!sophia_9p_lopen(&role, fid, 0, &tag) && answer(&role, 13));
  assert(!sophia_9p_read(&role, fid, 0, 65000, &tag) && answer(&role, 117));
  assert(!sophia_ns_provision_borrowed(root, 0, SOPHIA_NS_REVOKE, NULL, grant,
                                       &r));
  assert(sophia_ns_provision_borrowed(root, 0, SOPHIA_NS_RENEW, NULL, grant,
                                      &r) < 0 &&
         errno == ENOENT);
  assert(sophia_9p_read(&role, fid, 0, 65000, &tag) || !answer(&role, 117));
  copy = dup(0);
  assert(copy >= 0 &&
         !sophia_ns_provision(root, copy, SOPHIA_NS_ISSUE, "inspect", 0, &r));
  assert(fcntl(copy, F_GETFD) < 0 && errno == EBADF);
  assert(r.grant > grant);
  grant = r.grant;
  close(channel);
  channel = r.relay;
  assert(!sophia_ns_provision_borrowed(root, 0, SOPHIA_NS_RESET, NULL, 0, &r));
  assert(sophia_ns_provision_borrowed(root, 0, SOPHIA_NS_RENEW, NULL, grant,
                                      &r) < 0 &&
         errno == ENOENT);
  close(channel);
  close(root);
  close(fd);
  close(directory);
  free(a);
  free(b);
  return 0;
}
