#include "wm_session_peer.h"

static const char *test_case;
static void steps(struct wm_rig *r, unsigned count) {
  unsigned i;
  for (i = 0; i < count; ++i) {
    int status = wr_step(r);
    if (status)
      fprintf(stderr, "%s: unexpected dispatch result %d, wire error %u\n",
              test_case, status, sophia_ws_remote_error(r->session));
    assert(!status);
  }
}
static void terminal(struct wm_rig *r) {
  unsigned i;
  for (i = 0; i < 200; ++i)
    if (wr_step(r) < 0)
      return;
  fprintf(stderr, "%s: expected a terminal session\n", test_case);
  assert(!"expected a terminal session");
}
static void bootstrap_and_partial_writes(void) {
  struct wm_rig *r = wr_new();
  struct sophia_wf_record value = {0};
  struct sophia_ws_obligations o;
  uint64_t ticket, untouched = 987, domain;
  wr_ready(r);
  assert(sophia_ws_epoch(r->session) == WP_EPOCH &&
         sophia_ws_capabilities(r->session) == WP_CAPS);
  assert(sophia_ws_limits(r->session)->max_object_bytes == 1048576);
  assert(!sophia_ws_next_transaction(r->session, &domain) && domain == 1);
  r->peer.short_tx = 7;
  ticket = wr_submit(r, 10);
  value.header.kind = SOPHIA_WF_CONFIGURATION;
  value.value.configuration.transaction = 11;
  value.value.configuration.generation = 1;
  assert(sophia_ws_submit(r->session, &value, r->now + 1000, &untouched) ==
         SOPHIA_9P_BUSY);
  assert(untouched == 987);
  steps(r, 100);
  assert(wr_custody(r, ticket) == SOPHIA_WS_SUBMITTED && r->peer.submits == 2);
  assert(!sophia_ws_obligations(r->session, &o) && o.acked == 3 &&
         !o.deadline_ms);
  assert(!r->peer.busy_opens &&
         !sophia_ws_next_transaction(r->session, &domain) && domain == 11);
  value.value.configuration.transaction = 10;
  assert(sophia_ws_submit(r->session, &value, r->now + 1000, &untouched) ==
         SOPHIA_9P_INVALID);
  assert(untouched == 987);
  sophia_ws_close(r->session);
  assert(wr_custody(r, ticket) == SOPHIA_WS_SUBMITTED);
  wr_drop(r);
}
static void submitted_and_error_both_orders(void) {
  unsigned order, error;
  for (order = 0; order < 2; ++order)
    for (error = 0; error < 2; ++error) {
      struct wm_rig *r = wr_new();
      uint64_t ticket;
      wr_ready(r);
      r->peer.submit_error = error ? 22 : 114;
      r->peer.custody_on_error = 1;
      r->peer.event_first = order;
      ticket = wr_submit(r, 1);
      if (error)
        terminal(r);
      else
        steps(r, 40);
      assert(wr_custody(r, ticket) == SOPHIA_WS_SUBMITTED);
      assert(sophia_ws_state(r->session) ==
             (error ? SOPHIA_WS_FAILED : SOPHIA_WS_READY));
      wr_drop(r);
    }
}
static void ealready_without_custody_is_unknown(void) {
  struct wm_rig *r = wr_new();
  uint64_t ticket;
  wr_ready(r);
  r->peer.submit_error = 114;
  ticket = wr_submit(r, 1);
  terminal(r);
  assert(wr_custody(r, ticket) == SOPHIA_WS_UNKNOWN_DISCONNECTED);
  wr_drop(r);
}
static void refusal_continues_without_consuming_domain(void) {
  struct wm_rig *r = wr_new();
  uint64_t first, second;
  uint32_t error;
  enum sophia_ws_custody outcome;
  wr_ready(r);
  r->peer.submit_error = 13;
  first = wr_submit(r, 15);
  steps(r, 30);
  assert(!sophia_ws_outcome(r->session, first, &outcome, &error));
  assert(outcome == SOPHIA_WS_REFUSED && error == 13);
  r->peer.submit_error = 0;
  second = wr_submit(r, 15);
  steps(r, 30);
  assert(second > first && wr_custody(r, second) == SOPHIA_WS_SUBMITTED);
  assert(wr_custody(r, first) == SOPHIA_WS_REFUSED);
  wr_drop(r);
}
static void retry_is_paced_and_keeps_identity(void) {
  struct wm_rig *r = wr_new();
  uint64_t ticket;
  unsigned i, count;
  wr_ready(r);
  r->peer.submit_error = 11;
  r->peer.error_once = 1;
  ticket = wr_submit(r, 1);
  for (i = 0; i < 100 && r->peer.submits < 2; ++i)
    assert(!wr_step(r));
  assert(r->peer.submits == 2 &&
         wr_custody(r, ticket) == SOPHIA_WS_ADMITTED_LOCAL);
  assert(sophia_ws_timeout(r->session, r->now) > 0);
  count = r->peer.submits;
  for (i = 0; i < 3; ++i) {
    assert(!sophia_ws_dispatch(r->session, POLLIN | POLLOUT, 65536, r->now));
    wp_pump(&r->peer);
    assert(r->peer.submits == count);
  }
  steps(r, 40);
  assert(r->peer.submits == 3 && r->peer.last_id == ticket &&
         wr_custody(r, ticket) == SOPHIA_WS_SUBMITTED);
  wr_drop(r);
}
static void held_event_and_ack_reply_block_next_transaction(void) {
  struct wm_rig *r = wr_new();
  const struct sophia_wf_record *event;
  struct sophia_ws_obligations o;
  uint64_t first, second;
  wr_ready(r);
  wp_outcome(&r->peer, 77);
  steps(r, 4);
  assert(!sophia_ws_event(r->session, &event) &&
         event->value.configuration_outcome.transaction == 77);
  first = wr_submit(r, 1);
  steps(r, 30);
  assert(wr_custody(r, first) == SOPHIA_WS_SUBMITTED && r->peer.opens == 2);
  assert(!sophia_ws_event(r->session, &event) &&
         event->value.configuration_outcome.transaction == 77);
  second = wr_submit(r, 2);
  steps(r, 20);
  assert(!sophia_ws_obligations(r->session, &o) && o.waiting_for_ack &&
         o.event_pending);
  assert(r->peer.opens == 2 &&
         wr_custody(r, second) == SOPHIA_WS_ADMITTED_LOCAL);
  r->peer.ack_hold = 1;
  assert(!sophia_ws_consume(r->session));
  steps(r, 10);
  assert(r->peer.acked == 4 &&
         r->peer.opens == 2); /* Server cleared; reply withheld. */
  r->peer.ack_hold = 0;
  wp_count(&r->peer, r->peer.ack_tag, 16);
  steps(r, 30);
  assert(r->peer.opens == 3 && !r->peer.busy_opens &&
         wr_custody(r, second) == SOPHIA_WS_SUBMITTED);
  wr_drop(r);
}
static void invalid_events_stop_custody_scan(void) {
  unsigned which;
  for (which = 0; which < 3; ++which) {
    struct wm_rig *r = wr_new();
    uint64_t ticket;
    wr_ready(r);
    r->peer.wrong_epoch = which == 0;
    r->peer.wrong_kind = which == 1;
    r->peer.bad_event_before = which == 2;
    ticket = wr_submit(r, 1);
    terminal(r);
    assert(wr_custody(r, ticket) == SOPHIA_WS_UNKNOWN_DISCONNECTED);
    wr_drop(r);
  }
}
static void short_submit_and_final_read_preserve_observed_custody(void) {
  unsigned which;
  for (which = 0; which < 3; ++which) {
    struct wm_rig *r = wr_new();
    uint64_t ticket;
    wr_ready(r);
    if (which < 2) {
      r->peer.submit_count = 23;
      r->peer.submit_silent = which == 1;
    } else
      r->peer.close_after = 1;
    ticket = wr_submit(r, 1);
    terminal(r);
    assert(wr_custody(r, ticket) ==
           (which == 1 ? SOPHIA_WS_UNKNOWN_DISCONNECTED : SOPHIA_WS_SUBMITTED));
    wr_drop(r);
  }
}
static void snapshot_and_value(struct wm_rig *r, uint16_t cause_kind,
                               const void *cause, size_t cause_bytes) {
  struct sophia_wf_record value = {0};
  struct sophia_wf_snapshot_output row = {0};
  uint8_t bytes[56];
  size_t n;
  row.output = 10;
  row.generation = 1;
  row.width = row.work_width = 640;
  row.height = row.work_height = 480;
  assert(!sophia_wf_snapshot_output_encode(bytes, sizeof(bytes), &row));
  value.header.kind = SOPHIA_WF_SNAPSHOT;
  value.header.epoch = WP_EPOCH;
  value.value.snapshot = (struct sophia_wf_snapshot){71, 9, 10};
  value.section_count = 1;
  value.sections[0] = (struct sophia_wf_section){1, 1, bytes, sizeof(bytes)};
  assert(!sophia_wf_encode(r->peer.snapshot, sizeof(r->peer.snapshot), WP_CAPS,
                           &value, &n) &&
         n == 136);
  memset(&value, 0, sizeof(value));
  value.header.kind = SOPHIA_WF_CYCLE;
  value.value.cycle.snapshot_transaction = 71;
  value.value.cycle.request_transaction = 81;
  value.value.cycle.request_id = 1;
  value.value.cycle.scene_generation = 9;
  value.value.cycle.policy_generation = 1;
  value.value.cycle.output_count = 1;
  value.value.cycle.outputs[0] = 10;
  if (cause) {
    value.value.cycle.cause = cause_kind;
    memcpy(&value.value.cycle.value, cause, cause_bytes);
  }
  wp_record(&r->peer, &value);
}
static void snapshot_and_cause(struct wm_rig *r,
                               const struct sophia_wf_action_lifecycle *cause) {
  snapshot_and_value(r, SOPHIA_WF_ACTION_LIFECYCLE, cause, sizeof(*cause));
}
static void snapshot_and_cycle(struct wm_rig *r) {
  snapshot_and_value(r, 0, NULL, 0);
}
static void status_shares_the_fetch_slot_without_consuming_a_cycle(void) {
  struct wm_rig *r = wr_new();
  struct sophia_ws_status result;
  struct sophia_ws_obligations o;
  const struct sophia_wf_record *snapshot;
  unsigned i;
  wr_ready(r);
  for (i = 0; i < 18; ++i) {
    assert(!sophia_ws_request_status(r->session, r->now + 500));
    steps(r, 5);
    assert(!sophia_ws_take_status(r->session, &result) && !result.available);
  }
  snapshot_and_cycle(r);
  steps(r, 4);
  r->peer.status = "sophia-wm-status version=1 epoch=41 ceiling=8388607 "
                   "selected=8388607 journal_records=1 journal_bytes=88\n";
  assert(!sophia_ws_request_status(r->session, r->now + 500));
  assert(!sophia_ws_timeout(r->session, r->now));
  assert(sophia_ws_take_status(r->session, &result) == SOPHIA_9P_AGAIN);
  assert(sophia_ws_snapshot(r->session, r->now + 500) == SOPHIA_9P_BUSY);
  steps(r, 80);
  assert(!sophia_ws_obligations(r->session, &o));
  assert(o.event_pending && !o.snapshot_pending && !o.snapshot_ready);
  assert(sophia_ws_snapshot_result(r->session, &snapshot) == SOPHIA_9P_AGAIN);
  assert(sophia_ws_snapshot_release(r->session) == SOPHIA_9P_ARGUMENT);
  assert(sophia_ws_request_status(r->session, r->now + 500) == SOPHIA_9P_BUSY);
  assert(!sophia_ws_take_status(r->session, &result));
  assert(result.available && result.epoch == WP_EPOCH &&
         result.capability_ceiling == WP_CAPS && result.selected_capabilities == WP_CAPS &&
         result.journal_records == 1 && result.journal_bytes == 88);
  assert(r->peer.status_clunks == 1 && r->peer.acked == 2);
  assert(sophia_ws_take_status(r->session, &result) == SOPHIA_9P_AGAIN);
  assert(!sophia_ws_snapshot(r->session, r->now + 500));
  assert(sophia_ws_request_status(r->session, r->now + 500) == SOPHIA_9P_BUSY);
  steps(r, 12);
  assert(!sophia_ws_snapshot_result(r->session, &snapshot));
  assert(!sophia_ws_snapshot_release(r->session));
  wr_drop(r);
}

