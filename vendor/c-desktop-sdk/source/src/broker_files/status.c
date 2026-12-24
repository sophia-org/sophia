#include "../sophia_broker_session.h"
#include "internal.h"
#include <string.h>

static int number(const unsigned char **p, const unsigned char *end,
                  const char *prefix, uint64_t *out) {
  size_t n = strlen(prefix);
  const unsigned char *first;
  uint64_t x = 0;
  if ((size_t)(end - *p) < n || memcmp(*p, prefix, n))
    return -1;
  *p += n;
  first = *p;
  while (*p != end && **p >= '0' && **p <= '9') {
    unsigned d = **p - '0';
    if (x > (UINT64_MAX - d) / 10)
      return -1;
    x = x * 10 + d;
    ++*p;
  }
  if (*p == first || (*p - first > 1 && *first == '0'))
    return -1;
  *out = x;
  return 0;
}
/* The exact line an established session may be given: its own epoch,
 * revision 2 (never `none`) and counts within its journal limits. */
int sophia_br_status_parse(const unsigned char *line, size_t size,
                           uint64_t epoch,
                           const struct sophia_bf_limits *limits,
                           struct sophia_br_status *out) {
  const unsigned char *p = line, *end = line + size;
  uint64_t found, revision, records, bytes;
  if (number(&p, end, "sophia-broker-status version=1 epoch=", &found) ||
      number(&p, end, " revision=", &revision) ||
      number(&p, end, " journal_records=", &records) ||
      number(&p, end, " journal_bytes=", &bytes) || end - p != 1 ||
      *p != '\n' || found != epoch || revision != 2 ||
      records > limits->journal_records || bytes > limits->journal_bytes ||
      !records != !bytes || bytes < records * 32u)
    return -1;
  out->epoch = epoch;
  out->revision = 2;
  out->journal_records = (uint32_t)records;
  out->journal_bytes = (uint32_t)bytes;
  out->available = 1;
  return 0;
}
