#define _POSIX_C_SOURCE 200809L
#include "sophia_portal_requester_session.h"
#include <assert.h>
#include <sched.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static uint64_t now(void) {
  struct timespec t;
  assert(!clock_gettime(CLOCK_MONOTONIC, &t));
  return (uint64_t)t.tv_sec * 1000 + (uint64_t)t.tv_nsec / 1000000;
}
static int pump_budget(struct sophia_pqr *s, size_t budget) {
  uint64_t time = now();
  int e = sophia_pqr_dispatch(s, time, budget);
  if (e)
    return e;
  while (sophia_pqr_event(s))
    assert(!sophia_pqr_consume(s, time));
  e = sophia_pqr_acknowledge(s, time);
  assert(!e || e == SOPHIA_PQS_BUSY);
  sched_yield();
  return 0;
}
static void pump(struct sophia_pqr *s) { assert(!pump_budget(s, 65536)); }
static void wait_reply(struct sophia_9p_client *wire,
                       struct sophia_9p_reply *reply) {
  do {
    assert(sophia_9p_service(wire, 65536) >= 0);
    sched_yield();
  } while (sophia_9p_peek(wire, reply) == SOPHIA_9P_AGAIN);
}
int main(int argc, char **argv) {
  struct sophia_9p_client wire;
  struct sophia_9p_handle handle;
  struct sophia_9p_reply reply;
  struct sophia_pqo opening;
  struct sophia_pqr session;
  struct sophia_pqr_request_id id;
  struct sophia_pq_request request = {0};
  static unsigned char payload[SOPHIA_PQ_CLIPBOARD_V2_BYTES];
  uint32_t root;
  uint64_t deadline = now() + 8000;
  size_t length, storage_length;
  void *storage;
  const char *mode;
  int e, denied, cancel, completed, refuse, v2;
  uint32_t msize;
  uint16_t revision;
  assert(argc == 3 || argc == 4);
  alarm(9);
  /* A "v2-" prefix runs the same mode after opting into revision 2. */
  v2 = !strncmp(argv[1], "v2-", 3);
  mode = argv[1] + (v2 ? 3 : 0);
  refuse = !v2 && !strcmp(mode, "refuse-v2");
  revision = v2 || refuse ? 2 : 1;
  msize = v2 ? 65536 : 4096;
  storage_length = sophia_9p_storage_bytes(msize, 8);
  storage = malloc(storage_length);
  assert(storage);
  length = (size_t)strtoul(argv[2], NULL, 10);
  denied = !strcmp(mode, "denied");
  assert(length <= (v2 ? sizeof payload : 65536u) || denied);
  cancel = !strcmp(mode, "cancel") || !strcmp(mode, "cancel-partial");
  completed = !strcmp(mode, "completed");
  assert(refuse || denied || cancel || completed || !strcmp(mode, "revoked") ||
         !strcmp(mode, "disconnect") || !strcmp(mode, "lost-outcome"));
  /* The owner supplies and admits stdin; this peer opens no endpoint. */
  assert(!sophia_9p_init(&wire, 0, msize, 8, 16, storage, storage_length));
  assert(!sophia_9p_version(&wire, &handle));
  wait_reply(&wire, &reply);
  assert(reply.type == 101 && !sophia_9p_consume(&wire, reply.handle));
  assert(!sophia_9p_attach(&wire, "", "", &handle, &root));
  wait_reply(&wire, &reply);
  assert(reply.type == 105 && !sophia_9p_consume(&wire, reply.handle));
  assert(!sophia_pqo_init(&opening, &wire, root, now(), deadline));
  while (!sophia_pqo_ready(&opening)) {
    assert(!sophia_pqo_dispatch(&opening, now(), 65536));
    sched_yield();
  }
  assert(!sophia_pqr_init(&session, &opening, revision, revision, deadline));
  while (!sophia_pqr_transaction_ready(&session)) {
    e = pump_budget(&session, 65536);
    if (e) {
      assert(refuse && e == SOPHIA_PQR_REFUSED);
      close(0);
      free(storage);
      return 0;
    }
  }
  assert(!refuse && session.journal.revision == revision);
  request.transfer = 1;
  request.source = 1;
  request.target = 2;
  request.kind = SOPHIA_PQ_CLIPBOARD;
  request.mime_present = 1;
  request.mime = argc == 4 ? argv[3] : "UTF8_STRING";
  request.mime_length = strlen(request.mime);
  request.byte_size = length;
  request.generation = 9;
  request.deadline_msec = 10000;
  assert(!sophia_pqr_request(&session, &request, now(), deadline, &id));
  while (!sophia_pqr_transaction_ready(&session))
    pump(&session);
  if (denied) {
    assert(sophia_pqr_transfer(&session, id)->state == SOPHIA_PQF_DENIED);
  } else {
    assert(sophia_pqr_transfer(&session, id)->state == SOPHIA_PQF_ALLOWED);
    if (argc == 4) {
      for (size_t i = 0; i < length; ++i)
        payload[i] = (unsigned char)(i ^ (i >> 8));
    } else {
      memset(payload, 17, length);
    }
    {
      uint64_t time = now();
      assert(sophia_pqr_begin(&session, id, payload, length, time, time));
      assert(!session.upload_present);
    }
    assert(!sophia_pqr_begin(&session, id, payload, length, now(), deadline));
    if (!strcmp(mode, "cancel-partial")) {
      size_t written = 0;
      do {
        assert(!pump_budget(&session, 1));
        assert(!sophia_pqr_upload_written(&session, id, &written));
      } while (!written || !sophia_pqr_transaction_ready(&session));
      assert(written > 0 && written < length);
    } else {
      while (!sophia_pqr_upload_ready(&session, id) ||
             !sophia_pqr_transaction_ready(&session))
        pump(&session);
    }
    if (!strcmp(mode, "disconnect")) {
      const struct sophia_pqf *transfer;
      sophia_pqr_close(&session);
      close(0);
      transfer = sophia_pqr_transfer(&session, id);
      assert(transfer && transfer->state == SOPHIA_PQF_ALLOWED &&
             transfer->closed && !sophia_pqf_grant(transfer));
      assert(!sophia_pqr_release_upload(&session, id));
      free(storage);
      return 0;
    }
    if (cancel)
      assert(!sophia_pqr_cancel(&session, id, now(), deadline));
    else
      assert(!sophia_pqr_end(&session, id, now(), deadline));
    if (!strcmp(mode, "lost-outcome")) {
      const struct sophia_pqf *transfer;
      while (!sophia_pqr_dispatch(&session, now(), 65536))
        sched_yield();
      transfer = sophia_pqr_transfer(&session, id);
      assert(transfer && transfer->state == SOPHIA_PQF_END_ISSUED &&
             transfer->closed && !sophia_pqf_grant(transfer));
      close(0);
      assert(!sophia_pqr_release_upload(&session, id));
      free(storage);
      return 0;
    }
    do {
      pump(&session);
      e = sophia_pqr_release_upload(&session, id);
      assert(!e || e == SOPHIA_PQS_BUSY);
    } while (e);
    assert(sophia_pqr_transfer(&session, id)->state ==
           (completed ? SOPHIA_PQF_COMPLETED : SOPHIA_PQF_REVOKED));
  }
  do {
    pump(&session);
    e = sophia_pqr_release_transfer(&session, id, now());
    assert(!e || e == SOPHIA_PQS_BUSY);
  } while (e);
  sophia_pqr_close(&session);
  close(0);
  free(storage);
  return 0;
}