static void status_rejects_mismatches_and_bad_counts(void) {
#define LINE "sophia-wm-status version=1 epoch=41 ceiling=8388607 selected=8388607 journal_records="
  static const char *const bad[] = {
      LINE "01 journal_bytes=40\n", LINE "0 journal_bytes=1\n",
      LINE "1 journal_bytes=31\n", LINE "65 journal_bytes=9000\n",
      LINE "1 journal_bytes=1048577\n", LINE "1 journal_bytes=40",
      LINE "1 journal_bytes=40\nextra", LINE "18446744073709551616 journal_bytes=0\n",
      LINE "0 journal_bytes=0\n" LINE "0 journal_bytes=0\n"};
  size_t i;
  for (i = 0; i < sizeof bad / sizeof *bad + 3; ++i) {
    struct wm_rig *r = wr_new();
    struct sophia_ws_status result;
    char wrong[] = LINE "0 journal_bytes=0\n";
    wr_ready(r);
    if (i < 3) {
      const char *field = i == 0 ? "epoch=" : i == 1 ? "ceiling=" : "selected=";
      strstr(wrong, field)[strlen(field)] = '1';
      r->peer.status = wrong;
    } else
      r->peer.status = bad[i - 3];
    assert(!sophia_ws_request_status(r->session, r->now + 500));
    terminal(r);
    assert(sophia_ws_state(r->session) == SOPHIA_WS_FAILED);
    assert(sophia_ws_take_status(r->session, &result) == SOPHIA_9P_INVALID);
    wr_drop(r);
  }
#undef LINE
}

