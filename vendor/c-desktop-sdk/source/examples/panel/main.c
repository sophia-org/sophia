/* One bar with one popout, drawn as plain colours over the protected pull path.
 *
 * Session starts it as a shell component with the `bar` role. Click the square
 * at the left of the bar to open the popout. Click the square in the popout, or
 * press anywhere outside it, to close it. Each step is one line on standard
 * error.
 *
 * It uses only installed headers and libraries, on Linux x86-64. */
#define _POSIX_C_SOURCE 200809L
#include "sophia_desktop_connection.h"
#include "sophia_launch_auth.h"
#include "sophia_shell_panel.h"
#include "sophia_shell_session.h"
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

enum { MSIZE = 8192, QUEUE = 65536, OBJECTS = 65536, REPLY_MS = 5000, RETRY_MS = 1000,
       RETRY_NS = 1000000000 };
enum { POPOUT_WIDTH = 240, POPOUT_HEIGHT = 160 };
/* Allocation requests and their answers. */
enum { CREATE = 1, RELEASE = 3 };
enum { GRANTED = 1, REFUSED = 2, RELEASED = 3, INVALIDATED = 4 };
/* Frame outcomes. */
enum { PREPARED = 1, PRESENTED = 2, REJECTED = 3 };

enum use { FREE, LENT, READY, SHOWN, RETIRING };
/* Two for each surface: one on screen and one for the next frame. */
struct picture {
  uint64_t id, generation;
  enum use use;
};
struct square {
  uint32_t at, side;
};
typedef struct sophia_sf_allocation_result allocation;

static struct sophia_9p_client role, relay;
static struct sophia_session_pins pins = {{-1, -1}};
static struct sophia_ss session;
static struct sophia_ss_panel panel;
static struct sophia_sf_outputs outputs;
static struct picture pictures[2][2]; /* The bar's, then the popout's. */
static allocation sites[2];
static struct sophia_sf_allocation_request asked;
/* Session cancels frames while locked and copies when memory is short. Try
 * again now and then, not at once. In nanoseconds, so that no pause ends early. */
static uint64_t retry_at;
/* What may end that pause early. The draft of revision 20 sets the rule for a
 * cancelled cleanup: a frame that only takes the popout away. */
static enum {
  OWN,     /* This panel's own choice. Any click or allocation answer ends it. */
  CLEANUP, /* A cancelled cleanup. One click on the bar ends it. */
  FULL     /* The attempt after that click was cancelled too. Nothing ends it. */
} pause_kind;
static int hurried; /* A click brought the current attempt forward. */
static uint64_t asked_until, next_transaction = 2, next_picture = 1;
static uint64_t generation = 1, shown_generation, shown_epoch;
/* The frame that Session is deciding on, or one with no pictures. */
static struct picture *frame[2];
static uint64_t tickets[SOPHIA_SS_SLOTS];
static unsigned ticket_count;
static struct {
  uint64_t generation, qid;
  int due;
} objects[SOPHIA_SF_FOCUSED_LABELS + 1];
static int fetching, thickness;
static uint64_t stream;
static int bound, open_popout, bar_dirty = 1;
static int popout_granted, popout_dismissed, popout_bound;

/* Session asks a component to stop with SIGTERM and expects a clean exit. */
static volatile sig_atomic_t stopping;
static void stop(int signal) {
  (void)signal;
  stopping = 1;
}
static int fail(const char *what) {
  fprintf(stderr, "sophia-panel-c: %s\n", what);
  return -1;
}
static uint64_t now_ns(void) {
  struct timespec t;
  if (clock_gettime(CLOCK_MONOTONIC, &t))
    exit(EXIT_FAILURE);
  return (uint64_t)t.tv_sec * 1000000000 + (uint64_t)t.tv_nsec;
}
static uint64_t now_ms(void) { return now_ns() / 1000000; }
static long number(const char *name, long least) {
  const char *value = getenv(name);
  long n;
  if (!value || !*value || value[strspn(value, "0123456789")])
    return -1;
  errno = 0;
  n = strtol(value, NULL, 10);
  return errno || n < least || n > INT_MAX ? -1 : n;
}

