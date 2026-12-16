/* Decoder for the exact compact v1 result grammar. No general JSON input. */
#include "internal.h"
#include <errno.h>
#include <string.h>

struct input {
  const unsigned char *p;
  size_t n;
};
static int take(struct input *i, const char *literal) {
  size_t n = strlen(literal);
  if (n > i->n || memcmp(i->p, literal, n))
    return 0;
  i->p += n;
  i->n -= n;
  return 1;
}
static int number(struct input *i, uint64_t *out) {
  uint64_t n = 0;
  if (!i->n || *i->p < '0' || *i->p > '9')
    return 0;
  do {
    unsigned d = *i->p++ - '0';
    i->n--;
    if (n > (UINT64_MAX - d) / 10)
      return 0;
    n = 10 * n + d;
  } while (n && i->n && *i->p >= '0' && *i->p <= '9');
  *out = n;
  return 1;
}
int sophia_ns_recipe_valid(const char *s) {
  size_t n;
  if (!s || !*s)
    return 0;
  for (n = 0; s[n]; ++n) {
    if (n == 64 ||
        !((s[n] >= 'a' && s[n] <= 'z') || (s[n] >= '0' && s[n] <= '9') ||
          s[n] == '_' || s[n] == '-'))
      return 0;
  }
  return 1;
}
static int text(struct input *i, char *out, size_t size) {
  size_t n = 0;
  if (!take(i, "\""))
    return 0;
  while (i->n && *i->p != '"') {
    unsigned c = *i->p++;
    i->n--;
    if (c < 32 || n + 1 >= size)
      return 0;
    if (c == '\\') {
      if (take(i, "\""))
        c = '"';
      else if (take(i, "\\"))
        c = '\\';
      else if (take(i, "n"))
        c = '\n';
      else if (take(i, "t"))
        c = '\t';
      else if (take(i, "r"))
        c = '\r';
      else if (take(i, "f"))
        c = '\f';
      else if (take(i, "b"))
        c = '\b';
      else if (take(i, "u00") && i->n >= 2) {
        static const char hex[] = "0123456789abcdef";
        const char *a = strchr(hex, i->p[0]), *b = strchr(hex, i->p[1]);
        if (!a || !b || !i->p[0] || !i->p[1])
          return 0;
        c = (unsigned)((a - hex) * 16 + (b - hex));
        if (!c || c >= 32 || (c >= 8 && c <= 13 && c != 11))
          return 0;
        i->p += 2;
        i->n -= 2;
      } else
        return 0;
    }
    out[n++] = (char)c;
  }
  out[n] = 0;
  return take(i, "\"") && sophia_ns_utf8((unsigned char *)out, n, 0);
}
static int entries(struct input *i, struct sophia_ns_result *out) {
  if (!take(i, "["))
    return 0;
  if (take(i, "]"))
    return 1;
  do {
    struct sophia_ns_entry *e;
    if (out->count >= 16)
      return 0;
    e = &out->grants[out->count++];
    if (!take(i, "{\"grant\":") || !number(i, &e->grant) || !e->grant ||
        !take(i, ",\"recipe\":") || !text(i, e->recipe, sizeof e->recipe) ||
        !sophia_ns_recipe_valid(e->recipe) || !take(i, ",\"lifetime\":") ||
        !number(i, &e->lifetime) || !take(i, "}"))
      return 0;
  } while (take(i, ","));
  return take(i, "]");
}
int sophia_ns_parse_result(const unsigned char *p, size_t n,
                           enum sophia_ns_operation op,
                           struct sophia_ns_result *out) {
  struct input i = {p, n};
  struct sophia_ns_result result = {.relay = -1};
  int error = 0;
  errno = EPROTO;
  if (n > 16384 || !take(&i, "{\"version\":1,\"status\":\""))
    return -1;
  if (take(&i, "granted\"")) {
    if (op != SOPHIA_NS_ISSUE || !take(&i, ",\"grant\":") ||
        !number(&i, &result.grant) || !result.grant ||
        !take(&i, ",\"directory\":") ||
        !text(&i, result.directory, sizeof result.directory) ||
        result.directory[0] != '/' || !take(&i, ",\"lifetime\":") ||
        !number(&i, &result.lifetime) || !result.lifetime ||
        !take(&i, ",\"grants\":null"))
      return -1;
  } else {
    if (take(&i, "denied\""))
      error = EACCES;
    else if (take(&i, "unknown\""))
      error = ENOENT;
    else if (take(&i, "unavailable\""))
      error = EAGAIN;
    else if (op == SOPHIA_NS_ISSUE || !take(&i, "done\""))
      return -1;
    if (!take(
            &i,
            ",\"grant\":null,\"directory\":null,\"lifetime\":null,\"grants\":"))
      return -1;
    if (!error && op == SOPHIA_NS_LIST) {
      if (!entries(&i, &result))
        return -1;
    } else if (!take(&i, "null"))
      return -1;
  }
  if (!take(&i, "}") || i.n)
    return -1;
  if (error) {
    errno = error;
    return -1;
  }
  *out = result;
  return 0;
}