static void snapshot_is_complete_bound_and_pin_released(void) {
  struct wm_rig *r = wr_new();
  const struct sophia_wf_record *snapshot, *again;
  unsigned i;
  wr_ready(r);
  r->peer.object_chunk = 7;
  snapshot_and_cycle(r);
  steps(r, 4);
  assert(!sophia_ws_snapshot(r->session, r->now + 500));
  assert(!sophia_ws_consume(r->session));
  assert(sophia_ws_snapshot_result(r->session, &snapshot) == SOPHIA_9P_AGAIN);
  for (i = 0; i < 100; ++i) {
    assert(!wr_step(r));
    if (!sophia_ws_snapshot_result(r->session, &snapshot))
      break;
  }
  assert(i < 100 && snapshot->header.epoch == WP_EPOCH &&
         snapshot->value.snapshot.transaction == 71);
  assert(snapshot->value.snapshot.scene_generation == 9 &&
         snapshot->section_count == 1);
  assert(!r->peer.pins && r->peer.clunks == 1);
  assert(!sophia_ws_snapshot_result(r->session, &again) && again == snapshot);
  assert(sophia_ws_snapshot(r->session, r->now + 500) == SOPHIA_9P_BUSY);
  assert(!sophia_ws_snapshot_release(r->session));
  assert(sophia_ws_snapshot_result(r->session, &snapshot) == SOPHIA_9P_AGAIN);
  wr_drop(r);
}
static void mismatched_snapshot_refuses(void) {
  unsigned field;
  for (field = 0; field < 3; ++field) {
    struct wm_rig *r = wr_new();
    const struct sophia_wf_record *snapshot;
    wr_ready(r);
    snapshot_and_cycle(r);
    wp_put(r->peer.snapshot + (field == 0 ? 8 : field == 1 ? 32 : 40), 999, 8);
    steps(r, 4);
    assert(!sophia_ws_snapshot(r->session, r->now + 500));
    terminal(r);
    assert(sophia_ws_snapshot_result(r->session, &snapshot) < 0);
    wr_drop(r);
  }
}
static void idle_partial_and_clock_deadlines(void) {
  struct wm_rig *r = wr_new();
  wr_ready(r);
  assert(sophia_ws_timeout(r->session, r->now) == -1);
  r->now += 20000;
  assert(!sophia_ws_dispatch(r->session, POLLIN, 65536, r->now));
  assert(sophia_ws_dispatch(r->session, POLLIN, 65536, r->now - 1) ==
         SOPHIA_9P_ARGUMENT);
  assert(sophia_ws_state(r->session) == SOPHIA_WS_READY);
  r->peer.event_chunk = 1;
  wp_outcome(&r->peer, 90);
  steps(r, 2);
  assert(sophia_ws_timeout(r->session, r->now) > 0);
  r->now += 4000;
  assert(sophia_ws_dispatch(r->session, POLLIN, 65536, r->now) < 0);
  wr_drop(r);
}
static void complete_held_event_outlives_assembly_deadline(void) {
  struct wm_rig *r = wr_new();
  const struct sophia_wf_record *event;
  wr_ready(r);
  wp_outcome(&r->peer, 91);
  steps(r, 4);
  assert(!sophia_ws_event(r->session, &event) &&
         event->value.configuration_outcome.transaction == 91);
  assert(sophia_ws_timeout(r->session, r->now) == -1);
  r->now += 20000;
  assert(!sophia_ws_dispatch(r->session, POLLIN | POLLOUT, 65536, r->now));
  assert(sophia_ws_state(r->session) == SOPHIA_WS_READY &&
         !sophia_ws_event(r->session, &event) &&
         event->value.configuration_outcome.transaction == 91);
  assert(!sophia_ws_consume(r->session));
  steps(r, 4);
  assert(r->peer.acked == 3);
  wr_drop(r);
}
static void partial_event_deadline_runs_during_pending_ack(void) {
  struct wm_rig *r = wr_new();
  struct sophia_ws_obligations before, later;
  const struct sophia_wf_record *event;
  wr_ready(r);
  wp_outcome(&r->peer, 92);
  steps(r, 4);
  assert(!sophia_ws_event(r->session, &event));
  r->peer.ack_hold = 1;
  assert(!sophia_ws_consume(r->session));
  steps(r, 4);
  assert(!sophia_ws_obligations(r->session, &before));
  assert(r->peer.acked == 3 && before.acked == 2 && !before.deadline_ms);
  r->peer.event_chunk = 1;
  wp_outcome(&r->peer, 93);
  steps(r, 2);
  assert(!sophia_ws_obligations(r->session, &before));
  assert(before.deadline_ms > r->now && before.acked == 2);
  r->now += 1000;
  steps(r, 2); /* More partial bytes do not renew the record deadline. */
  assert(!sophia_ws_obligations(r->session, &later));
  assert(later.deadline_ms == before.deadline_ms && later.acked == 2);
  r->now = before.deadline_ms;
  assert(sophia_ws_dispatch(r->session, POLLIN | POLLOUT, 65536, r->now) ==
         SOPHIA_9P_CLOSED);
  assert(sophia_ws_state(r->session) == SOPHIA_WS_CLOSED);
  wr_drop(r);
}
static void deadline_never_sends_and_close_classifies(void) {
  struct wm_rig *r = wr_new();
  struct sophia_wf_record value = {0};
  uint64_t ticket;
  wr_ready(r);
  value.header.kind = SOPHIA_WF_CONFIGURATION;
  value.value.configuration.transaction = 1;
  value.value.configuration.generation = 1;
  assert(!sophia_ws_submit(r->session, &value, r->now + 1, &ticket));
  assert(wr_step(r) < 0 && r->peer.opens == 1 &&
         wr_custody(r, ticket) == SOPHIA_WS_DROPPED_UNSENT);
  wr_drop(r);
  r = wr_new();
  wr_ready(r);
  r->peer.submit_silent = 1;
  ticket = wr_submit(r, 1);
  steps(r, 30);
  assert(wr_custody(r, ticket) == SOPHIA_WS_ISSUED);
  sophia_ws_close(r->session);
  assert(wr_custody(r, ticket) == SOPHIA_WS_UNKNOWN_DISCONNECTED);
  wr_drop(r);
}
static void bad_limits_and_negotiation_refuse(void) {
  unsigned which;
  for (which = 0; which < 5; ++which) {
    struct wm_rig *r = wr_new();
    if (which == 0)
      wp_put(r->peer.limits + 40, SOPHIA_WF_MAX_RECORD + 1u, 4);
    else if (which == 1)
      wp_put(r->peer.limits + 24, 1, 8); /* Limits is not an event. */
    else if (which == 2)
      r->peer.selected &= ~SOPHIA_WF_CAP_PROFILE_ACTIVATION;
    else if (which == 3)
      r->peer.selected |= UINT64_C(1) << 63; /* Not offered. */
    else
      wp_put(r->peer.limits + 32, WP_CAPS & ~SOPHIA_WF_CAP_PROFILE_ACTIVATION,
             8); /* Selected beyond the ceiling. */
    terminal(r);
    assert(sophia_ws_state(r->session) == SOPHIA_WS_FAILED);
    wr_drop(r);
  }
}
static void retired_output_transport_api_refuses(void) {
  /* The api file is compared byte for byte. The retired current_ipc output
   * transport, and near-misses of the current one, never negotiate. */
  static const char *const refused[] = {
      "sophia-wm-files version=1 output_transport=current_ipc\n",
      "sophia-wm-files version=1 output_transport=9p2000.L",
      "sophia-wm-files version=1 output_transport=9P2000.L\n",
      "sophia-wm-files version=1\n",
  };
  unsigned which;
  for (which = 0; which < sizeof(refused) / sizeof(*refused); ++which) {
    struct wm_rig *r = wr_new();
    r->peer.api = refused[which];
    terminal(r);
    assert(sophia_ws_state(r->session) == SOPHIA_WS_FAILED);
    assert(!r->peer.submits);
    wr_drop(r);
  }
}
static void impossible_offer_refuses_before_submission(void) {
  unsigned profile;
  for (profile = 0; profile < 2; ++profile) {
    struct wm_rig *r = wr_new_caps(
        profile ? WP_CAPS & ~SOPHIA_WF_CAP_PROFILE_ACTIVATION : WP_CAPS);
    if (!profile)
      wp_put(r->peer.limits + 32, WP_CAPS & ~SOPHIA_WF_CAP_CONFIGURATION, 8);
    terminal(r);
    assert(sophia_ws_state(r->session) == SOPHIA_WS_FAILED);
    assert(r->peer.submits == 0 && r->peer.tx_size == 0);
    wr_drop(r);
  }
}
static void event_lengths_and_sequences_fail_immediately(void) {
  unsigned which;
  for (which = 0; which < 4; ++which) {
    struct wm_rig *r = wr_new();
    size_t at;
    wr_ready(r);
    at = r->peer.journal_size;
    wp_outcome(&r->peer, 77);
    if (which < 2) {
      wp_put(r->peer.journal + at, which ? 273 : 31, 4);
      r->peer.event_chunk = 4; /* Refuse before waiting for the body. */
    } else
      wp_put(r->peer.journal + at + 24, which == 2 ? 2 : 1, 8);
    terminal(r);
    assert(sophia_ws_state(r->session) == SOPHIA_WS_FAILED);
    wr_drop(r);
  }
}
static void ack_faults_and_revocation_keep_custody(void) {
  unsigned which;
  for (which = 0; which < 5; ++which) {
    struct wm_rig *r = wr_new();
    uint64_t ticket;
    wr_ready(r);
    if (which == 0)
      r->peer.ack_count = 15;
    else if (which == 1)
      r->peer.ack_error = 22;
    else if (which == 3)
      r->peer.submit_silent = 1;
    else if (which == 4)
      r->peer.ack_error = 116;
    ticket = wr_submit(r, 1);
    if (which == 2 || which == 3) {
      steps(r, 30);
      r->peer.event_error = 116;
    }
    terminal(r);
    assert(wr_custody(r, ticket) ==
           (which == 3 ? SOPHIA_WS_UNKNOWN_DISCONNECTED : SOPHIA_WS_SUBMITTED));
    assert(sophia_ws_state(r->session) ==
           (which >= 2 ? SOPHIA_WS_STALE : SOPHIA_WS_FAILED));
    assert(sophia_ws_remote_error(r->session) ==
           (which >= 2 ? 116u : which == 1 ? 22u : 0u));
    sophia_ws_close(r->session);
    assert(sophia_ws_state(r->session) ==
           (which >= 2 ? SOPHIA_WS_STALE : SOPHIA_WS_FAILED));
    assert(wr_custody(r, ticket) ==
           (which == 3 ? SOPHIA_WS_UNKNOWN_DISCONNECTED : SOPHIA_WS_SUBMITTED));
    wr_drop(r);
  }
}
/* Literal API-1 records, independent of the encoder. Outcomes are application
 * observations, including Disconnected; they do not close the transport. */
