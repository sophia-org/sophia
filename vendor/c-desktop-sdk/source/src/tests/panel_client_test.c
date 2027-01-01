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
#define sophia_ss_object fake_object
#define sophia_ss_object_result fake_result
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
static struct sophia_sf_record object;
int fake_object(struct sophia_ss *s, uint16_t kind, uint64_t generation, uint64_t qid) {
  (void)s, (void)qid;
  assert(kind == SOPHIA_SF_OUTPUTS && generation == object.value.outputs.facts_generation);
  return 0;
}
int fake_result(struct sophia_ss *s, const struct sophia_sf_record **r) {
  (void)s;
  *r = &object;
  return 0;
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
  pause_kind = OWN;
  hurried = 0;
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
  uint64_t before = now_ns();
  reset(0, LENT);
  assert(!event(&cancel) && pictures[0][0].use == FREE && bar_dirty);
  assert(retry_at >= before + RETRY_NS && draw(0) == 1 && pictures[0][0].generation == 1);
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
  assert(!event(&r) && !frame[0] && pictures[0][0].use == READY && retry_at > now_ns());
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
/* The same steps as the Rust panel's
 * a_cancelled_cleanup_waits_in_full_and_one_click_brings_it_forward_once. */
static void cleanup_pause(void) {
  const uint64_t MS = 1000000;
  struct sophia_sft_outcome o = {0};
  reset(0, SHOWN);
  /* Taking the popout away was cancelled. A frame with a new picture is not that. */
  o.candidate.kind = REJECTED;
  o.candidate.reason = 11;
  frame[0] = &pictures[0][0];
  assert(!frame_outcome(&o) && pause_kind == CLEANUP && retry_at > now_ns());
  reset(0, READY);
  frame[0] = &pictures[0][0];
  assert(!frame_outcome(&o) && pause_kind == OWN && retry_at > now_ns());

  /* An attempt that ended in any other way does not make the next wait full. */
  hurried = 1;
  frame[0] = &pictures[0][0];
  assert(!frame_outcome(&o) && !hurried);

  reset(0, FREE);
  assert(sleep_ms(-1, 1000 * MS, 1000 * MS) == 1000 && sleep_ms(20, 1000 * MS, 1000 * MS) == 20);
  cleanup_cancelled(1000 * MS);
  /* The panel wakes when the pause ends, whatever woke it before. */
  assert(sleep_ms(-1, 1999 * MS, 1999 * MS) == 1);
  /* The pause keeps its last fraction of a millisecond, and the sleep covers it. */
  cleanup_cancelled(1000 * MS + 999999);
  assert(retry_at == 2000 * MS + 999999);
  assert(sleep_ms(-1, 2000 * MS, 2000 * MS) == 1 && sleep_ms(-1, 2000 * MS, retry_at - 1) == 1);
  assert(sleep_ms(-1, 1001 * MS, 1001 * MS) == 1000 && !sleep_ms(-1, 2000 * MS, retry_at));
  hurried = 0;
  cleanup_cancelled(1000 * MS);
  /* It ended after the panel last looked, so the panel looks again at once. */
  assert(!sleep_ms(-1, 1999 * MS, 2000 * MS) && !sleep_ms(-1, 1999 * MS, 2001 * MS));
  assert(sleep_ms(-1, 2000 * MS, 2000 * MS) == 1000);
  /* No allocation answer, popout click or cancelled picture moves the end. */
  resume(0, 1000 * MS);
  turned_down(1500 * MS);
  assert(retry_at == 2000 * MS);
  /* One click on the bar does. If that attempt fails, nothing does. */
  resume(1, 1000 * MS);
  assert(!retry_at);
  cleanup_cancelled(1000 * MS);
  resume(1, 1000 * MS);
  assert(retry_at == 2000 * MS);
  /* A click after the pause does not count. The timed attempt ends the rule. */
  resume(1, 2000 * MS);
  cleanup_cancelled(2000 * MS);
  resume(1, 2000 * MS);
  assert(!retry_at);
  hurried = 0;
  /* The panel's own pause ends as before. */
  turned_down(2000 * MS);
  assert(retry_at == 3000 * MS);
  resume(0, 2000 * MS);
  assert(!retry_at);
}

/* The same two cases as the Rust panel's
 * unchanged_outputs_are_read_and_changed_outputs_end_the_panel. */
static void changed_outputs(void) {
  struct sophia_sf_record news = {0};
  uint64_t generation;
  outputs.output_count = 1;
  outputs.facts_generation = 9;
  object.header.kind = SOPHIA_SF_OUTPUTS;
  object.value.outputs.output_count = 1;
  news.header.kind = SOPHIA_SF_OBJECT_PUBLISHED;
  news.value.object_published.object_kind = SOPHIA_SF_OUTPUTS;
  for (generation = 9; generation <= 10; generation++) {
    object.value.outputs.facts_generation = generation;
    news.value.object_published.generation = generation;
    news.value.object_published.qid = generation;
    assert(!event(&news) && !fetch() && fetching);
    assert(fetch() == (generation == 9 ? 0 : -1) && !fetching);
  }
}

int main(void) {
  cancelled_loans();
  refused_frame();
  crossed_release();
  ticket_answers();
  cleanup_pause();
  changed_outputs();
  puts("panel client: cancelled loans, refused frames, a crossed release, tickets, cleanup pause and "
       "changed outputs: ok");
  return 0;
}
