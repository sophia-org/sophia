/* Independent services client for Sophia's joined host test, which launches it
 * with an endpoint and a launch channel. One argument: provider or reader.
 *
 * The provider answers its first demand and leaves when demand ends. The
 * reader leaves once it has read that value. */
#define _POSIX_C_SOURCE 200809L
#include "sophia_launch_auth.h"
#include "sophia_service_session.h"
#include <assert.h>
#include <fcntl.h>
#include <poll.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

static uint64_t now_ms(void) {
  struct timespec t;
  assert(!clock_gettime(CLOCK_MONOTONIC, &t));
  return (uint64_t)t.tv_sec * 1000 + (uint64_t)t.tv_nsec / 1000000;
}
static int inherited(const char *name) {
  const char *value = getenv(name);
  int fd;
  assert(value && *value && !value[strspn(value, "0123456789")]);
  fd = atoi(value);
  assert(fd > STDERR_FILENO && !fcntl(fd, F_SETFD, FD_CLOEXEC));
  return fd;
}
/* Session sets exactly one of the two variables. */
static int endpoint(void) {
  struct sockaddr_un address = {0};
  const char *path = getenv("SOPHIA_SERVICE_9P_SOCKET");
  int fd;
  assert(!path != !getenv("SOPHIA_SERVICE_9P_FD"));
  if (!path)
    return inherited("SOPHIA_SERVICE_9P_FD");
  assert(strlen(path) < sizeof address.sun_path);
  address.sun_family = AF_UNIX;
  strcpy(address.sun_path, path);
  fd = socket(AF_UNIX, SOCK_STREAM, 0);
  assert(fd >= 0 && !fcntl(fd, F_SETFD, FD_CLOEXEC));
  assert(!connect(fd, (struct sockaddr *)&address, sizeof address));
  return fd;
}
static struct pollfd interest(const struct sophia_9p_client *wire) {
  struct pollfd p;
  p.fd = wire->fd;
  p.events = (short)(POLLIN | (sophia_9p_wants_write(wire) ? POLLOUT : 0));
  p.revents = 0;
  return p;
}
int main(int argc, char **argv) {
  static unsigned char role_storage[9 * 4096], relay_storage[9 * 4096];
  static struct sophia_9p_client role, relay;
  static struct sophia_la_client login;
  static struct sophia_service_session s;
  struct sophia_service_facts sample = {0}, facts;
  uint64_t deadline = now_ms() + 10000, generation, at, published = 0;
  int provider, active;
  assert(argc == 2);
  provider = !strcmp(argv[1], "provider");
  assert(provider || !strcmp(argv[1], "reader"));
  sample.state = SOPHIA_SERVICE_AVAILABLE;
  sample.present = SOPHIA_SERVICE_CPU_BUSY | SOPHIA_SERVICE_LOGICAL_CPUS;
  sample.cpu_busy_permille = 250;
  sample.logical_cpus = 8;
  alarm(20);

  assert(!sophia_9p_init(&relay, inherited("SOPHIA_LAUNCH_AUTH_FD"), 4096, 4, 8,
                         relay_storage, sizeof relay_storage));
  assert(!sophia_9p_init(&role, endpoint(), 4096, 4, 8, role_storage,
                         sizeof role_storage));
  assert(!sophia_la_init(&login, &role, &relay, "service", argv[1], now_ms()));
  while (!sophia_la_ready(&login)) {
    struct pollfd fds[2];
    fds[0] = interest(&role);
    fds[1] = interest(&relay);
    assert(poll(fds, 2, 10) >= 0);
    assert(!sophia_la_service(&login, now_ms(), 65536));
  }
  assert(!sophia_service_init(
      &s, &role, sophia_la_root(&login),
      provider ? SOPHIA_SERVICE_PROVIDER : SOPHIA_SERVICE_READER,
      provider ? SOPHIA_SERVICE_SYSTEM : 0, now_ms(), deadline));
  for (;;) {
    struct pollfd fd = interest(&role);
    assert(now_ms() < deadline && poll(&fd, 1, 10) >= 0);
    assert(!sophia_service_dispatch(&s, now_ms(), 65536));
    if (sophia_service_publish_at(&s, &at) && now_ms() >= at && !published) {
      assert(sophia_service_demand(&s, &generation, &active));
      assert(!sophia_service_publish(&s, generation, &sample, now_ms()));
      published = generation;
    }
    /* The only reader leaves once it has the value. */
    if (published && sophia_service_demand(&s, &generation, &active) &&
        !active) {
      assert(generation > published);
      assert(sophia_service_outcome(&s) == SOPHIA_SERVICE_ACCEPTED);
      break;
    }
    if (sophia_service_system(&s, &generation, &facts)) {
      if (facts.state == SOPHIA_SERVICE_AVAILABLE) {
        assert(facts.present == sample.present &&
               facts.cpu_busy_permille == 250 && facts.logical_cpus == 8);
        break;
      }
      assert(facts.state == SOPHIA_SERVICE_WAITING);
    }
  }
  sophia_service_close(&s);
  return 0;
}