static void profile_commands_and_outcomes_are_ordered(void) {
  struct wm_rig *r = wr_new();
  unsigned kind, outcome, i;
  uint64_t first;
  wr_ready(r);
  steps(r, 30);
  first = r->peer.sequence + 1;
  for (kind = 18; kind <= 25; ++kind) {
    if (kind == 22) continue; /* Cycle causes have separate controls. */
    for (outcome = 1; outcome <= (kind <= 20 ? 1u : kind == 25 ? 3u : 5u); ++outcome) {
      size_t body = kind <= 20 || kind == 25 ? 48 : kind == 23 ? 32 : 24;
      uint8_t *b = r->peer.journal + r->peer.journal_size;
      memset(b, 0, 32 + body);
      wp_put(b, 32 + body, 4); wp_put(b + 4, 1, 2); wp_put(b + 6, kind, 2);
      wp_put(b + 8, WP_EPOCH, 8); wp_put(b + 24, ++r->peer.sequence, 8);
      wp_put(b + 32, 40, 8); wp_put(b + 40, 3, 8);
      if (kind <= 20) memset(b + 48, 7, 32);
      else if (kind == 25) {
        wp_put(b + 48, 1, 8); wp_put(b + 56, 9, 8); wp_put(b + 64, 1, 8);
        wp_put(b + 72, outcome, 2);
      } else if (kind == 23) {
        wp_put(b + 48, 9, 8); wp_put(b + 56, outcome, 2);
      } else wp_put(b + 48, outcome, 2);
      r->peer.journal_size += 32 + body;
    }
  }
  for (i = 0; i < 21; ++i) {
    const struct sophia_wf_record *event, *held;
    uint16_t actual;
    steps(r, 10);
    assert(!sophia_ws_event(r->session, &event));
    assert(event->header.sequence == first + i && r->peer.acked < first + i);
    if (i < 3) {
      assert(event->header.kind == 18 + i);
      assert(event->value.profile.transaction == 40 && event->value.profile.generation == 3);
      assert(event->value.profile.digest[0] == 7 && event->value.profile.digest[31] == 7);
    } else {
      assert(event->header.kind == (i < 8 ? 21 : i < 13 ? 23 : i < 18 ? 24 : 25));
      if (i < 8) actual = event->value.configuration_outcome.outcome;
      else if (i < 13) actual = event->value.projection_outcome.outcome;
      else if (i < 18) actual = event->value.session_operation_outcome.outcome;
      else actual = event->value.presentation_receipt.outcome;
      assert(actual == (i < 18 ? (i - 3) % 5 + 1 : i - 17));
    }
    steps(r, 2);
    assert(!sophia_ws_event(r->session, &held) && held == event);
    assert(!sophia_ws_consume(r->session));
  }
  steps(r, 20);
  assert(r->peer.acked == first + 20);
  assert(sophia_ws_state(r->session) == SOPHIA_WS_READY);
  wr_drop(r);
}
static void profile_completions_preserve_echo_and_domain_allocator(void) {
  struct wm_rig *r = wr_new();
  unsigned kind, outcome;
  uint64_t ticket, domain;
  wr_ready(r);
  steps(r, 30);
  for (kind = 257; kind <= 259; ++kind) {
    for (outcome = 1; outcome <= 3; ++outcome) {
      struct sophia_wf_record candidate = {0};
      candidate.header.kind = (uint16_t)kind;
      candidate.value.profile.transaction = 40;
      candidate.value.profile.generation = 3;
      memset(candidate.value.profile.digest, 7, 32);
      candidate.value.profile.outcome = (uint16_t)outcome;
      assert(!sophia_ws_submit(r->session, &candidate, r->now + 10000, &ticket));
      steps(r, 30);
      assert(wr_custody(r, ticket) == SOPHIA_WS_SUBMITTED);
      assert(r->peer.tx_size == 88 && wp_get(r->peer.tx + 6, 2) == kind);
      assert(wp_get(r->peer.tx + 32, 8) == 40 && wp_get(r->peer.tx + 40, 8) == 3);
      assert(!memcmp(r->peer.tx + 48, candidate.value.profile.digest, 32));
      assert(wp_get(r->peer.tx + 80, 2) == outcome && !wp_get(r->peer.tx + 82, 6));
      assert(sophia_ws_state(r->session) == SOPHIA_WS_READY);
    }
  }
  assert(!sophia_ws_next_transaction(r->session, &domain) && domain == 1);
  assert(r->peer.submits == 10 && r->peer.acked == 11);
  wr_drop(r);
}
static void snapshot_retry_is_paced_and_truncation_refuses(void) {
  struct wm_rig *r = wr_new();
  const struct sophia_wf_record *snapshot;
  unsigned i;
  wr_ready(r);
  snapshot_and_cycle(r);
  steps(r, 4);
  r->peer.object_again = 1;
  assert(!sophia_ws_snapshot(r->session, r->now + 500));
  for (i = 0; i < 50 && !r->peer.object_opens; ++i)
    assert(!wr_step(r));
  assert(i < 50 && r->peer.object_opens == 1);
  for (i = 0; i < 3; ++i) {
    assert(!sophia_ws_dispatch(r->session, POLLIN | POLLOUT, 65536, r->now));
    wp_pump(&r->peer);
    assert(r->peer.object_opens == 1 && !r->peer.pins);
  }
  steps(r, 30);
  assert(r->peer.object_opens == 2 && !r->peer.pins &&
         !sophia_ws_snapshot_result(r->session, &snapshot));
  wr_drop(r);
  r = wr_new();
  wr_ready(r);
  snapshot_and_cycle(r);
  steps(r, 4);
  r->peer.object_truncate = 1;
  assert(!sophia_ws_snapshot(r->session, r->now + 500));
  terminal(r);
  assert(sophia_ws_snapshot_result(r->session, &snapshot) == SOPHIA_9P_INVALID);
  wr_drop(r);
}
static void full_retained_journal_still_observes_submitted(void) {
  struct wm_rig *r = wr_new();
  const struct sophia_wf_record *event;
  uint64_t ticket;
  unsigned i;
  wr_ready(r);
  for (i = 0; i < 63; ++i)
    wp_outcome(&r->peer, 100 + i);
  ticket = wr_submit(r, 1);
  steps(r, 30);
  assert(wr_custody(r, ticket) == SOPHIA_WS_SUBMITTED && r->peer.acked == 2);
  for (i = 0; i < 63; ++i) {
    assert(!sophia_ws_event(r->session, &event) &&
           event->value.configuration_outcome.transaction == 100 + i);
    assert(!sophia_ws_consume(r->session));
  }
  steps(r, 10);
  assert(r->peer.acked == 66 &&
         sophia_ws_event(r->session, &event) == SOPHIA_9P_AGAIN);
  wr_drop(r);
}
static void presentation_receipt_requires_negotiated_capability(void) {
  unsigned enabled;
  for (enabled = 0; enabled < 2; ++enabled) {
    uint64_t caps = WP_CAPS;
    struct wm_rig *r;
    struct sophia_wf_record receipt = {0};
    const struct sophia_wf_record *event = NULL;
    if (!enabled)
      caps &= ~(SOPHIA_WF_CAP_SURFACE_INSTANCES |
                SOPHIA_WF_CAP_PRESENTATION_ACTIONS |
                SOPHIA_WF_CAP_HELD_CAPTURE);
    r = wr_new_caps(caps);
    wr_ready(r);
    receipt.header.kind = SOPHIA_WF_PRESENTATION_RECEIPT;
    receipt.value.presentation_receipt =
        (struct sophia_wf_presentation_receipt){1, 2, 3, 4, 5, 1};
    /* The peer encodes a structurally valid receipt even when disclosure was
     * not negotiated. Admission must fail before an application sees it. */
    wp_record(&r->peer, &receipt);
    if (enabled) {
      steps(r, 20);
      assert(!sophia_ws_event(r->session, &event));
      assert(event->header.kind == SOPHIA_WF_PRESENTATION_RECEIPT &&
             event->value.presentation_receipt.presentation_epoch == 5);
      assert(!sophia_ws_consume(r->session));
    } else {
      terminal(r);
      assert(sophia_ws_state(r->session) == SOPHIA_WS_FAILED);
      assert(sophia_ws_event(r->session, &event) != 0 && event == NULL);
    }
    wr_drop(r);
  }
}
static void lifecycle_negotiation_requires_actions_and_configuration(void) {
  const uint64_t lifecycle = SOPHIA_WF_CAP_ACTION_LIFECYCLE,
                 actions = SOPHIA_WF_CAP_ACTIONS,
                 configuration = SOPHIA_WF_CAP_CONFIGURATION;
  const uint64_t chosen[] = {lifecycle | actions | configuration,
                             lifecycle | configuration, lifecycle | actions,
                             actions | configuration};
  const uint64_t required = WP_CAPS & ~(lifecycle | actions | configuration |
                                        SOPHIA_WF_CAP_CHORD_ACTIONS);
  unsigned which;
  for (which = 0; which < sizeof(chosen) / sizeof(*chosen); ++which) {
    struct wm_rig *r =
        wr_new_offer(required, lifecycle | actions | configuration);
    r->peer.selected = required | chosen[which];
    if (which == 1 || which == 2) {
      /* Session never selects the lifecycle without both of its inputs. */
      terminal(r);
      assert(sophia_ws_state(r->session) == SOPHIA_WS_FAILED);
    } else {
      wr_ready(r);
      assert(sophia_ws_capabilities(r->session) == r->peer.selected);
    }
    wr_drop(r);
  }
}
static void lifecycle_cause_requires_negotiated_capability(void) {
  const struct sophia_wf_action_lifecycle ended = {
      41, 186, SOPHIA_WF_LIFECYCLE_ENDED, SOPHIA_WF_LIFECYCLE_RELEASED, 3};
  unsigned enabled;
  for (enabled = 0; enabled < 2; ++enabled) {
    struct wm_rig *r = wr_new_caps(
        enabled ? WP_CAPS
                : WP_CAPS & ~(SOPHIA_WF_CAP_ACTION_LIFECYCLE |
                              SOPHIA_WF_CAP_CHORD_ACTIONS));
    const struct sophia_wf_record *event = NULL;
    wr_ready(r);
    /* The peer encodes a valid cause even when it was not negotiated. */
    snapshot_and_cause(r, &ended);
    if (enabled) {
      steps(r, 20);
      assert(!sophia_ws_event(r->session, &event));
      assert(event->header.kind == SOPHIA_WF_CYCLE &&
             event->value.cycle.cause == SOPHIA_WF_ACTION_LIFECYCLE &&
             event->value.cycle.value.action_lifecycle.serial == 41 &&
             event->value.cycle.value.action_lifecycle.reason ==
                 SOPHIA_WF_LIFECYCLE_RELEASED &&
             event->value.cycle.value.action_lifecycle.count == 3);
    } else {
      terminal(r);
      assert(sophia_ws_state(r->session) == SOPHIA_WS_FAILED);
      assert(sophia_ws_event(r->session, &event) != 0 && event == NULL);
    }
    wr_drop(r);
  }
}
/* chord_actions needs action_lifecycle, actions and configuration, which the
 * lifecycle in turn needs: every combination of the four is checked. */
