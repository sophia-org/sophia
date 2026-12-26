#include "storage.h"
#include <stdlib.h>
#include <unistd.h>

struct sophia_sm_writer { struct sm_storage storage; };
struct sophia_sm_frozen { struct sm_storage storage; };

struct sophia_sm_caps sophia_sm_capabilities(void)
{
#if defined(__linux__)
    return (struct sophia_sm_caps){1, 1, 1, 0};
#elif defined(__APPLE__)
    return (struct sophia_sm_caps){1, 0, 1, 0};
#else
    return (struct sophia_sm_caps){0, 0, 0, 0};
#endif
}

int sophia_sm_new(size_t bytes, sophia_sm_writer **out)
{
    sophia_sm_writer *writer;
    int status;
    if (!out || !bytes || bytes > SOPHIA_SM_MAX_BYTES)
        return SOPHIA_SM_INVALID;
    writer = malloc(sizeof(*writer));
    if (!writer)
        return SOPHIA_SM_SYSTEM;
    status = sophia_sm_storage_new(&writer->storage, bytes, 0);
    if (status)
        free(writer);
    else
        *out = writer;
    return status;
}

unsigned char *sophia_sm_write(sophia_sm_writer *writer)
{
    return writer ? writer->storage.addr : NULL;
}

void sophia_sm_writer_free(sophia_sm_writer *writer)
{
    if (writer)
        sophia_sm_storage_close(&writer->storage);
    free(writer);
}

int sophia_sm_freeze(sophia_sm_writer *writer, sophia_sm_frozen **out)
{
    sophia_sm_frozen *frozen;
    int status;
    if (!writer || !out) {
        sophia_sm_writer_free(writer);
        return SOPHIA_SM_INVALID;
    }
    frozen = malloc(sizeof(*frozen));
    status = frozen ? sophia_sm_storage_view(&writer->storage, &frozen->storage, 1)
                    : SOPHIA_SM_SYSTEM;
    sophia_sm_writer_free(writer);
    if (status)
        free(frozen);
    else
        *out = frozen;
    return status;
}

int sophia_sm_try_transfer(sophia_sm_writer *writer)
{
    return writer ? SOPHIA_SM_UNSUPPORTED : SOPHIA_SM_INVALID;
}

const unsigned char *sophia_sm_read(const sophia_sm_frozen *region, size_t *bytes)
{
    if (!region || !bytes)
        return NULL;
    *bytes = region->storage.length;
    return region->storage.addr;
}

void sophia_sm_frozen_free(sophia_sm_frozen *region)
{
    if (region)
        sophia_sm_storage_close(&region->storage);
    free(region);
}

#ifdef __linux__
int sophia_sm_frozen_fd(const sophia_sm_frozen *region)
{
    return region ? region->storage.fd : -1;
}

int sophia_sm_import(int fd, size_t bytes, sophia_sm_frozen **out)
{
    int status;
    sophia_sm_frozen *frozen;
    if (!out || !bytes || bytes > SOPHIA_SM_MAX_BYTES) {
        close(fd);
        return SOPHIA_SM_INVALID;
    }
    frozen = malloc(sizeof(*frozen));
    if (!frozen) {
        close(fd);
        return SOPHIA_SM_SYSTEM;
    }
    status = sophia_sm_storage_import(fd, bytes, 1, &frozen->storage);
    if (status)
        free(frozen);
    else
        *out = frozen;
    return status;
}
#endif