/* The square that a click must hit. It is also the square that is drawn. */
static struct square button(uint32_t width, uint32_t height) {
  struct square s;
  s.side = height / 2 < 1 ? 1 : height / 2 > 48 ? 48 : height / 2;
  if (s.side > width)
    s.side = width;
  s.at = (height - s.side) / 2;
  if (s.at > width - s.side)
    s.at = width - s.side;
  if (s.at > 24)
    s.at = 24;
  return s;
}
static void paint(uint8_t *pixels, uint32_t width, uint32_t height, int popout) {
  /* Premultiplied BGRA. */
  static const uint8_t ground[2][4] = {{0x60, 0x30, 0x10, 0xff},
                                       {0x30, 0x60, 0x20, 0xff}};
  static const uint8_t mark[2][4] = {{0xff, 0xff, 0xff, 0xff},
                                     {0x20, 0xc0, 0xff, 0xff}};
  const struct square s = button(width, height);
  uint32_t x, y;
  for (y = 0; y < height; y++)
    for (x = 0; x < width; x++, pixels += 4)
      memcpy(pixels,
             x >= s.at && x < s.at + s.side && y >= s.at && y < s.at + s.side
                 ? mark[open_popout]
                 : ground[popout],
             4);
}

/* Take the descriptors that the launcher supplied and sign in to Session. */
static int login(uint32_t *root, void **source) {
  static unsigned char relay_storage[9 * 4096];
  static struct sophia_la_client auth;
  struct sophia_desktop_endpoint endpoint;
  struct sophia_desktop_connection connection = {.fd = -1};
  const long channel = number("SOPHIA_LAUNCH_AUTH_FD", 3);
  const long pixels = number("SOPHIA_PIXEL_SOURCE_FD", 3);
  const size_t bytes = sophia_9p_storage_bytes(MSIZE, SOPHIA_SS_REQUESTS);
  void *storage = malloc(bytes);
  uint64_t until = now_ms() + REPLY_MS;
  int state;
  thickness = (int)number("SOPHIA_SHELL_BAR_THICKNESS", 1);
  if (sophia_desktop_shell_environment(&endpoint))
    return fail("no shell endpoint");
  if (channel < 0 || pixels < 0 || channel == pixels || thickness < 0 || !storage)
    return fail("the launch descriptors are missing");
  if (sophia_panel_source_map((int)pixels, source))
    return fail("the pixel source is not suitable");
  if (fcntl((int)channel, F_SETFD, FD_CLOEXEC) ||
      fcntl((int)pixels, F_SETFD, FD_CLOEXEC))
    return fail("the launch descriptors cannot be kept private");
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

/* 0, BUSY with nothing changed, or -1 after a message. The ticket is written
 * only on success, so it is passed by address and read only then. */
static int took(int status, const uint64_t *ticket) {
  if (!status && ticket_count == SOPHIA_SS_SLOTS)
    return fail("too many records are waiting");
  if (!status)
    tickets[ticket_count++] = *ticket;
  return !status || status == SOPHIA_9P_BUSY ? status : fail("a record was not valid");
}
static int send_record(struct sophia_sf_record *r) {
  uint64_t ticket;
  int status = sophia_ss_submit(&session, r, 1, &ticket);
  return took(status, &ticket);
}
/* Nothing is sent twice, so a record that Session did not take ends the run. */
static int check_tickets(void) {
  unsigned i = 0;
  while (i < ticket_count) {
    enum sophia_ss_outcome outcome;
    if (sophia_ss_outcome(&session, tickets[i], &outcome, NULL))
      return fail("a record was lost");
    if (outcome == SOPHIA_SS_SUBMITTED)
      tickets[i] = tickets[--ticket_count];
    else if (outcome == SOPHIA_SS_ADMITTED_LOCAL || outcome == SOPHIA_SS_IN_FLIGHT)
      i++;
    else
      return fail("Session did not take a record");
  }
  return 0;
}

/* Session did not take a picture or a frame. A cleanup's wait stays. */
static void turned_down(uint64_t now) {
  if (now < retry_at && pause_kind != OWN)
    return;
  pause_kind = OWN;
  retry_at = now + RETRY_NS;
}
static void cleanup_cancelled(uint64_t now) {
  pause_kind = hurried ? FULL : CLEANUP;
  hurried = 0;
  retry_at = now + RETRY_NS;
}
/* A click on a live target, or an allocation answer. */
static void resume(int bar_click, uint64_t now) {
  if (pause_kind == OWN) {
    retry_at = 0;
  } else if (pause_kind == CLEANUP && bar_click && now < retry_at) {
    retry_at = 0;
    hurried = 1;
  }
}
/* How long to sleep without missing the end of a pause. The session gives its
 * own limit, or a negative number. `checked` is a time before the panel last
 * looked for something to do. A pause that ended since then may not have been
 * noticed. Both times are in nanoseconds. The answer is in milliseconds, rounded up. */
static int sleep_ms(int session_wait, uint64_t checked, uint64_t now) {
  int wait = session_wait < 0 || session_wait > RETRY_MS ? RETRY_MS : session_wait;
  if (checked >= retry_at)
    return wait;
  if (now >= retry_at)
    return 0;
  const uint64_t left = (retry_at - now + 999999) / 1000000;
  return left < (uint64_t)wait ? (int)left : wait;
}

static struct picture *find(int popout, enum use use) {
  int i;
  for (i = 0; i < 2; i++)
    if (pictures[popout][i].id && pictures[popout][i].use == use)
      return &pictures[popout][i];
  return NULL;
}
static struct picture *named(uint64_t id, uint64_t version) {
  int i;
  for (i = 0; i < 4; i++)
    if (pictures[i / 2][i % 2].id == id && pictures[i / 2][i % 2].generation == version)
      return &pictures[i / 2][i % 2];
  return NULL;
}
static void show(int open) {
  bar_dirty |= open_popout != open;
  open_popout = open;
}
static int same_site(const allocation *a, uint64_t id, uint64_t version) {
  return a->allocation_id == id && a->allocation_generation == version;
}

static int click(const struct sophia_sf_action *a) {
  static uint64_t last_click;
  struct sophia_sf_record r = {0};
  struct sophia_sf_action_ack *k = &r.value.action_ack;
  const int popout = popout_granted && !popout_dismissed &&
                     same_site(&sites[1], a->allocation_id, a->allocation_generation);
  const int bar = same_site(&sites[0], a->allocation_id, a->allocation_generation);
  const int accepted = (bar || (popout && find(1, SHOWN))) && shown_generation &&
                       a->candidate_generation == shown_generation &&
                       a->presentation_epoch == shown_epoch && a->interaction_generation == 1 &&
                       a->target_id == (popout ? 2u : 1u) && a->target_generation == 1 &&
                       a->action_id == 1 && a->kind == 1 && !a->reason &&
                       a->event_id > last_click;
  /* A press outside the popout. Session takes the space back by itself. */
  const int dismissed = a->kind == 2 && popout;
  int status;
  if (a->kind == 3) /* Session withdrew it. */
    return 0;
  r.header.kind = SOPHIA_SF_ACTION_ACK;
  *k = (struct sophia_sf_action_ack){
      next_transaction, a->grant_connection_epoch, a->grant_content_epoch, a->output_id,
      a->output_generation, a->candidate_generation, a->presentation_epoch,
      a->interaction_generation, a->allocation_id, a->allocation_generation, a->target_id,
      a->target_generation, a->action_id, a->event_id, accepted || dismissed ? 1 : 2};
  if ((status = send_record(&r)) != 0)
    return status;
  next_transaction++;
  if (a->event_id > last_click)
    last_click = a->event_id;
  if (dismissed) {
    show(0);
    fputs("dismissal asks popout closed\n", stderr);
  }
  if (accepted) {
    resume(bar, now_ns());
    show(!popout && !open_popout);
    fprintf(stderr, "click %s wants popout %s\n", popout ? "popout" : "bar",
            open_popout ? "open" : "closed");
  }
  if (!accepted && !dismissed)
    fputs("click was stale\n", stderr);
  return 0;
}

static int allocated(const allocation *a) {
  resume(0, now_ns());
  if (a->status == INVALIDATED) {
    if (!popout_granted || !same_site(&sites[1], a->allocation_id, a->allocation_generation))
      return fail("Session took back the bar");
    if (popout_bound &&
        sophia_ss_panel_release_popout(&panel, a->allocation_id, a->allocation_generation))
      return fail("the popout was already gone");
    popout_dismissed = 1;
    popout_bound = 0;
    show(0);
    fputs("popout dismissed by Session\n", stderr);
    return 0;
  }
  if (!asked.operation || asked.allocation_request_id != a->allocation_request_id)
    return fail("an answer to no request");
  if (asked.operation == CREATE && a->status == GRANTED) {
    sites[asked.role - 1] = *a;
    popout_granted = asked.role == 2;
    popout_dismissed = 0;
    fprintf(stderr, "%s granted %ux%u\n", popout_granted ? "popout" : "bar", a->pixel_width,
            a->pixel_height);
  } else if (asked.operation == CREATE && a->status == REFUSED && asked.role == 2) {
    fprintf(stderr, "popout refused reason %u\n", a->reason);
    show(0);
  } else if (asked.operation == RELEASE && a->status == REFUSED && popout_dismissed) {
    /* The release crossed Session's own dismissal. The space is gone. */
  } else if (asked.operation == RELEASE && a->status == RELEASED) {
    if (popout_bound &&
        sophia_ss_panel_release_popout(&panel, a->allocation_id, a->allocation_generation))
      return fail("the popout was already gone");
    popout_granted = popout_bound = 0;
    fputs("popout released\n", stderr);
  } else
    return fail("Session refused the space");
  asked.operation = 0;
  return 0;
}

static int frame_outcome(const struct sophia_sft_outcome *o) {
  int i;
  if (o->candidate.kind == PREPARED)
    return 0;
  if (!frame[0])
    return fail("an outcome for no frame");
  if (o->candidate.kind != PRESENTED) {
    /* Pictures accepted for it are still ours to use or give up. */
    fprintf(stderr, "frame not shown reason %u\n", o->candidate.reason);
    if (o->candidate.kind == REJECTED && o->candidate.reason == 11 && frame[0]->use == SHOWN &&
        !frame[1])
      cleanup_cancelled(now_ns());
    else {
      hurried = 0;
      turned_down(now_ns());
    }
    frame[0] = frame[1] = NULL;
    return 0;
  }
  hurried = 0;
  for (i = 0; i < 4; i++) {
    struct picture *p = &pictures[i / 2][i % 2];
    if (p == frame[0] || p == frame[1])
      p->use = SHOWN;
    else if (p->use == SHOWN)
      p->use = RETIRING;
  }
  shown_generation = o->candidate.candidate_generation;
  shown_epoch = o->candidate.presentation_epoch;
  fprintf(stderr, "presented %s\n", frame[1] ? "bar and popout" : "bar");
  frame[0] = frame[1] = NULL;
  return 0;
}

static int event(const struct sophia_sf_record *e) {
  struct picture *p;
  switch (e->header.kind) {
  case SOPHIA_SF_OBJECT_PUBLISHED: {
    const struct sophia_sf_object_published *v = &e->value.object_published;
    if (v->object_kind > SOPHIA_SF_FOCUSED_LABELS)
      return fail("an unknown object");
    objects[v->object_kind].generation = v->generation;
    objects[v->object_kind].qid = v->qid;
    objects[v->object_kind].due = 1;
    return 0;
  }
  case SOPHIA_SF_ALLOCATION_RESULT:
    return allocated(&e->value.allocation_result);
  case SOPHIA_SF_RESOURCE_STATUS: {
    const struct sophia_sf_resource_status *v = &e->value.resource_status;
    p = named(v->resource_id, v->resource_generation);
    if (!p || p->use != LENT)
      return fail("a status for an unknown picture");
    if (v->status == 2) {
      p->use = READY;
      return 0;
    }
    /* The number is spent, but the picture was not kept. Draw it again. */
    p->use = FREE;
    bar_dirty |= p < pictures[1];
    turned_down(now_ns());
    fprintf(stderr, "picture cancelled reason %u\n", v->reason);
    return 0;
  }
  case SOPHIA_SF_RESOURCE_RELEASED:
    p = named(e->value.resource_released.resource_id,
              e->value.resource_released.resource_generation);
    if (!p || p->use != RETIRING)
      return fail("Session released a picture still in use");
    p->use = FREE;
    return 0;
  case SOPHIA_SF_ACTION:
    return click(&e->value.action);
  case SOPHIA_SFT_OUTCOME:
    return frame_outcome(&e->value.frame.outcome);
  case SOPHIA_SFT_REFUSED:
    if (e->value.frame.refused.request_kind != SOPHIA_SFT_COMMIT)
      return fail("Session refused the frame stream");
    /* The frame crossed the stream's expiry. Its pictures are still ours. */
    fprintf(stderr, "frame refused reason %u\n", e->value.frame.refused.reason);
    hurried = 0;
    turned_down(now_ns());
    frame[0] = frame[1] = NULL;
    return 0;
  default:
    /* The stream opened, or closed because its credit went unused. Or
     * workspace facts that this panel does not draw. */
    return 0;
  }
}

/* An announced object must be fetched before later events can be acknowledged. */
static int fetch(void) {
  const struct sophia_sf_record *o;
  int kind, status;
  if (fetching) {
    status = sophia_ss_object_result(&session, &o);
    if (status == SOPHIA_9P_BUSY)
      return 0;
    /* AGAIN: a newer one replaced it, and its own announcement follows. */
    if (status && status != SOPHIA_9P_AGAIN)
      return fail("an object could not be read");
    fetching = 0;
    if (!status && o->header.kind == SOPHIA_SF_OUTPUTS) {
      if (outputs.output_count && outputs.facts_generation != o->value.outputs.facts_generation)
        return fail("the outputs changed, so the panel must start again");
      outputs = o->value.outputs;
      if (outputs.output_count != 1)
        return fail("this profile needs exactly one output");
    }
  }
  for (kind = SOPHIA_SF_LIMITS; kind <= SOPHIA_SF_FOCUSED_LABELS; kind++) {
    if (!objects[kind].due)
      continue;
    status = sophia_ss_object(&session, (uint16_t)kind, objects[kind].generation, objects[kind].qid);
    if (status == SOPHIA_9P_BUSY)
      return 0;
    if (status)
      return fail("an object could not be asked for");
    objects[kind].due = 0;
    fetching = 1;
    return 0;
  }
  return 0;
}

static int ask(uint16_t operation, uint16_t surface) {
  const struct sophia_sf_limits *l = sophia_ss_limits(&session);
  const struct sophia_sf_content_output_facts_entry *o = &outputs.outputs[0];
  struct sophia_sf_record r = {0};
  struct sophia_sf_allocation_request *v = &r.value.allocation_request;
  int status;
  r.header.kind = SOPHIA_SF_ALLOCATION_REQUEST;
  v->transaction = v->allocation_request_id = next_transaction;
  v->grant_connection_epoch = l->grant_connection_epoch;
  v->grant_content_epoch = l->grant_content_epoch;
  v->output_id = o->output_id;
  v->output_generation = o->output_generation;
  v->operation = operation;
  v->role = surface;
  v->edge = 1;
  if (operation == RELEASE) {
    v->prior_id = sites[1].allocation_id;
    v->prior_generation = sites[1].allocation_generation;
  } else if (surface == 1) {
    v->desired_width = o->local_width;
    v->desired_height = (uint32_t)((uint64_t)thickness * o->scale_denominator / o->scale_numerator);
    v->desired_height += !v->desired_height;
  } else {
    const struct square s = button(sites[0].pixel_width, sites[0].pixel_height);
    v->parent_id = sites[0].allocation_id;
    v->parent_generation = sites[0].allocation_generation;
    v->parent_presentation_epoch = shown_epoch;
    v->anchor_x = v->anchor_y = (int32_t)s.at;
    v->anchor_width = v->anchor_height = s.side;
    v->desired_width = POPOUT_WIDTH;
    v->desired_height = POPOUT_HEIGHT;
  }
  if ((status = send_record(&r)) != 0)
    return status;
  asked = *v;
  asked_until = now_ms() + REPLY_MS;
  next_transaction++;
  return 0;
}

static int commit(struct picture *bar, struct picture *popout) {
  struct sophia_sft_commit v = {0};
  struct sophia_sf_candidate *c = &v.candidate;
  uint64_t ticket;
  int i, status;
  if (now_ns() < retry_at)
    return 0;
  /* Session closes a stream that idles, so open one when a frame is ready. */
  if (sophia_ss_frame_drained(&panel.stream)) {
    status = took(sophia_ss_panel_open(&panel, next_transaction, next_transaction, &ticket), &ticket);
    if (!status)
      stream = next_transaction++;
    return status;
  }
  if (!sophia_ss_panel_has_credit(&panel))
    return 0;
  c->grant_connection_epoch = sites[0].grant_connection_epoch;
  c->grant_content_epoch = sites[0].grant_content_epoch;
  c->candidate_generation = generation;
  c->output_id = sites[0].output_id;
  c->output_generation = sites[0].output_generation;
  c->facts_generation = outputs.facts_generation;
  c->pacing_permit = stream;
  c->interaction_generation = 1;
  c->surface_count = c->placement_count = c->target_count = popout ? 2 : 1;
  for (i = 0; i < c->surface_count; i++) {
    const allocation *a = &sites[i];
    const struct picture *p = i ? popout : bar;
    const struct square s = button(a->pixel_width, a->pixel_height);
    c->surfaces[i] = (struct sophia_sf_content_surface){
        a->allocation_id, a->allocation_generation, a->scale_generation, (uint16_t)(i + 1), 1,
        a->margin_top, a->margin_right, a->margin_bottom, a->margin_left,
        i ? 0 : a->pixel_height, i ? 0 : UINT16_MAX, a->acknowledged_anchor_x,
        a->acknowledged_anchor_y, a->acknowledged_anchor_width, a->acknowledged_anchor_height};
    c->placements[i] = (struct sophia_sf_content_placement){p->id, p->generation, (uint16_t)i, 0, 0};
    c->targets[i] = (struct sophia_sf_content_target){
        (uint16_t)i, 1, (uint64_t)i + 1, 1, 1, (int32_t)s.at, (int32_t)s.at, s.side, s.side};
  }
  for (i = 0; i < 4; i++) {
    const struct picture *p = &pictures[i / 2][i % 2];
    if (p->use == SHOWN && p != bar && p != popout) {
      v.has_retire = 1;
      v.retire = (struct sophia_sft_retire){next_transaction + 1, p->id, p->generation};
    }
  }
  c->transaction = next_transaction;
  status = took(sophia_ss_panel_commit(&panel, &v, &ticket), &ticket);
  if (status)
    return status;
  next_transaction += 2;
  generation++;
  frame[0] = bar;
  frame[1] = popout;
  return 0;
}

/* Paint one whole surface and lend it. 1 when it must wait. */
static int draw(int popout) {
  const allocation *a = &sites[popout];
  const size_t bytes = (size_t)a->pixel_width * a->pixel_height * 4;
  struct picture *p = find(popout, FREE);
  uint8_t *pixels;
  int i;
  if (now_ns() < retry_at)
    return 1;
  for (i = 0; !p && i < 2; i++)
    if (!pictures[popout][i].id) {
      p = &pictures[popout][i];
      p->id = next_picture++;
    }
  if (!p)
    return 1;
  pixels = sophia_ss_panel_fill(&panel, a->allocation_id, a->allocation_generation, bytes);
  if (!pixels)
    return fail("the pixel source was not lent");
  paint(pixels, a->pixel_width, a->pixel_height, popout);
  if (sophia_ss_panel_offer(&panel, p->id, ++p->generation))
    return fail("the picture was not offered");
  p->use = LENT;
  return 0;
}

/* Take the next step, one at a time: ask, show, paint or give back. */
static int advance(void *source) {
  struct picture *ready, *on_bar, *fresh, *on_popout;
  int live, status;
  if (asked.operation && now_ms() >= asked_until)
    return fail("Session did not answer an allocation request");
  if (!sites[0].allocation_id)
    return outputs.output_count && !asked.operation ? ask(CREATE, 1) : 0;
  if (!bound) {
    status = sophia_ss_panel_bind(&session, &panel, &sites[0], outputs.facts_generation, source,
                                  SOPHIA_PANEL_BYTES);
    bound = !status;
    return status ? fail("the bar was not bound") : 0;
  }
  if (frame[0] || !sophia_ss_panel_ready(&panel))
    return 0;
  live = open_popout && popout_granted && !popout_dismissed;
  /* A picture for a popout that has gone will never be shown. */
  fresh = find(1, READY);
  if (fresh && !live) {
    struct sophia_sf_resource_retire v = {next_transaction, sites[0].grant_connection_epoch,
                                          sites[0].grant_content_epoch, fresh->id,
                                          fresh->generation};
    uint64_t ticket;
    status = took(sophia_ss_panel_retire(&panel, &v, &ticket), &ticket);
    if (!status) {
      next_transaction++;
      fresh->use = RETIRING;
    }
    return status;
  }
  ready = find(0, READY);
  on_bar = find(0, SHOWN);
  on_popout = find(1, SHOWN);
  /* One changed picture in each frame. A closing popout goes first. */
  if (!live && on_popout && on_bar)
    return commit(on_bar, NULL);
  if (ready)
    return commit(ready, live ? on_popout : NULL);
  if (fresh && on_bar)
    return commit(on_bar, fresh);
  if (bar_dirty && (status = draw(0)) <= 0) {
    if (!status)
      bar_dirty = 0;
    return status;
  }
  if (live && !popout_bound) {
    if (sophia_ss_panel_popout(&panel, &sites[1]))
      return fail("the popout was not bound");
    popout_bound = 1;
    return 0;
  }
  if (live && !on_popout && (status = draw(1)) <= 0)
    return status;
  /* Ask for the popout's space, or give it back once its pictures are gone. */
  if (asked.operation)
    return 0;
  if (!popout_granted)
    return open_popout && shown_epoch && !bar_dirty ? ask(CREATE, 2) : 0;
  if (live || find(1, LENT) || find(1, SHOWN) || find(1, RETIRING))
    return 0;
  if (popout_dismissed) {
    popout_granted = 0;
    return 0;
  }
  return ask(RELEASE, 2);
}

static int run(uint32_t root, void *source) {
  const size_t bytes = sophia_ss_storage_bytes(MSIZE, QUEUE);
  struct sophia_ss_config config = {.profile = SOPHIA_SF_BAR, .msize = MSIZE, .queue_slots = 16,
                                    .queue_bytes = QUEUE, .object_capacity = OBJECTS};
  void *storage = malloc(bytes);
  config.offer = sophia_panel_hello();
  config.object_storage = malloc(OBJECTS);
  if (!storage || !config.object_storage ||
      sophia_ss_open_attached(&session, &role, root, &config, storage, bytes))
    return fail("the shell session did not start");
  uint64_t checked = 0;
  while (!stopping) {
    struct pollfd fd = {sophia_ss_poll_fd(&session), sophia_ss_poll_events(&session), 0};
    const struct sophia_sf_record *e;
    const uint64_t now = now_ns();
    const int wait = sleep_ms(sophia_ss_timeout(&session, now / 1000000), checked, now);
    int status = 0;
    if (poll(&fd, 1, wait) < 0 && errno != EINTR)
      return fail("poll");
    if (stopping)
      break;
    checked = now_ns();
    if (sophia_ss_dispatch(&session, fd.revents, 1 << 20, now_ms()))
      return fail("the connection ended");
    if (sophia_ss_state(&session) != SOPHIA_SS_READY)
      continue;
    if (check_tickets())
      return -1;
    /* An event whose answer finds the queue full stays for the next pass. */
    while (!sophia_ss_event(&session, &e) && !(status = event(e)))
      if (sophia_ss_consume(&session))
        return fail("the connection ended");
    if (status < 0 || fetch() || advance(source) < 0)
      return -1;
    if (sophia_ss_ack(&session) < 0)
      return fail("events could not be acknowledged");
  }
  return 0;
}

int main(void) {
  void *source = NULL;
  uint32_t root = 0;
  struct sigaction action = {0};
  int status = -1;
  action.sa_handler = stop;
  if (sigaction(SIGTERM, &action, NULL))
    return EXIT_FAILURE;
  if (!login(&root, &source))
    status = run(root, source);
  /* The session is over: nothing draws, so the borrowed parts can go. */
  sophia_ss_close(&session);
  if (source)
    (void)sophia_panel_source_unmap(source);
  sophia_session_pins_close(&pins);
  return status ? EXIT_FAILURE : EXIT_SUCCESS;
}