static void chord_negotiation_requires_the_whole_lifecycle(void) {
  const uint64_t bits[] = {SOPHIA_WF_CAP_ACTIONS, SOPHIA_WF_CAP_CONFIGURATION,
                           SOPHIA_WF_CAP_ACTION_LIFECYCLE,
                           SOPHIA_WF_CAP_CHORD_ACTIONS};
  const uint64_t all = bits[0] | bits[1] | bits[2] | bits[3];
  const uint64_t required = WP_CAPS & ~all;
  unsigned combination, i;
  for (combination = 0; combination < 16; ++combination) {
    uint64_t chosen = 0;
    int valid;
    struct wm_rig *r;
    for (i = 0; i < 4; ++i)
      if (combination & (1u << i))
        chosen |= bits[i];
    valid = (!(chosen & bits[2]) || (chosen & (bits[0] | bits[1])) ==
                                        (bits[0] | bits[1])) &&
            (!(chosen & bits[3]) ||
             (chosen & (bits[0] | bits[1] | bits[2])) ==
                 (bits[0] | bits[1] | bits[2]));
    r = wr_new_offer(required, all);
    r->peer.selected = required | chosen;
    if (valid) {
      wr_ready(r);
      assert(sophia_ws_capabilities(r->session) == r->peer.selected);
    } else {
      terminal(r);
      assert(sophia_ws_state(r->session) == SOPHIA_WS_FAILED);
    }
    wr_drop(r);
  }
}
/* indicator_steps needs actions, indicators and output_actions. Each missing
 * one is accepted without indicator_steps, so only that rule can refuse it. */
