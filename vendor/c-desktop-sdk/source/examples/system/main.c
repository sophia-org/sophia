/* Prints the host's processor, memory and swap use, one line for each change.
 *
 * Run it with a namespace recipe that grants `services "system"`:
 *   sophia launch --socket SOCKET --recipe NAME -- /path/to/sophia-system-c
 *
 * It prints to standard error, which Session keeps with the login's records.
 * It holds one reader connection until Session ends it. While it runs, the
 * provider samples. */
#define _POSIX_C_SOURCE 200809L
#include "sophia_launch_auth.h"
#include "sophia_namespace.h"
#include "sophia_service_session.h"
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <limits.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

#define INTERFACE "service-reader"
#define STORAGE (9 * 4096)

static struct sophia_9p_client role, relay;

static int fail(const char *what) {
  fprintf(stderr, "sophia-system-c: %s\n", what);
  return EXIT_FAILURE;
}
static uint64_t now_ms(void) {
  struct timespec t;
  if (clock_gettime(CLOCK_MONOTONIC, &t))
    exit(fail("no monotonic clock"));
  return (uint64_t)t.tv_sec * 1000 + (uint64_t)t.tv_nsec / 1000000;
}
static struct pollfd interest(const struct sophia_9p_client *wire) {
  struct pollfd p;
  p.fd = wire->fd;
  p.events = (short)(POLLIN | (sophia_9p_wants_write(wire) ? POLLOUT : 0));
  p.revents = 0;
  return p;
}
/* The channel that proves which launch this process is. */
static int launch_channel(void) {
  const char *value = getenv("SOPHIA_LAUNCH_AUTH_FD");
  long fd;
  if (!value || !*value || value[strspn(value, "0123456789")])
    return -1;
  errno = 0;
  fd = strtol(value, NULL, 10);
  if (errno || fd <= STDERR_FILENO || fd > INT_MAX ||
      fcntl((int)fd, F_SETFD, FD_CLOEXEC))
    return -1;
  return (int)fd;
}
/* The recipe chooses the endpoint's name, so look for the interface. */
static int connect_services(void) {
  static struct sophia_ns_discovery names;
  const char *path = getenv(SOPHIA_NS_DIRECTORY_ENV);
  int directory = path ? sophia_ns_open(path, &names) : -1, fd = -1;
  size_t i;
  if (directory < 0)
    return -1;
  for (i = 0; i < names.count && fd < 0; i++) {
    const struct sophia_ns_endpoint *e = &names.endpoints[i];
    if (e->protocol == SOPHIA_NS_9P2000L && e->version == 1 &&
        !strcmp(e->interface, INTERFACE))
      fd = sophia_ns_connect(directory, &names, e->path);
  }
  close(directory);
  return fd;
}
static int login(uint32_t *root) {
  static unsigned char role_storage[STORAGE], relay_storage[STORAGE];
  static struct sophia_la_client auth;
  int channel = launch_channel(), fd = connect_services();
  if (channel < 0 || fd < 0 ||
      sophia_9p_init(&role, fd, 4096, 4, 8, role_storage, STORAGE) ||
      sophia_9p_init(&relay, channel, 4096, 4, 8, relay_storage, STORAGE) ||
      sophia_la_init(&auth, &role, &relay, "namespace-client", INTERFACE,
                     now_ms()))
    return -1;
  while (!sophia_la_ready(&auth)) {
    struct pollfd fds[2];
    fds[0] = interest(&role);
    fds[1] = interest(&relay);
    if ((poll(fds, 2, 20) < 0 && errno != EINTR) ||
        sophia_la_service(&auth, now_ms(), 65536))
      return -1;
  }
  *root = sophia_la_root(&auth);
  return 0;
}
/* A fact that the host could not measure is left out, never shown as zero. */
static void show(const struct sophia_service_facts *f) {
  if (f->state != SOPHIA_SERVICE_AVAILABLE) {
    fputs(f->state == SOPHIA_SERVICE_UNSUPPORTED ? "unsupported\n" : "waiting\n",
          stderr);
  } else {
    fputs("available", stderr);
    if (f->present & SOPHIA_SERVICE_CPU_BUSY)
      fprintf(stderr, " cpu=%u.%u%%", f->cpu_busy_permille / 10u,
              f->cpu_busy_permille % 10u);
    if (f->present & SOPHIA_SERVICE_LOGICAL_CPUS)
      fprintf(stderr, " cpus=%u", (unsigned)f->logical_cpus);
    if (f->present & SOPHIA_SERVICE_MEMORY)
      fprintf(stderr, " memory=%" PRIu64 "/%" PRIu64, f->memory_used_bytes,
              f->memory_total_bytes);
    if (f->present & SOPHIA_SERVICE_SWAP)
      fprintf(stderr, " swap=%" PRIu64 "/%" PRIu64, f->swap_used_bytes,
              f->swap_total_bytes);
    fputc('\n', stderr);
  }
}
int main(void) {
  static struct sophia_service_session session;
  struct sophia_service_facts facts;
  uint64_t shown = 0, generation, now, wake;
  int visible = 0;
  uint32_t root;
  if (login(&root))
    return fail("no services endpoint, or login refused");
  now = now_ms();
  if (sophia_service_init(&session, &role, root, SOPHIA_SERVICE_READER, 0, now,
                          now + 10000))
    return fail("invalid session");
  for (;;) {
    struct pollfd fd = interest(&role);
    int timeout = -1;
    now = now_ms();
    if (sophia_service_next_wake(&session, &wake))
      timeout = wake <= now ? 0 : wake - now > 1000 ? 1000 : (int)(wake - now);
    if (poll(&fd, 1, timeout) < 0 && errno != EINTR)
      return fail("poll");
    if (sophia_service_dispatch(&session, now_ms(), 65536))
      return fail("the connection ended");
    if (sophia_service_system(&session, &generation, &facts)) {
      if (!visible || generation != shown)
        show(&facts);
      visible = 1;
      shown = generation;
    } else if (visible) {
      visible = 0;
      /* A lock hides the value. */
      fputs("hidden\n", stderr);
    }
  }
}
