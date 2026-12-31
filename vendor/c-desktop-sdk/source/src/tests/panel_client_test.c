/* The example client's own decisions, fed with records and no Session. */
#define main panel_main
/* The calls that give a ticket, and what they ask first, are answered here. */
#define sophia_ss_submit fake_submit
#define sophia_ss_panel_open fake_open
#define sophia_ss_panel_commit fake_commit
#define sophia_ss_panel_retire fake_retire
#define sophia_ss_panel_ready fake_ready
#define sophia_ss_panel_has_credit fake_credit
#define sophia_ss_frame_drained fake_drained
#include "../../examples/panel/main.c"
#undef main
#include <assert.h>

static int answer, drained;
static unsigned asked_for;
/* As the SDK does: the ticket is written on success and never otherwise. */
static int give(uint64_t *ticket) {
  asked_for++;
  if (!answer)
    *ticket = 0x1234567800000000u + asked_for;
  return answer;
}
int fake_submit(struct sophia_ss *s, const struct sophia_sf_record *r, size_t n, uint64_t *ticket) {
  (void)s, (void)r, (void)n;
  return give(ticket);
}
int fake_open(struct sophia_ss_panel *p, uint64_t transaction, uint64_t id, uint64_t *ticket) {
  (void)p, (void)transaction, (void)id;
  return give(ticket);
}
int fake_commit(struct sophia_ss_panel *p, const struct sophia_sft_commit *v, uint64_t *ticket) {
  (void)p, (void)v;
  return give(ticket);
}
int fake_retire(struct sophia_ss_panel *p, const struct sophia_sf_resource_retire *v,
                uint64_t *ticket) {
  (void)p, (void)v;
  return give(ticket);
}
int fake_ready(const struct sophia_ss_panel *p) {
  (void)p;
  return 1;
}
int fake_credit(const struct sophia_ss_panel *p) {
  (void)p;
  return 1;
}
int fake_drained(const struct sophia_ss_frame_stream *s) {
  (void)s;
  return drained;
}

static void reset(int popout, enum use use) {
  memset(pictures, 0, sizeof pictures);
  pictures[popout][0] = (struct picture){1, 1, use};
  frame[0] = frame[1] = NULL;
  bar_dirty = open_popout = 0;
  retry_at = 0;
}
static struct sophia_sf_record loan(uint16_t status) {
  struct sophia_sf_record r = {0};
  r.header.kind = SOPHIA_SF_RESOURCE_STATUS;
  r.value.resource_status.resource_id = r.value.resource_status.resource_generation = 1;
  r.value.resource_status.status = status;
  r.value.resource_status.reason = status == 4 ? 11 : 0;
  return r;
}
static void cancelled_loans(void) {
  struct sophia_sf_record cancel = loan(4), accept = loan(2);
  uint64_t before = now_ms();
  reset(0, LENT);
  assert(!event(&cancel) && pictures[0][0].use == FREE && bar_dirty);
  assert(retry_at >= before + RETRY_MS && draw(0) == 1 && pictures[0][0].generation == 1);
  /* A popout waits as well, and the bar needs no repaint. */
  reset(1, LENT);
  assert(!event(&cancel) && pictures[1][0].use == FREE && !bar_dirty && draw(1) == 1);
  reset(0, LENT);
  assert(!event(&accept) && pictures[0][0].use == READY && !retry_at);
  assert(event(&accept) == -1);
}
static void refused_frame(void) {
  struct sophia_sf_record r = {0};
  reset(0, READY);
  frame[0] = &pictures[0][0];
  r.header.kind = SOPHIA_SFT_REFUSED;
  r.value.frame.refused.request_kind = SOPHIA_SFT_COMMIT;
  assert(!event(&r) && !frame[0] && pictures[0][0].use == READY && retry_at > now_ms());
  /* The next try waits instead of reaching the stream. */
  assert(!commit(&pictures[0][0], NULL) && !frame[0]);
  r.value.frame.refused.request_kind = SOPHIA_SFT_OPEN;
  assert(event(&r) == -1);
  /* A stream that closed because it idled is not an error. */
  r.header.kind = SOPHIA_SFT_CLOSED;
  assert(!event(&r));
}
/* Session's dismissal passes the client's release on the way. */
static void crossed_release(void) {
  allocation a = {0};
  reset(1, FREE);
  sites[1].allocation_id = sites[1].allocation_generation = 2;
  popout_granted = 1;
  asked.operation = RELEASE;
  asked.allocation_request_id = 7;
  a.status = INVALIDATED;
  a.allocation_id = a.allocation_generation = 2;
  assert(!allocated(&a) && popout_dismissed && asked.operation == RELEASE);
  a = (allocation){0};
  a.status = REFUSED;
  a.allocation_request_id = 7;
  assert(!allocated(&a) && !asked.operation);
  /* Without a dismissal the same answer is an error. */
  asked.operation = RELEASE;
  popout_dismissed = 0;
  assert(allocated(&a) == -1);
}
/* Each of the four calls that give a ticket, reached as the client reaches it. */
static int step(int which) {
  struct sophia_sf_action press = {0};
  switch (which) {
  case 0:
    return click(&press);
  case 1:
  case 2:
    drained = which == 1;
    return commit(&pictures[0][0], NULL);
  default:
    return advance(NULL);
  }
}
static void ticket_answers(void) {
  int which, i;
  for (which = 0; which < 4; which++) {
    const int answers[] = {SOPHIA_9P_BUSY, SOPHIA_9P_ARGUMENT, 0};
    for (i = 0; i < 3; i++) {
      const uint64_t transaction = next_transaction;
      const unsigned before = asked_for;
      /* Only the retirement needs a popout picture that nothing will show. */
      reset(which == 3, READY);
      asked.operation = 0;
      sites[0].allocation_id = bound = 1;
      ticket_count = 0;
      tickets[0] = 99;
      answer = answers[i];
      assert(step(which) == (answer == SOPHIA_9P_ARGUMENT ? -1 : answer));
      assert(asked_for == before + 1);
      if (answer) {
        assert(!ticket_count && tickets[0] == 99 && next_transaction == transaction);
        assert(!frame[0] && pictures[which == 3][0].use == READY);
      } else {
        assert(ticket_count == 1 && tickets[0] == 0x1234567800000000u + asked_for);
        assert(next_transaction > transaction);
      }
    }
  }
}
int main(void) {
  cancelled_loans();
  refused_frame();
  crossed_release();
  ticket_answers();
  puts("panel client: cancelled loans, refused frames, a crossed release and tickets: ok");
  return 0;
}
