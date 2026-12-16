#ifndef SOPHIA_NAMESPACE_INTERNAL_H
#define SOPHIA_NAMESPACE_INTERNAL_H
#include "sophia_namespace.h"
int sophia_ns_path_valid(const unsigned char *, size_t);
int sophia_ns_utf8(const unsigned char *, size_t, int);
int sophia_ns_connect_path(int, const char *);
int sophia_ns_recipe_valid(const char *);
int sophia_ns_parse_result(const unsigned char *, size_t, enum sophia_ns_operation, struct sophia_ns_result *);
#endif
