#include "../../examples/colour/colour.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

static void pixels(unsigned colour, const unsigned char expected[4])
{
    unsigned char buf[14] = {0};
    assert(paint(&colour, buf + 1, 12));
    assert(!buf[0] && !buf[13]);
    for (size_t i = 1; i < 13; i += 4)
        assert(!memcmp(buf + i, expected, 4));
}

int main(void)
{
    struct controls c = {0};
    struct sophia_app_record key = {.kind = SOPHIA_APP_INPUT, .input = SOPHIA_APP_KEY,
                                    .code = 57, .lease = 7, .down = 1};
    struct sophia_app_record button = {.kind = SOPHIA_APP_INPUT, .input = SOPHIA_APP_BUTTON,
                                       .code = 272, .lease = 9, .down = 1};
    struct sophia_app_record focus = {.kind = SOPHIA_APP_FOCUS, .lease = 7};
    struct sophia_app_record cancel = {.kind = SOPHIA_APP_CANCEL, .scope = 1, .lease = 7};
    struct sophia_app_record enter = {.kind = SOPHIA_APP_INPUT, .input = SOPHIA_APP_ENTER,
                                      .lease = 9};
    assert(input(&c, &key) == KEEP && input(&c, &button) == KEEP);
    assert(input(&c, &focus) == KEEP && input(&c, &enter) == KEEP);
    pixels(c.colour, (unsigned char[]){0x21, 0x48, 0xa5, 255});
    key.repeat = 1;
    assert(input(&c, &key) == KEEP);
    key.repeat = 0;
    assert(input(&c, &key) == REDRAW);
    pixels(c.colour, (unsigned char[]){0xce, 0x85, 0x17, 255});
    assert(input(&c, &cancel) == KEEP);
    key.code = 1;
    assert(input(&c, &key) == KEEP);
    assert(input(&c, &button) == REDRAW);
    pixels(c.colour, (unsigned char[]){0x91, 0xbf, 0x38, 255});
    cancel.lease = 9;
    cancel.scope = 2;
    assert(input(&c, &cancel) == KEEP && input(&c, &button) == KEEP);
    enter.lease = 11;
    assert(input(&c, &enter) == KEEP && input(&c, &button) == KEEP);
    enter.input = SOPHIA_APP_LEAVE;
    button.lease = 11;
    assert(input(&c, &enter) == KEEP && input(&c, &button) == KEEP);
    focus.lease = 13;
    assert(input(&c, &focus) == KEEP && input(&c, &key) == KEEP);
    key.lease = 13;
    assert(input(&c, &key) == CLOSE_WINDOW);
    focus.kind = SOPHIA_APP_UNFOCUS;
    assert(input(&c, &focus) == KEEP && input(&c, &key) == KEEP);
    puts("colour: BGRA, focus, pointer leases and cancellation passed");
    return 0;
}
