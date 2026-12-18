#define _POSIX_C_SOURCE 200809L
#include "sophia_launch_auth.h"
#include "sophia_9p_local.h"
#include <stdio.h>
#include "sophia_namespace.h"
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
static uint64_t now(void) {
  struct timespec t;
  assert(clock_gettime(CLOCK_MONOTONIC, &t) == 0);
  return (uint64_t)t.tv_sec * 1000 + (uint64_t)t.tv_nsec / 1000000;
}
static struct sophia_9p_local local;
static int step(struct sophia_9p_client *p, uint64_t end) {
  struct pollfd f[2] = {{p->fd, POLLIN, 0}, {-1, 0, 0}};
  int immediate = 0;
  if (local.wire) {
    immediate = sophia_9p_local_interest(&local, &f[0].events, &f[1].events);
    if (immediate < 0) return -1;
    if (f[1].events) f[1].fd = local.side;
    if (local.deadline && local.deadline < end) end = local.deadline;
  } else if (sophia_9p_wants_write(p)) f[0].events |= POLLOUT;
  uint64_t at = now();
  if (!immediate && at < end) assert(poll(f, 2, (int)(end - at)) >= 0);
  return local.wire ? sophia_9p_local_service(&local, 65536, now())
                    : sophia_9p_service(p, 65536);
}
static int answer(struct sophia_9p_client *p, int portal) {
  struct sophia_9p_reply r;
  uint64_t end = now() + 3000;
  while (now() < end) {
    int rc;
    if (step(p, end))
      return 0;
    rc = sophia_9p_peek(p, &r);
    if (!rc) {
      static const char prefix[] = "sophia-portal-client version=1 ";
      int ok = r.type == 117 && r.count > 0;
      if (ok && portal)
        assert(r.count >= sizeof prefix - 1 && !memcmp(r.data, prefix, sizeof prefix - 1));
      assert(!sophia_9p_consume(p, r.handle));
      return ok;
    }
    assert(rc == SOPHIA_9P_AGAIN);
  }
  assert(0 && "response deadline");
  return 0;
}
static void check(int portal) {
  const char *service = portal ? "portal-client" : "inspection";
  struct sophia_ns_discovery names;
  struct sophia_ns_result r;
  struct sophia_la_client auth;
  struct sophia_9p_client role, relay;
  struct sophia_9p_handle tag;
  uint32_t fid;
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
  fd = sophia_ns_connect(directory, &names, portal ? "roles/portal" : "roles/status");
  assert(fd >= 0);
  assert(!sophia_9p_init(&role, fd, 65536, 2, 8, a, n));
  assert(!sophia_9p_init(&relay, channel, 65536, 2, 8, b, n));
  assert(!sophia_la_init(&auth, &role, &relay, "namespace-client", service,
                         now()));
  deadline = now() + 5000;
  while (!sophia_la_ready(&auth)) {
    struct pollfd f[2] = {
        {fd, POLLIN | (sophia_9p_wants_write(&role) ? POLLOUT : 0), 0},
        {channel, POLLIN | (sophia_9p_wants_write(&relay) ? POLLOUT : 0), 0}};
    assert(now() < deadline && poll(f, 2, 10) >= 0);
    assert(!sophia_la_service(&auth, now(), 65536));
  }
  int (*opener)(int, struct sophia_9p_client *, uint32_t, struct sophia_9p_local *, uint32_t *) =
      portal ? sophia_ns_portal_open : sophia_ns_inspection_open;
  assert(!opener(directory, &role, sophia_la_root(&auth), &local, &fid));
  fprintf(stderr, "C provisioned %s selected %s\n", service,
          sophia_9p_local_active(&local) ? "ring" : "socket");
  assert(!sophia_9p_read(&role, fid, 0, 65000, &tag) && answer(&role, portal));
  assert(!sophia_ns_provision_borrowed(root, 0, SOPHIA_NS_REVOKE, NULL, grant,
                                       &r));
  assert(sophia_ns_provision_borrowed(root, 0, SOPHIA_NS_RENEW, NULL, grant,
                                      &r) < 0 &&
         errno == ENOENT);
  assert(sophia_9p_read(&role, fid, 0, 65000, &tag) || !answer(&role, portal));
  sophia_9p_local_end(&local);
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
}
int main(void) {
  check(0);
  memset(&local, 0, sizeof local);
  check(1);
  return 0;
}
