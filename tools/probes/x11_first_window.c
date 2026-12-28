/* The smallest X11 application: one window of one solid colour. A key or a
 * button changes the colour, a resize repaints it, a close request ends it.
 * Core requests only, through xcb. DISPLAY names the server.
 *
 * -DNO_CLOSE builds one that does not offer to be asked to close.
 * -DIGNORE_INPUT and -DIGNORE_RESIZE build the broken applications that the
 * test in crates/sophia-x-authority/tests/first_window.rs must reject. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <xcb/xcb.h>

static uint32_t intern(xcb_connection_t *c, const char *name) {
    xcb_intern_atom_reply_t *r = xcb_intern_atom_reply(c, xcb_intern_atom(c, 0, strlen(name), name), NULL);
    uint32_t atom = r ? r->atom : XCB_ATOM_NONE;
    free(r);
    return atom;
}

int main(void) {
    const uint32_t colours[] = {0x257ab3, 0xbf348e};
    int shown = 0, open = 1;
    xcb_connection_t *c = xcb_connect(NULL, NULL);
    if (xcb_connection_has_error(c)) {
        fputs("x11_first_window: cannot connect to the X server\n", stderr);
        return 2;
    }
    xcb_screen_t *screen = xcb_setup_roots_iterator(xcb_get_setup(c)).data;
    uint32_t protocols = intern(c, "WM_PROTOCOLS"), close = intern(c, "WM_DELETE_WINDOW");
    uint32_t events = XCB_EVENT_MASK_EXPOSURE | XCB_EVENT_MASK_KEY_PRESS | XCB_EVENT_MASK_BUTTON_PRESS |
                      XCB_EVENT_MASK_STRUCTURE_NOTIFY;
    uint16_t width = 200, height = 120;
    xcb_window_t window = xcb_generate_id(c);
    xcb_gcontext_t gc = xcb_generate_id(c);
    xcb_create_window(c, XCB_COPY_FROM_PARENT, window, screen->root, 0, 0, width, height, 0,
                      XCB_WINDOW_CLASS_INPUT_OUTPUT, screen->root_visual, XCB_CW_EVENT_MASK, &events);
    xcb_create_gc(c, gc, window, XCB_GC_FOREGROUND, &colours[shown]);
    xcb_change_property(c, XCB_PROP_MODE_REPLACE, window, XCB_ATOM_WM_NAME, XCB_ATOM_STRING, 8, 12, "first window");
#ifndef NO_CLOSE
    xcb_change_property(c, XCB_PROP_MODE_REPLACE, window, protocols, XCB_ATOM_ATOM, 32, 1, &close);
#else
    (void)protocols;
#endif
    xcb_map_window(c, window);
    xcb_flush(c);
    while (open) {
        xcb_generic_event_t *e = xcb_wait_for_event(c);
        if (!e) {
            fputs("x11_first_window: the X server closed the connection\n", stderr);
            return 1;
        }
        int paint = 0;
        switch (e->response_type & 0x7f) {
        case 0: {
            xcb_generic_error_t *error = (xcb_generic_error_t *)e;
            fprintf(stderr, "x11_first_window: request %u failed with error %u\n", error->major_code, error->error_code);
            return 1;
        }
        case XCB_EXPOSE:
            paint = 1;
            break;
        case XCB_KEY_PRESS:
        case XCB_BUTTON_PRESS:
#ifndef IGNORE_INPUT
            shown = !shown;
            xcb_change_gc(c, gc, XCB_GC_FOREGROUND, &colours[shown]);
            paint = 1;
#endif
            break;
        case XCB_CONFIGURE_NOTIFY: {
#ifndef IGNORE_RESIZE
            xcb_configure_notify_event_t *size = (xcb_configure_notify_event_t *)e;
            paint = size->width != width || size->height != height;
            width = size->width;
            height = size->height;
#endif
            break;
        }
        case XCB_CLIENT_MESSAGE:
            open = ((xcb_client_message_event_t *)e)->data.data32[0] != close;
            break;
        }
        if (paint) {
            xcb_rectangle_t all = {0, 0, width, height};
            xcb_poly_fill_rectangle(c, window, gc, 1, &all);
            xcb_flush(c);
        }
        free(e);
    }
    xcb_destroy_window(c, window);
    xcb_disconnect(c);
    puts("x11_first_window: closed");
    return 0;
}
