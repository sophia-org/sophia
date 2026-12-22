/* An ordinary Xlib client for the disposable desktop. Build one case with
 * -DCASE=n. It logs event types, the receiving window's role and the fixed
 * test coordinates. It never logs keys or text. */
#include <X11/Xlib.h>
#include <stdio.h>

enum { TOP = 1, CHILD, PRESS_ONLY, GRAB, REARRANGE, REPLACE, LATE_CHILD };

int main(void) {
    const char *names[] = {[ButtonPress] = "press", [ButtonRelease] = "release", [MotionNotify] = "motion"};
    long buttons = ButtonPressMask | ButtonReleaseMask | Button1MotionMask;
    Display *d = XOpenDisplay(0);
    if (!d)
        return 2;
    int s = DefaultScreen(d);
    Window top = XCreateSimpleWindow(d, RootWindow(d, s), 0, 0, 300, 200, 0, 0, WhitePixel(d, s));
    Window child = XCreateSimpleWindow(d, top, 10, 12, 100, 80, 3, 0, WhitePixel(d, s));
    Window sibling = XCreateSimpleWindow(d, top, 150, 100, 40, 20, 0, 0, BlackPixel(d, s));
    int mapped = 0;
    if (CASE == LATE_CHILD)
        XSetWindowBackground(d, sibling, 0xbf348e);
    XSetForeground(d, DefaultGC(d, s), 0x257ab3);
    XSelectInput(d, top, ExposureMask | (CASE == TOP ? buttons : 0));
    XSelectInput(d, child, CASE == TOP ? 0 : CASE == PRESS_ONLY ? ButtonPressMask : buttons);
    if (CASE == GRAB)
        XGrabButton(d, Button3, ControlMask, top, False, ButtonPressMask, GrabModeAsync, GrabModeAsync, None, None);
    XStoreName(d, top, "x11 application");
    XMapWindow(d, child);
    XMapWindow(d, top);
    for (;;) {
        XEvent e;
        XNextEvent(d, &e);
        if (e.type == ButtonRelease && CASE == LATE_CHILD) {
            if (mapped) {
                XSetForeground(d, DefaultGC(d, s), 0x489e57);
                XFillRectangle(d, sibling, DefaultGC(d, s), 0, 0, 5, 5);
            } else {
                XMapWindow(d, sibling);
                mapped = 1;
            }
            XSync(d, False);
        }
        if (e.type == ButtonRelease && CASE == REPLACE) {
            XDestroyWindow(d, top);
            top = XCreateSimpleWindow(d, RootWindow(d, s), 0, 0, 300, 200, 0, 0, WhitePixel(d, s));
            XSelectInput(d, top, ExposureMask);
            XMapWindow(d, top);
        }
        if (e.type == Expose || (e.type == ButtonRelease && CASE == CHILD)) {
            if (e.type == ButtonRelease)
                XSetForeground(d, DefaultGC(d, s), 0x489e57);
            XFillRectangle(d, top, DefaultGC(d, s), 120, 5, 90, 60);
            /* Send an empty fill separately on the existing backing. */
            XSync(d, False);
            XFillRectangle(d, top, DefaultGC(d, s), 120, 5, 0, 60);
            XSync(d, False);
        }
        if (e.type == ButtonPress && CASE == REARRANGE) {
            XMapWindow(d, sibling);
            XSelectInput(d, sibling, buttons);
            XMoveWindow(d, child, 14, 17);
            XSync(d, False);
        }
        if ((e.type == ButtonPress || e.type == ButtonRelease) && e.xbutton.button == Button5)
            fprintf(stderr, "wheel %s button=5 state=%u\n", names[e.type], e.xbutton.state);
        if (e.type == ButtonPress || e.type == ButtonRelease || e.type == MotionNotify)
            fprintf(stderr, "x11_application %s window=%s x=%d y=%d\n", names[e.type],
                    e.xany.window == top ? "top" : "child",
                    e.type == MotionNotify ? e.xmotion.x : e.xbutton.x,
                    e.type == MotionNotify ? e.xmotion.y : e.xbutton.y);
    }
}
