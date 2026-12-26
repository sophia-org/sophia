#include "storage.h"
#include "pixel.h"
#include <errno.h>
#include <stdlib.h>
#include <unistd.h>

struct sophia_sm_source_reader {
    struct sm_storage storage;
};

size_t sophia_sm_source_bytes(struct sophia_sm_source_layout layout, size_t *slot_extent)
{
    size_t bytes;
    if (layout.capacity > layout.max_slot_bytes)
        return 0;
    switch (layout.role) {
    case SOPHIA_SM_SHELL_R10:
        bytes = sophia_sm_source_size(layout.slots, layout.capacity);
        if (bytes && slot_extent)
            *slot_extent = bytes / layout.slots;
        return bytes;
    case SOPHIA_SM_SHELL:
        return sm_px_layout(PX_SHELL, layout.slots, layout.capacity, slot_extent);
    case SOPHIA_SM_APPLICATION:
        return sm_px_layout(PX_APP, layout.slots, layout.capacity, slot_extent);
    default:
        return 0;
    }
}

int sophia_sm_slot_offset(struct sophia_sm_source_layout layout, size_t slot, uint64_t *offset)
{
    size_t extent;
    if (!offset || slot >= layout.slots || !sophia_sm_source_bytes(layout, &extent))
        return SOPHIA_SM_INVALID;
    *offset = slot * extent;
    return SOPHIA_SM_OK;
}

int sophia_sm_import_r10(int fd, struct sophia_sm_source_layout layout,
                         sophia_sm_source_reader **out)
{
    size_t len = sophia_sm_source_bytes(layout, NULL);
    int saved, status = SOPHIA_SM_INVALID;
    if (fd < 0)
        return SOPHIA_SM_INVALID;
    if (!out || !len || layout.role != SOPHIA_SM_SHELL_R10)
        goto refuse;
#if defined(__linux__)
    status = sophia_sm_storage_check_r10(fd, len);
    if (status == SOPHIA_SM_OK) {
        sophia_sm_source_reader *reader = malloc(sizeof(*reader));
        if (reader) {
            reader->storage = (struct sm_storage){NULL, len, len, fd};
            *out = reader;
            return SOPHIA_SM_OK;
        }
        status = SOPHIA_SM_SYSTEM;
    }
#else
    status = SOPHIA_SM_UNSUPPORTED;
#endif
refuse:
    saved = errno;
    close(fd);
    errno = saved;
    return status;
}

int sophia_sm_read_at(const sophia_sm_source_reader *reader, uint64_t offset,
                      void *dst, size_t bytes)
{
    int status;
    if (!reader || !dst || !bytes || bytes > SOPHIA_SM_MAX_READ_BYTES ||
        offset > reader->storage.length || bytes > reader->storage.length - offset)
        return SOPHIA_SM_INVALID;
    status = sophia_sm_storage_copy(&reader->storage, (size_t)offset, dst, bytes);
    return status == SOPHIA_SM_CHANGED ? SOPHIA_SM_SHORT_READ : status;
}

void sophia_sm_source_reader_free(sophia_sm_source_reader *reader)
{
    if (reader)
        sophia_sm_storage_close(&reader->storage);
    free(reader);
}
