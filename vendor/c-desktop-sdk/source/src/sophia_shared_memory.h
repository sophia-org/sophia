#ifndef SOPHIA_SHARED_MEMORY_H
#define SOPHIA_SHARED_MEMORY_H

/* Experimental storage only. No session or transport authority.
 * Serialize handle access except where noted. Borrowed pointers expire at
 * the next state change or destruction. Outputs receive ownership on success only.
 * Never use or destroy fork-excluded mappings in a child. */
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define SOPHIA_SM_MAX_BYTES (4u * 1024u * 1024u)
#define SOPHIA_SM_MAX_SLOTS 4u

enum sophia_sm_status {
    SOPHIA_SM_OK, SOPHIA_SM_INVALID, SOPHIA_SM_BUSY, SOPHIA_SM_STALE,
    SOPHIA_SM_CHANGED, SOPHIA_SM_EXHAUSTED, SOPHIA_SM_UNSUPPORTED, SOPHIA_SM_SYSTEM,
    SOPHIA_SM_BAD_SEALS, SOPHIA_SM_WRONG_LENGTH, SOPHIA_SM_SHORT_READ
};
struct sophia_sm_caps {
    int local_freeze, verified_import, ring, reversible_transfer;
};
struct sophia_sm_offer {
    uint64_t epoch, generation;
    size_t slot, bytes;
};
typedef struct sophia_sm_writer sophia_sm_writer;
typedef struct sophia_sm_frozen sophia_sm_frozen;
typedef struct sophia_sm_ring sophia_sm_ring;
typedef struct sophia_sm_reader sophia_sm_reader;
typedef struct sophia_sm_pool sophia_sm_pool;
typedef struct sophia_sm_lease sophia_sm_lease;

struct sophia_sm_caps sophia_sm_capabilities(void);
/* Zero size means invalid geometry. */
size_t sophia_sm_source_size(size_t slots, size_t capacity);
int sophia_sm_new(size_t bytes, sophia_sm_writer **out);
unsigned char *sophia_sm_write(sophia_sm_writer *writer);
void sophia_sm_writer_free(sophia_sm_writer *writer);
/* Consumes the writer on all outcomes. Transfer refusal preserves it. */
int sophia_sm_freeze(sophia_sm_writer *writer, sophia_sm_frozen **out);
int sophia_sm_try_transfer(sophia_sm_writer *writer);
const unsigned char *sophia_sm_read(const sophia_sm_frozen *region, size_t *bytes);
void sophia_sm_frozen_free(sophia_sm_frozen *region);

/* Positioned source reads. Choose the role and per-slot maximum locally.
 * Check the grant's slot count and total budgets separately. */
#define SOPHIA_SM_MAX_READ_BYTES (1024u * 1024u)
enum sophia_sm_source_role {
    SOPHIA_SM_SHELL_R10 = 1, SOPHIA_SM_SHELL, SOPHIA_SM_APPLICATION
};
struct sophia_sm_source_layout {
    enum sophia_sm_source_role role;
    size_t slots, capacity, max_slot_bytes;
};
typedef struct sophia_sm_source_reader sophia_sm_source_reader;
/* Returns zero on invalid geometry. Optional extent is set on success. */
size_t sophia_sm_source_bytes(struct sophia_sm_source_layout layout, size_t *slot_extent);
int sophia_sm_slot_offset(struct sophia_sm_source_layout layout, size_t slot, uint64_t *offset);
/* Consumes fd on all paths. Only r10 on Linux accepts an external source. */
int sophia_sm_import_r10(int fd, struct sophia_sm_source_layout layout,
                         sophia_sm_source_reader **out);
/* One read at any in-range offset, including headers, of 1 to 1048576 bytes.
 * No retry or allocation. Discard the entire attempted image on any failure.
 * This reader may be shared with a worker. Give each read a private destination.
 * Keep the reader and charge alive until all reads have finished. */
int sophia_sm_read_at(const sophia_sm_source_reader *reader, uint64_t offset,
                      void *dst, size_t bytes);
void sophia_sm_source_reader_free(sophia_sm_source_reader *reader);

int sophia_sm_ring_new(size_t slots, size_t capacity, uint64_t epoch, sophia_sm_ring **out);
void sophia_sm_ring_free(sophia_sm_ring *ring);
int sophia_sm_register(sophia_sm_ring *ring, sophia_sm_reader **out);
void sophia_sm_reader_free(sophia_sm_reader *reader);
/* Fill every byte before publish. One borrow until cancel or publish. */
int sophia_sm_acquire(sophia_sm_ring *ring, size_t bytes, unsigned char **data);
void sophia_sm_cancel(sophia_sm_ring *ring);
int sophia_sm_publish(sophia_sm_ring *ring, struct sophia_sm_offer *out);
/* Owner only, after authentication of the exact release. */
int sophia_sm_release(sophia_sm_ring *ring, struct sophia_sm_offer offer);
int sophia_sm_pool_new(size_t count, size_t capacity, sophia_sm_pool **out);
void sophia_sm_pool_free(sophia_sm_pool *pool);
int sophia_sm_capture(sophia_sm_reader *reader, struct sophia_sm_offer offer,
                      sophia_sm_pool *pool, sophia_sm_lease **out);
/* A lease outlives its pool. Balance capture and every retain with a drop. */
int sophia_sm_retain(sophia_sm_lease *lease);
void sophia_sm_drop(sophia_sm_lease *lease);
const unsigned char *sophia_sm_bytes(const sophia_sm_lease *lease, size_t *bytes);
/* Caller owns both nonblocking stream ends. Arm, drain and recheck state. */
int sophia_sm_notifications(int ends[2]);

#if defined(__linux__)
/* Borrow the descriptor, duplicate before handing it off. Imports consume fd. */
int sophia_sm_frozen_fd(const sophia_sm_frozen *region);
int sophia_sm_reader_fd(const sophia_sm_reader *reader);
int sophia_sm_import(int fd, size_t bytes, sophia_sm_frozen **out);
int sophia_sm_reader_import(int fd, size_t slots, size_t capacity, uint64_t epoch,
                            sophia_sm_reader **out);
#elif defined(__APPLE__)
/* Supervised single-threaded fork fixture only. Future children inherit this view. */
int sophia_sm_inherit_read_only(sophia_sm_reader *reader);
#endif

#ifdef __cplusplus
}
#endif
#endif
