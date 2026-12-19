#include "sophia_portal_clipboard.h"
#include <assert.h>
#include <errno.h>
#include <sched.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>
/* Faults: 0 full 1 MiB, 1 65537 bytes, 2 absent, 3 revoked after one chunk,
 * 4 wrong profile, 5 one byte past 1 MiB, 6 iounit 1000, 7 idle past the init
 * deadline, 8 fetch at it, 9 fetch deadline clamped to it. */
enum { CASES = 10 };
static uint64_t get(const unsigned char *p, size_t n) {
  uint64_t v = 0;
  size_t i;
  for (i = 0; i < n; ++i)
    v |= (uint64_t)p[i] << (i * 8);
  return v;
}
static void put(unsigned char *p, uint64_t v, size_t n) {
  size_t i;
  for (i = 0; i < n; ++i)
    p[i] = (unsigned char)(v >> (i * 8));
}
static int exact(int fd, void *p, size_t n) {
  size_t used = 0;
  while (used < n) {
    ssize_t r = read(fd, (unsigned char *)p + used, n - used);
    if (r < 0 && errno == EINTR)
      continue;
    if (!r)
      return 0;
    assert(r > 0);
    used += (size_t)r;
  }
  return 1;
}
static void send_reply(int fd, unsigned type, unsigned tag, const void *p,
                       size_t n) {
  static unsigned char b[SOPHIA_PCV_RANGE_BYTES + 64];
  size_t used = 0;
  put(b, n + 7, 4);
  b[4] = (unsigned char)type;
  put(b + 5, tag, 2);
  if (n)
    memcpy(b + 7, p, n);
  while (used < n + 7) {
    ssize_t r = write(fd, b + used, n + 7 - used);
    assert(r > 0);
    used += (size_t)r;
  }
}
static void lerror(int fd, unsigned tag, unsigned error) {
  unsigned char r[4];
  put(r, error, 4);
  send_reply(fd, 7, tag, r, 4);
}
static void peer(int fd, unsigned fault) {
  static unsigned char b[4096], r[SOPHIA_PCV_RANGE_BYTES + 16];
  const char *api = "sophia-portal-client version=1 epoch=7 "
                    "request=unavailable fd_transfer=none\n";
  const char *profile =
      fault == 4 ? "clipboard-v2 max=65536 range=16384 outstanding=1\n"
                 : SOPHIA_PCV_PROFILE;
  size_t total = fault == 1   ? 65537
                 : fault == 5 ? SOPHIA_PCV_MAX_BYTES + 1
                              : SOPHIA_PCV_MAX_BYTES;
  char names[16][16] = {{0}};
  unsigned clunked_reader = 0, clunked_transfer = 0, chunks = 0, eof = 0;
  while (exact(fd, b, 7)) {
    size_t n = (size_t)get(b, 4) - 7, i;
    unsigned type = b[4], tag = (unsigned)get(b + 5, 2), fid;
    assert(n <= sizeof b - 7 && exact(fd, b + 7, n));
    fid = n >= 4 ? (unsigned)get(b + 7, 4) : 0;
    memset(r, 0, 32);
    switch (type) {
    case 100:
      send_reply(fd, 101, tag, b + 7, n);
      break;
    case 104:
      r[0] = 128;
      send_reply(fd, 105, tag, r, 13);
      break;
    case 110: {
      unsigned newfid = (unsigned)get(b + 11, 4);
      size_t len = (size_t)get(b + 17, 2);
      assert(newfid < 16 && get(b + 15, 2) == 1 && len < 16);
      memcpy(names[newfid], b + 19, len);
      names[newfid][len] = 0;
      if (fault == 2 && !strcmp(names[newfid], "clipboard-v2")) {
        lerror(fd, tag, 2);
        break;
      }
      assert(!strcmp(names[newfid], "api") ||
             !strcmp(names[newfid], "clipboard-v2") ||
             (!strcmp(names[newfid], "transfer-v2") && !clunked_reader));
      r[0] = 1;
      send_reply(fd, 111, tag, r, 15);
      break;
    }
    case 12:
      assert(fid < 16 && names[fid][0] && !get(b + 11, 4));
      put(r + 13, fault == 6 ? 1000 : 0, 4);
      send_reply(fd, 13, tag, r, 17);
      break;
    case 116: {
      uint64_t offset = get(b + 11, 8);
      size_t count = (size_t)get(b + 19, 4);
      const char *text = !strcmp(names[fid], "api") ? api : profile;
      if (!strcmp(names[fid], "transfer-v2")) {
        assert(count <= (fault == 6 ? 1000 : SOPHIA_PCV_RANGE_BYTES) &&
               offset + count <= SOPHIA_PCV_MAX_BYTES + 1);
        if (fault == 3 && chunks == 1) {
          lerror(fd, tag, 116);
          break;
        }
        if (offset >= total)
          count = 0;
        else if (count > total - offset)
          count = total - offset;
        eof |= !count;
        chunks += count > 0;
        for (i = 0; i < count; ++i)
          r[4 + i] = (unsigned char)((offset + i) ^ ((offset + i) >> 8));
      } else {
        assert(offset <= strlen(text));
        if (count > strlen(text) - offset)
          count = strlen(text) - offset;
        memcpy(r + 4, text + offset, count);
      }
      put(r, count, 4);
      send_reply(fd, 117, tag, r, count + 4);
      break;
    }
    case 120:
      assert(fid < 16 && names[fid][0]);
      clunked_reader += !strcmp(names[fid], "clipboard-v2");
      if (!strcmp(names[fid], "transfer-v2")) {
        assert(!clunked_reader);
        ++clunked_transfer;
      }
      names[fid][0] = 0;
      send_reply(fd, 121, tag, NULL, 0);
      break;
    default:
      assert(0);
    }
  }
  /* A deadline is terminal: the caller retires the connection unclunked. */
  assert(clunked_reader == (fault != 2 && fault < 7));
  assert(clunked_transfer == (fault != 2 && fault != 4 && fault < 7));
  assert(eof == (fault <= 1 || fault == 6));
  close(fd);
  _exit(0);
}
static void wait_reply(struct sophia_9p_client *w, struct sophia_9p_reply *r) {
  do {
    assert(sophia_9p_service(w, 65536) >= 0);
    sched_yield();
  } while (sophia_9p_peek(w, r) == SOPHIA_9P_AGAIN);
}
int main(void) {
  static unsigned char storage[SOPHIA_PCV_MAX_BYTES];
  size_t bytes = sophia_9p_storage_bytes(65536, 4);
  void *wire_storage = malloc(bytes);
  unsigned fault;
  assert(wire_storage);
  alarm(20);
  for (fault = 0; fault < CASES; ++fault) {
    struct sophia_9p_client wire;
    struct sophia_9p_handle handle;
    struct sophia_9p_reply reply;
    struct sophia_po opening;
    struct sophia_pcv clip;
    const void *result;
    size_t length, i;
    uint32_t root;
    int pair[2], status;
    pid_t child;
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, pair));
    child = fork();
    assert(child >= 0);
    if (!child) {
      close(pair[0]);
      peer(pair[1], fault);
    }
    close(pair[1]);
    assert(!sophia_9p_init(&wire, pair[0], 65536, 4, 3, wire_storage, bytes));
    assert(!sophia_9p_version(&wire, &handle));
    wait_reply(&wire, &reply);
    assert(reply.type == 101 && !sophia_9p_consume(&wire, reply.handle));
    assert(!sophia_9p_attach(&wire, "", "", &handle, &root));
    wait_reply(&wire, &reply);
    assert(reply.type == 105 && !sophia_9p_consume(&wire, reply.handle));
    assert(!sophia_po_init(&opening, &wire, root, 0, 10000));
    while (!sophia_po_ready(&opening)) {
      assert(!sophia_po_dispatch(&opening, 1, 65536));
      sched_yield();
    }
    assert(!sophia_pcv_init(&clip, &opening, 1, 100));
    assert(!sophia_po_ready(&opening));
    assert(sophia_pcv_fetch(&clip, storage, sizeof storage, 1, 100) ==
           SOPHIA_PS_INVALID);
    while (!clip.error && !sophia_pcv_open(&clip))
      assert(!sophia_pcv_dispatch(&clip, 1, 65536) || fault == 2 || fault == 4);
    if (fault == 2 || fault == 4) {
      assert(clip.error == (fault == 2 ? SOPHIA_PS_REMOTE : SOPHIA_PS_INVALID));
      assert(fault == 4 || clip.remote_error == 2);
      assert(wire.fid_count == 1);
      goto next;
    }
    /* Idle open reader: nothing happens until the caller fetches. */
    assert(!sophia_pcv_dispatch(&clip, 50, 65536) && sophia_pcv_open(&clip));
    if (fault == 7 || fault == 8) {
      if (fault == 7)
        assert(sophia_pcv_dispatch(&clip, 100, 65536) == SOPHIA_PS_DEADLINE);
      else
        assert(sophia_pcv_fetch(&clip, storage, sizeof storage, 100, 200) ==
               SOPHIA_PS_DEADLINE);
      assert(clip.error == SOPHIA_PS_DEADLINE && !sophia_pcv_open(&clip) &&
             sophia_pcv_fetch(&clip, storage, sizeof storage, 100, 200) ==
                 SOPHIA_PS_INVALID);
      goto next;
    }
    assert(sophia_pcv_fetch(&clip, storage, sizeof storage - 1, 50, 150) ==
           SOPHIA_PS_INVALID);
    memset(storage, 0xa5, sizeof storage);
    assert(!sophia_pcv_fetch(&clip, storage, sizeof storage, 50, 150));
    assert(!sophia_pcv_open(&clip) && clip.deadline == 100);
    if (fault == 9) {
      assert(sophia_pcv_dispatch(&clip, 100, 65536) == SOPHIA_PS_DEADLINE);
      goto next;
    }
    while (!clip.error && !sophia_pcv_result(&clip, &result, &length))
      assert(!sophia_pcv_dispatch(&clip, 51, 65536) || fault == 3 ||
             fault == 5);
    if (fault == 3 || fault == 5) {
      assert(clip.error == (fault == 3 ? SOPHIA_PS_REMOTE : SOPHIA_PS_INVALID));
      assert(fault == 5 || clip.remote_error == 116);
      assert(!sophia_pcv_received(&clip) && wire.fid_count == 1 &&
             !sophia_pcv_result(&clip, &result, &length));
      goto next;
    }
    assert(!sophia_pcv_finish(&clip, &result, &length) && result == storage);
    assert(length == (fault == 1 ? 65537 : SOPHIA_PCV_MAX_BYTES));
    for (i = 0; i < length; ++i)
      assert(storage[i] == (unsigned char)(i ^ (i >> 8)));
    for (; i < sizeof storage; ++i)
      assert(storage[i] == 0xa5);
    assert(sophia_po_ready(&opening) && wire.fid_count == 1);
  next:
    close(pair[0]);
    assert(waitpid(child, &status, 0) == child && WIFEXITED(status) &&
           !WEXITSTATUS(status));
  }
  free(wire_storage);
  return 0;
}
