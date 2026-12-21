/* One focusable window for the confined launch trial. It reports its first
 * focus and stays alive. It selects no input events and logs none. */
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <stdio.h>

int main(int argc, char **argv) {
    (void)argv;
    /* The launch grant carries no arguments. */
    if (argc != 1) {
        fprintf(stderr, "\noperator_launch_witness status=fail reason=arguments\n");
        return 1;
    }
    Display *d = XOpenDisplay(NULL);
    if (!d)
        return 1;
    Window w = XCreateSimpleWindow(d, DefaultRootWindow(d), 0, 0, 240, 120, 0, 0, 0);
    XWMHints hints = {.flags = InputHint, .input = True};
    int seen = 0;
    XSetWMHints(d, w, &hints);
    XStoreName(d, w, "C");
    XSelectInput(d, w, FocusChangeMask | ExposureMask | StructureNotifyMask);
    XMapWindow(d, w);
    for (;;) {
        XEvent e;
        XNextEvent(d, &e);
        if (e.type == Expose || e.type == ConfigureNotify) {
            XSetForeground(d, DefaultGC(d, DefaultScreen(d)), 0x8f6532);
            XFillRectangle(d, w, DefaultGC(d, DefaultScreen(d)), 0, 0, 2048, 2048);
        } else if (e.type == FocusIn && !seen) {
            seen = 1;
            fprintf(stderr, "\noperator_window C\n\noperator_launch_witness status=pass target=C\n");
        }
    }
}
