#include "namespace/internal.h"
#include <assert.h>
#include <string.h>
#define GRANT(id, path, lifetime)                                              \
  "{\"version\":1,\"status\":\"granted\",\"grant\":" id                        \
  ",\"directory\":\"" path "\",\"lifetime\":" lifetime ",\"grants\":null}"
int main(void) {
  struct sophia_ns_result r;
  const char *good = GRANT("2", "/grant", "9");
  const char *bad[] = {GRANT("0", "/grant", "9"), GRANT("2", "relative", "9"),
                       GRANT("2", "/grant", "0"),
                       GRANT("18446744073709551616", "/grant", "9"),
                       GRANT("2", "/grant", "9") "x"};
  size_t k;
  assert(!sophia_ns_parse_result((const unsigned char *)good, strlen(good),
                                 SOPHIA_NS_ISSUE, &r));
  assert(r.grant == 2 && r.lifetime == 9 && !strcmp(r.directory, "/grant"));
  assert(sophia_ns_parse_result((const unsigned char *)good, strlen(good),
                                SOPHIA_NS_LIST, &r) < 0);
  for (k = 0; k < strlen(good); k++)
    assert(sophia_ns_parse_result((const unsigned char *)good, k,
                                  SOPHIA_NS_ISSUE, &r) < 0);
  for (k = 0; k < sizeof bad / sizeof bad[0]; k++)
    assert(sophia_ns_parse_result((const unsigned char *)bad[k], strlen(bad[k]),
                                  SOPHIA_NS_ISSUE, &r) < 0);
  assert(r.grant == 2 && r.lifetime == 9);
  return 0;
}
