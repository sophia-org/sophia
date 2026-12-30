#ifndef SOPHIA_APP_PIXEL_H
#define SOPHIA_APP_PIXEL_H
#include "sophia_application_client.h"
#include "../shared_memory/pixel.h"

static inline uint32_t app_pixel_bytes(enum sophia_app_file file)
{
    switch (file) {
    case SOPHIA_APP_PIXEL_CHANNEL:
        return 160;
    case SOPHIA_APP_PIXEL_RING:
        return 120;
#ifdef SOPHIA_APPLICATION_PULL
    case SOPHIA_APP_PULL:
        return 128;
#endif
    case SOPHIA_APP_FRAMES:
        return 80;
    default:
        return 0;
    }
}

#endif
