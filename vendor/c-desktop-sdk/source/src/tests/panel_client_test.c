/* The example client's own decisions, fed with records and no Session. */
#define main panel_main
#include "../../examples/panel/main.c"
#undef main
#include <assert.h>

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
int main(void) {
  cancelled_loans();
  refused_frame();
  crossed_release();
  puts("panel client: cancelled loans, refused frames and a crossed release: ok");
  return 0;
}