static void indicator_steps_negotiation_requires_its_dependencies(void) {
  const uint64_t needs[] = {0, SOPHIA_WF_CAP_ACTIONS, SOPHIA_WF_CAP_INDICATORS,
                            SOPHIA_WF_CAP_OUTPUT_ACTIONS};
  const uint64_t steps = SOPHIA_WF_CAP_INDICATOR_STEPS;
  const uint64_t all = needs[1] | needs[2] | needs[3] | steps;
  /* These two need actions themselves. */
  const uint64_t required = WP_CAPS & ~(all | SOPHIA_WF_CAP_ACTION_LIFECYCLE |
                                        SOPHIA_WF_CAP_CHORD_ACTIONS);
  unsigned i, with_steps;
  for (i = 0; i < 4; ++i)
    for (with_steps = 0; with_steps < 2; ++with_steps) {
      struct wm_rig *r = wr_new_offer(required, all);
      wp_put(r->peer.limits + 32, WP_CAPS | steps, 8);
      r->peer.selected = (required | all) & ~needs[i];
      if (!with_steps)
        r->peer.selected &= ~steps;
      if (!i || !with_steps) {
        wr_ready(r);
        assert(sophia_ws_capabilities(r->session) == r->peer.selected);
      } else {
        terminal(r);
        assert(sophia_ws_state(r->session) == SOPHIA_WS_FAILED);
      }
      wr_drop(r);
    }
}
/* held_capture needs surface_instances and presentation_actions, which in turn
 * needs surface_instances: every combination of the three is checked. */
