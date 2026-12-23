/* Only the exact sequence, including the release owed on takeover, ends in
 * the final color. The reader and the virtual scanout sample it separately. */
#include <X11/Xlib.h>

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
            if (e.xkey.keycode != XKeysymToKeycode(d, XStringToKeysym("a"))) continue;
            step = step == (e.type == KeyPress ? 2 : 3) ? step + 1 : 5;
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
    }
}
