/* Focus witness for the disposable operator check. No input injection. */
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <stdio.h>

static Window open_window(Display *d, const char *name) {
    Window w = XCreateSimpleWindow(d, DefaultRootWindow(d), 0, 0, 240, 120, 0, 0, 0xffffff);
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
    for (;;) {
        XEvent e;
        XNextEvent(d, &e);
        if (e.type == Expose || e.type == ConfigureNotify) {
            XFillRectangle(d, e.xany.window, DefaultGC(d, DefaultScreen(d)), 0, 0, 100, 100);
        }
        if (e.type != FocusIn)
            continue;
        fprintf(stderr, "operator_window %s\n", e.xfocus.window == a ? "A" : "B");
        if (b == None)
            b = open_window(d, "B");
    }
}
