#include "../st1/source.h"
static uint8_t *pull_source(int fd)
{
    return pull_map(fd, ST1_BYTES);
}
