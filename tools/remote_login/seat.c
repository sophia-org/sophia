/* One window. Reject duplicate releases and motion during a drag. */
#include <X11/Xlib.h>
#include <X11/keysym.h>
#include <sys/prctl.h>
#include <string.h>
int main(void) {
    Display *d = XOpenDisplay(NULL);
    if (!d) return 1;
    Window w = XCreateSimpleWindow(d, DefaultRootWindow(d), 0, 0, 480, 280, 0, 0, 0);
    XSelectInput(d, w, ExposureMask | KeyPressMask | KeyReleaseMask |
                 ButtonPressMask | ButtonReleaseMask | Button1MotionMask);
    XMapWindow(d, w);
    unsigned step = 0;
    const unsigned long colors[] = {0x6f12ce, 0x2360de, 0xe2a13f, 0x9136c3, 0xe2a13f, 0xe01218};
    const char *names[] = {"waiting", "key-held", "key-up", "drag-held", "drag-up", "invalid"};
    for (;;) {
        XEvent ev;
        XNextEvent(d, &ev);
        if (ev.type == KeyPress || ev.type == KeyRelease) {
            step = XLookupKeysym(&ev.xkey, 0) == XK_a && step == (unsigned)(ev.type == KeyRelease)
                ? step + 1 : 5;
        } else if (ev.type == ButtonPress || ev.type == ButtonRelease) {
            step = ev.xbutton.button == Button1 && ev.xbutton.x == 12 && ev.xbutton.y == 34 &&
                   step == (ev.type == ButtonPress ? 2u : 3u) ? step + 1 : 5;
        } else if (ev.type == MotionNotify) {
            step = 5;
        } else if (ev.type != Expose) continue;
        XSetWindowBackground(d, w, colors[step]);
        XClearWindow(d, w);
        XFlush(d);
        prctl(PR_SET_NAME, names[step]);
    }
}
