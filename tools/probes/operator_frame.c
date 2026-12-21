/* Paint a known patch after admission in a confined X11 test application. */
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <poll.h>
#include <stdio.h>

static Window open_window(Display *d, const char *name) {
    Window w = XCreateSimpleWindow(d, DefaultRootWindow(d), 0, 0, 240, 120, 0, 0, 0);
    XWMHints hints = {.flags = InputHint, .input = True};
    XSetWMHints(d, w, &hints);
    XStoreName(d, w, name);
    XSelectInput(d, w, FocusChangeMask | ExposureMask | StructureNotifyMask);
    XMapWindow(d, w);
    return w;
}

int main(void) {
    Display *d = XOpenDisplay(NULL);
    if (!d)
        return 1;
    Window a = open_window(d, "A"), b = None;
    GC gc = DefaultGC(d, DefaultScreen(d));
    struct pollfd fd = {.fd = ConnectionNumber(d), .events = POLLIN};
    int tick = 0;
    for (;;) {
        while (XPending(d)) {
            XEvent e;
            XNextEvent(d, &e);
            if (e.type == Expose || e.type == ConfigureNotify) {
                XSetForeground(d, gc, 0x32658f);
                XFillRectangle(d, e.xany.window, gc, 0, 0, 100, 100);
            }
            if (e.type == FocusIn) {
                fprintf(stderr, "operator_window %s\n", e.xfocus.window == a ? "A" : "B");
                if (b == None)
                    b = open_window(d, "B");
            }
        }
        if (b != None) {
            /* Keep composing during review. The image reader gets only a
             * composition made after the owner approved the frame stream. */
            XSetForeground(d, gc, 0xad367c);
            XFillRectangle(d, b, gc, 0, 0, 2048, 2048);
            XSetForeground(d, gc, ++tick % 2 ? 0xffffff : 0);
            XFillRectangle(d, b, gc, 0, 0, 2, 2);
        }
        XFlush(d);
        if (poll(&fd, 1, 100) < 0)
            return 1;
    }
}
