#ifndef SOPHIA_SM_STORAGE_H
#define SOPHIA_SM_STORAGE_H
#include "sophia_shared_memory.h"

struct sm_storage {
    unsigned char *addr;
    size_t length, extent;
    int fd;
};

int sophia_sm_storage_new(struct sm_storage *s, size_t len, int ring);
int sophia_sm_storage_view(struct sm_storage *s, struct sm_storage *out, int frozen);
int sophia_sm_storage_copy(const struct sm_storage *s, size_t at, void *dst, size_t n);
void sophia_sm_storage_close(struct sm_storage *s);
#ifdef __linux__
int sophia_sm_storage_session_writer(int fd, size_t bytes, unsigned char **base);
int sophia_sm_storage_check_r10(int fd, size_t len);
int sophia_sm_storage_import(int fd, size_t len, int frozen, struct sm_storage *out);
#endif
#ifdef __APPLE__
int sophia_sm_storage_inherit(struct sm_storage *s);
#endif
#endif