static void held_capture_negotiation_requires_presentation_actions(void) {
  const uint64_t bits[] = {SOPHIA_WF_CAP_SURFACE_INSTANCES,
                           SOPHIA_WF_CAP_PRESENTATION_ACTIONS,
                           SOPHIA_WF_CAP_HELD_CAPTURE};
  const uint64_t all = bits[0] | bits[1] | bits[2];
  const uint64_t required = WP_CAPS & ~all;
  unsigned combination, i;
  for (combination = 0; combination < 8; ++combination) {
    uint64_t chosen = 0;
    int valid;
    struct wm_rig *r;
    for (i = 0; i < 3; ++i)
      if (combination & (1u << i))
        chosen |= bits[i];
    valid = (!(chosen & bits[1]) || (chosen & bits[0])) &&
            (!(chosen & bits[2]) ||
             (chosen & (bits[0] | bits[1])) == (bits[0] | bits[1]));
    r = wr_new_offer(required, all);
    r->peer.selected = required | chosen;
    if (valid) {
      wr_ready(r);
      assert(sophia_ws_capabilities(r->session) == r->peer.selected);
    } else {
      terminal(r);
      assert(sophia_ws_state(r->session) == SOPHIA_WS_FAILED);
    }
    wr_drop(r);
  }
}
/* A client that selected the lifecycle alone (0.5.1 behaviour) refuses
 * cause 8 before an application sees it; one with chord_actions receives it. */
