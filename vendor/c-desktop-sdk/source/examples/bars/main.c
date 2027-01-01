/* The fixed trial of a bar on every output. See bars.h.
 *
 * Session starts it as a shell component with the `bar` role, without arguments, and gives it
 * SOPHIA_LAUNCH_AUTH_FD and SOPHIA_PIXEL_SOURCE_FDS. Built only with OUTPUT_BAR=1, twice: the
 * second time with BARS_POINTER, which also asks for TARGET_POINTER. It ends with 0 when
 * Session closes the connection or sends SIGTERM. */
#define _POSIX_C_SOURCE 200809L
#include "bars.h"
#include "sophia_desktop_connection.h"
#include "sophia_launch_auth.h"
#include "sophia_shell_launcher.h"
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

enum { MSIZE = 8192, QUEUE = 65536, OBJECTS = 65536, REPLY_MS = 5000 };
#ifdef BARS_POINTER
#define POINTER 1
#else
#define POINTER 0
#endif

static struct sophia_9p_client role, relay;
static struct sophia_session_pins pins = {{-1, -1}};
static struct sophia_ss session;
static struct bars bars;
static uint8_t *sources[SOPHIA_OB_MAX_SOURCES];
static int source_count;

static volatile sig_atomic_t stopping;
static void stop(int signal) {
  (void)signal;
  stopping = 1;
}
static int fail(const char *what) {
  fprintf(stderr, "sophia-bars-c: %s\n", what);
  return -1;
}
static uint64_t now_ms(void) {
  struct timespec t;
  if (clock_gettime(CLOCK_MONOTONIC, &t))
    exit(EXIT_FAILURE);
  return (uint64_t)t.tv_sec * 1000 + (uint64_t)t.tv_nsec / 1000000;
}
static long number(const char *name, long least) {
  const char *value = getenv(name);
  long n;
  if (!value || !*value || value[strspn(value, "0123456789")])
    return -1;
  errno = 0;
  n = strtol(value, NULL, 10);
  return errno || n < least || n > INT_MAX ? -1 : n;
}

/* Take the descriptors that the launcher supplied and sign in to Session. */
static int login(uint32_t *root) {
  static unsigned char relay_storage[9 * 4096];
  static struct sophia_la_client auth;
  struct sophia_desktop_endpoint endpoint;
  struct sophia_desktop_connection connection = {.fd = -1};
  const long channel = number("SOPHIA_LAUNCH_AUTH_FD", 3);
  int fds[SOPHIA_OB_MAX_SOURCES], i;
  const size_t bytes = sophia_9p_storage_bytes(MSIZE, SOPHIA_SS_REQUESTS);
  void *storage = malloc(bytes);
  uint64_t until = now_ms() + REPLY_MS;
  int state;
  source_count = getenv("SOPHIA_PIXEL_SOURCE_FD")
                     ? -1
                     : sophia_ob_sources_parse(getenv("SOPHIA_PIXEL_SOURCE_FDS"), fds);
  if (sophia_desktop_shell_environment(&endpoint))
    return fail("no shell endpoint");
  for (i = 0; i < source_count; i++)
    if (fds[i] == channel)
      source_count = -1;
  if (channel < 0 || source_count < 1 || !storage)
    return fail("the launch descriptors are missing");
  if (sophia_ob_sources_map(fds, source_count, sources))
    return fail("the pixel sources are not suitable");
  for (i = 0; i < source_count; i++)
    (void)close(fds[i]); /* they stay mapped */
  if (fcntl((int)channel, F_SETFD, FD_CLOEXEC))
    return fail("the launch descriptor cannot be kept private");
  state = sophia_desktop_connection_begin(&connection, endpoint.path);
  while (state == SOPHIA_DESKTOP_CONNECTING || state == SOPHIA_DESKTOP_CONNECT_RETRY) {
    struct pollfd fd = {connection.fd, 0, 0};
    if (now_ms() >= until)
      return fail("Session did not accept the connection");
    fd.events = sophia_desktop_connection_events(&connection);
    (void)poll(&fd, 1, SOPHIA_DESKTOP_CONNECT_RETRY_MS);
    state = state == SOPHIA_DESKTOP_CONNECTING
                ? sophia_desktop_connection_finish(&connection, fd.revents)
                : sophia_desktop_connection_begin(&connection, endpoint.path);
  }
  if (state != SOPHIA_DESKTOP_CONNECTED)
    return fail("the shell endpoint refused the connection");
  state = sophia_desktop_connection_take(&connection);
  /* Both streams must reach the same live Session before the first request. */
  if (sophia_session_pins_open(&pins, state, (int)channel))
    return fail("the endpoint and the launcher are not one Session");
  if (sophia_9p_init(&role, state, MSIZE, SOPHIA_SS_REQUESTS, SOPHIA_SS_FIDS, storage, bytes) ||
      sophia_9p_init(&relay, (int)channel, 4096, 4, 8, relay_storage, sizeof relay_storage) ||
      sophia_la_init(&auth, &role, &relay, "shell", "bar", now_ms()))
    return fail("sign-in did not start");
  while (!sophia_la_ready(&auth)) {
    struct pollfd fds[2] = {{role.fd, POLLIN, 0}, {relay.fd, POLLIN, 0}};
    if (sophia_9p_wants_write(&role))
      fds[0].events |= POLLOUT;
    if (sophia_9p_wants_write(&relay))
      fds[1].events |= POLLOUT;
    if ((poll(fds, 2, 20) < 0 && errno != EINTR) ||
        sophia_la_service(&auth, now_ms(), 65536))
      return fail("sign-in was refused");
  }
  *root = sophia_la_root(&auth);
  return 0;
}

