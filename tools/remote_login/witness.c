/* Only the exact sequence, including the release owed on takeover, ends in
 * the final color. The reader and the virtual scanout sample it separately.
 * The process name carries the step while the lock hides the window. The
 * held key is not in the local password, so any leaked key is an error. */
#include <X11/Xlib.h>
#include <stdio.h>
#include <sys/prctl.h>

int main(void) {
    Display *d = XOpenDisplay(NULL);
    if (!d) return 1;
    Window w = XCreateSimpleWindow(d, DefaultRootWindow(d), 0, 0, 480, 280, 0, 0, 0);
    XSelectInput(d, w, ExposureMask | KeyPressMask | KeyReleaseMask |
                 ButtonPressMask | ButtonReleaseMask | PointerMotionMask);
    XMapWindow(d, w);
    const unsigned long colors[] = {0x6f12ce, 0x2360de, 0x179954, 0x9136c3, 0xe2a13f, 0xe01218};
    int step = 0;
    for (;;) {
        XEvent e;
        XNextEvent(d, &e);
        if (e.type == KeyPress || e.type == KeyRelease) {
            KeySym key = XLookupKeysym(&e.xkey, 0);
            /* The lock chord starts on the unlocked desktop. */
            if (key == XStringToKeysym("Super_L") || key == XStringToKeysym("Escape")) continue;
            step = key == XStringToKeysym("x") && step == (e.type == KeyPress ? 2 : 3)
                ? step + 1 : 5;
        } else if (e.type == ButtonPress || e.type == ButtonRelease) {
            step = e.xbutton.button == Button1 && step == (e.type == ButtonPress ? 0 : 1)
                ? step + 1 : 5;
        } else if (e.type != Expose) {
            continue;
        }
        XSetWindowBackground(d, w, colors[step]);
        XClearWindow(d, w);
        GC gc = DefaultGC(d, DefaultScreen(d));
        XSetForeground(d, gc, 0xe3e3e3);
        for (int i = 10; i < 260; i += 24) XFillRectangle(d, w, gc, 10, i, 140 + i, 4);
        XFlush(d);
        char name[16];
        snprintf(name, sizeof name, "witness-%d", step);
        prctl(PR_SET_NAME, name);
    }
}
