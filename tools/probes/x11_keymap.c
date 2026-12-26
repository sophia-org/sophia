/* What an X client makes of the server's keyboard, read with libX11 and with
 * xkbcommon's x11 module, never with Sophia's own code. DISPLAY names the server.
 *
 *   x11_keymap watch   opens a window and prints one line for each key press
 *                      and each XKB StateNotify, until it is killed
 *
 * Driven by crates/sophia-x-authority/tests/keymap_reader.rs. */
#include <X11/XKBlib.h>
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <stdio.h>
#include <string.h>

static int watch(Display *d) {
    int opcode, event_base, error_base, major = XkbMajorVersion, minor = XkbMinorVersion;
    if (!XkbQueryExtension(d, &opcode, &event_base, &error_base, &major, &minor))
        return 3;
    Window w = XCreateSimpleWindow(d, DefaultRootWindow(d), 0, 0, 200, 120, 0, 0, 0x257ab3);
    XSelectInput(d, w, KeyPressMask | ExposureMask);
    XkbSelectEventDetails(d, XkbUseCoreKbd, XkbStateNotify, XkbAllStateComponentsMask, XkbAllStateComponentsMask);
    XMapWindow(d, w);
    for (;;) {
        XEvent e;
        XNextEvent(d, &e);
        if (e.type == Expose) {
            XClearWindow(d, w);
            XFlush(d);
        } else if (e.type == KeyPress) {
            printf("press key=%u state=%x\n", e.xkey.keycode, e.xkey.state);
        } else if (e.type == event_base) {
            XkbStateNotifyEvent *s = &((XkbEvent *)&e)->state;
            printf("notify changed=%x mods=%x group=%d base_group=%d latched_group=%d locked_group=%d "
                   "buttons=%x key=%u event=%d\n",
                   s->changed, s->mods, s->group, s->base_group, s->latched_group, s->locked_group,
                   s->ptr_buttons, s->keycode, s->event_type);
        }
        fflush(stdout);
    }
}

int main(int argc, char **argv) {
    Display *d = XOpenDisplay(NULL);
    if (!d) {
        fputs("x11_keymap: cannot connect to the X server\n", stderr);
        return 2;
    }
    if (argc == 2 && !strcmp(argv[1], "watch"))
        return watch(d);
    fputs("usage: x11_keymap watch\n", stderr);
    return 2;
}