static int run(uint32_t root) {
  const size_t bytes = sophia_ss_storage_bytes(MSIZE, QUEUE);
  struct sophia_ss_config config = {.profile = SOPHIA_SF_BAR, .msize = MSIZE, .queue_slots = 16,
                                    .queue_bytes = QUEUE, .object_capacity = OBJECTS};
  void *storage = malloc(bytes);
  int started = 0;
  config.offer = sophia_ob_hello(POINTER);
  config.object_storage = malloc(OBJECTS);
  if (!storage || !config.object_storage ||
      sophia_ss_open_attached(&session, &role, root, &config, storage, bytes))
    return fail("the shell session did not start");
  while (!stopping) {
    struct pollfd fd = {sophia_ss_poll_fd(&session), sophia_ss_poll_events(&session), 0};
    int wait = sophia_ss_timeout(&session, now_ms()), retry = bars_timeout(&bars);
    if (retry >= 0 && (wait < 0 || retry < wait))
      wait = retry;
    if (poll(&fd, 1, wait) < 0 && errno != EINTR)
      return fail("poll");
    if (stopping)
      break;
    (void)sophia_ss_dispatch(&session, fd.revents, 1 << 20, now_ms());
    if (sophia_ss_state(&session) == SOPHIA_SS_NEGOTIATING)
      continue;
    if (sophia_ss_state(&session) == SOPHIA_SS_READY && !started++ &&
        bars_start(&bars, &session, sources, (uint32_t)source_count))
      return -1;
    bars.now_ms = now_ms();
    if (sophia_ss_state(&session) == SOPHIA_SS_READY && bars_step(&bars))
      return -1;
    /* Anything else than a closed connection was a fault. */
    if (sophia_ss_state(&session) == SOPHIA_SS_CLOSED && started)
      return 0;
    if (sophia_ss_state(&session) != SOPHIA_SS_READY)
      return fail("the session ended");
  }
  return 0;
}

int main(void) {
  struct sigaction action = {0};
  uint32_t root = 0;
  int status = -1;
  action.sa_handler = stop;
  if (sigaction(SIGTERM, &action, NULL))
    return EXIT_FAILURE;
  if (!login(&root))
    status = run(root);
  sophia_ss_close(&session);
  sophia_ob_sources_unmap(sources);
  sophia_session_pins_close(&pins);
  return status ? EXIT_FAILURE : EXIT_SUCCESS;
}
