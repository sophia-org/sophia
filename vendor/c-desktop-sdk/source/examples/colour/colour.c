#include "colour.h"
#include <string.h>

/* This window binds physical controls. It never interprets text. */
enum action input(struct controls *c, const struct sophia_app_record *r)
{
    if (r->kind == SOPHIA_APP_CLOSE_REQUESTED)
        return CLOSE_WINDOW;
    if (r->kind == SOPHIA_APP_FOCUS)
        c->keyboard = r->lease;
    if (r->kind == SOPHIA_APP_UNFOCUS ||
        (r->kind == SOPHIA_APP_CANCEL && r->scope == 1)) {
        if (c->keyboard == r->lease)
            c->keyboard = 0;
    }
    if (r->kind == SOPHIA_APP_CANCEL && r->scope == 2 && c->pointer == r->lease)
        c->pointer = 0;
    if (r->kind != SOPHIA_APP_INPUT || !r->lease)
        return KEEP;
    if (r->input == SOPHIA_APP_ENTER)
        c->pointer = r->lease;
    if (r->input == SOPHIA_APP_LEAVE && c->pointer == r->lease)
        c->pointer = 0;
    if (!r->down || r->repeat)
        return KEEP;
    if (r->input == SOPHIA_APP_KEY && c->keyboard == r->lease) {
        if (r->code == 1)
            return CLOSE_WINDOW;
        if (r->code != 57 && r->code != 14)
            return KEEP;
        c->colour = (c->colour + (r->code == 57 ? 1 : 2)) % 3;
        return REDRAW;
    }
    if (r->input == SOPHIA_APP_BUTTON && c->pointer == r->lease && r->code == 272) {
        c->colour = (c->colour + 1) % 3;
        return REDRAW;
    }
    return KEEP;
}

int paint(void *index, unsigned char *pixels, size_t bytes)
{
    static const unsigned char bgra[][4] = {
        {0x21, 0x48, 0xa5, 255}, {0xce, 0x85, 0x17, 255}, {0x91, 0xbf, 0x38, 255}
    };
    unsigned colour = *(const unsigned *)index;
    if (colour >= 3 || bytes % 4)
        return 0;
    for (size_t i = 0; i < bytes; i += 4)
        memcpy(pixels + i, bgra[colour], 4);
    return 1;
}