static void chord_action_requires_its_own_capability(void) {
  const struct sophia_wf_chord_action join = {43, 41, 186};
  unsigned enabled;
  for (enabled = 0; enabled < 2; ++enabled) {
    struct wm_rig *r = wr_new_caps(
        enabled ? WP_CAPS : WP_CAPS & ~SOPHIA_WF_CAP_CHORD_ACTIONS);
    const struct sophia_wf_record *event = NULL;
    wr_ready(r);
    snapshot_and_value(r, SOPHIA_WF_CHORD_ACTION, &join, sizeof(join));
    if (enabled) {
      steps(r, 20);
      assert(!sophia_ws_event(r->session, &event));
      assert(event->header.kind == SOPHIA_WF_CYCLE &&
             event->value.cycle.cause == SOPHIA_WF_CHORD_ACTION &&
             event->value.cycle.value.chord_action.serial == 43 &&
             event->value.cycle.value.chord_action.chord_serial == 41 &&
             event->value.cycle.value.chord_action.action == 186);
    } else {
      terminal(r);
      assert(sophia_ws_state(r->session) == SOPHIA_WS_FAILED);
      assert(sophia_ws_event(r->session, &event) != 0 && event == NULL);
    }
    wr_drop(r);
  }
}
static void local_work_wakes_a_poll_first_caller(void) {
  unsigned kind, missed = 0;
  for (kind = 0; kind < 3; ++kind) {
    struct wm_rig *r = wr_new();
    const struct sophia_wf_record *event;
    struct pollfd fd;
    uint64_t ticket = 0;
    int wait;
    wr_ready(r);
    if (kind == 1)
      wp_outcome(&r->peer, 77);
    else if (kind == 2)
      snapshot_and_cycle(r);
    steps(r, 20);
    /* No peer bytes or queued client writes can hide a missing local wakeup. */
    fd = (struct pollfd){sophia_ws_poll_fd(r->session),
                         sophia_ws_poll_events(r->session), 0};
    assert(!(fd.events & POLLOUT) && poll(&fd, 1, 0) == 0);
    assert(sophia_ws_timeout(r->session, r->now) == -1);
    if (kind == 0)
      ticket = wr_submit(r, 1);
    else if (kind == 1) {
      assert(!sophia_ws_event(r->session, &event));
      assert(!sophia_ws_consume(r->session));
    } else
      assert(!sophia_ws_snapshot(r->session, r->now + 1000));
    wait = sophia_ws_timeout(r->session, r->now);
    if (wait != 0) {
      fprintf(stderr, "local work kind=%u: poll timeout=%d, expected 0\n",
              kind, wait);
      ++missed;
    }
    /* One dispatch queues the work; ordinary wire readiness then drives it.
     * An acknowledged idle session must return to sleeping, not spin. */
    assert(!sophia_ws_dispatch(r->session, 0, 65536, r->now));
    assert(sophia_ws_poll_events(r->session) & POLLOUT);
    steps(r, 40);
    if (kind == 0)
      assert(wr_custody(r, ticket) == SOPHIA_WS_SUBMITTED);
    else if (kind == 1)
      assert(r->peer.acked == 3);
    else
      assert(!sophia_ws_snapshot_result(r->session, &event));
    assert(sophia_ws_timeout(r->session, r->now) == -1);
    assert(!(sophia_ws_poll_events(r->session) & POLLOUT));
    wr_drop(r);
  }
  assert(!missed);
}
int main(void) {
#define RUN(test)                                                              \
  do {                                                                         \
    test_case = #test;                                                         \
    test();                                                                    \
  } while (0)
  for (wm_attached_mode = 0; wm_attached_mode < 2; ++wm_attached_mode) {
    RUN(local_work_wakes_a_poll_first_caller);
    RUN(bootstrap_and_partial_writes);
    RUN(submitted_and_error_both_orders);
    RUN(ealready_without_custody_is_unknown);
    RUN(refusal_continues_without_consuming_domain);
    RUN(retry_is_paced_and_keeps_identity);
    RUN(held_event_and_ack_reply_block_next_transaction);
    RUN(invalid_events_stop_custody_scan);
    RUN(short_submit_and_final_read_preserve_observed_custody);
    RUN(snapshot_is_complete_bound_and_pin_released);
    RUN(status_shares_the_fetch_slot_without_consuming_a_cycle);
    RUN(status_rejects_mismatches_and_bad_counts);
    RUN(mismatched_snapshot_refuses);
    RUN(idle_partial_and_clock_deadlines);
    RUN(complete_held_event_outlives_assembly_deadline);
    RUN(partial_event_deadline_runs_during_pending_ack);
    RUN(deadline_never_sends_and_close_classifies);
    RUN(bad_limits_and_negotiation_refuse);
    RUN(retired_output_transport_api_refuses);
    RUN(impossible_offer_refuses_before_submission);
    RUN(event_lengths_and_sequences_fail_immediately);
    RUN(ack_faults_and_revocation_keep_custody);
    RUN(profile_commands_and_outcomes_are_ordered);
    RUN(profile_completions_preserve_echo_and_domain_allocator);
    RUN(snapshot_retry_is_paced_and_truncation_refuses);
    RUN(full_retained_journal_still_observes_submitted);
    RUN(presentation_receipt_requires_negotiated_capability);
    RUN(lifecycle_negotiation_requires_actions_and_configuration);
    RUN(lifecycle_cause_requires_negotiated_capability);
    RUN(chord_negotiation_requires_the_whole_lifecycle);
    RUN(chord_action_requires_its_own_capability);
    RUN(held_capture_negotiation_requires_presentation_actions);
    RUN(indicator_steps_negotiation_requires_its_dependencies);
  }
#undef RUN
  puts("wm_session_test: scripted 9P custody, snapshot and deadline controls "
       "passed");
  return 0;
}
