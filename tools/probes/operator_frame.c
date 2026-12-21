/* Paint a known patch after admission in a confined X11 test application. */
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <poll.h>
#include <stdio.h>
#include <string.h>

static Window open_window(Display *d, const char *name) {
    Window w = XCreateSimpleWindow(d, DefaultRootWindow(d), 0, 0, 240, 120, 0, 0, 0);
    XWMHints hints = {.flags = InputHint, .input = True};
    XSetWMHints(d, w, &hints);
    XStoreName(d, w, name);
    XSelectInput(d, w, FocusChangeMask | ExposureMask | StructureNotifyMask | KeyPressMask |
                 KeyReleaseMask | ButtonPressMask | ButtonReleaseMask | Button1MotionMask);
    XMapWindow(d, w);
    return w;
}

/* A scroll step is two X events. Keep coordinates and key content out of the log. */
static int x, y;

static int expected(XEvent *e, int step) {
    switch (step) {
    case 0:
    case 1: {
        char text[8];
        return e->type == (step ? KeyRelease : KeyPress) &&
               XLookupString(&e->xkey, text, sizeof text, NULL, NULL) == 1 && text[0] == 'a';
    }
    case 2:
        if (e->type != ButtonPress || e->xbutton.button != Button5 || e->xbutton.state)
            return 0;
        x = e->xbutton.x;
        y = e->xbutton.y;
        return x >= 0 && y >= 0;
    case 3:
        return e->type == ButtonRelease && e->xbutton.button == Button5 &&
               e->xbutton.state == Button5Mask && e->xbutton.x == x && e->xbutton.y == y;
    case 4:
        return e->type == ButtonPress && e->xbutton.button == Button1 &&
               !e->xbutton.state && e->xbutton.x == x && e->xbutton.y == y;
    case 5:
        return e->type == MotionNotify && e->xmotion.state == Button1Mask &&
               e->xmotion.x == x + 4 && e->xmotion.y == y + 1;
    case 6:
        return e->type == ButtonRelease && e->xbutton.button == Button1 &&
               e->xbutton.state == Button1Mask && e->xbutton.x == x + 4 && e->xbutton.y == y + 1;
    case 7: /* Cleanup after a stopped drag: no motion, release at the press. */
        return e->type == ButtonRelease && e->xbutton.button == Button1 &&
               e->xbutton.state == Button1Mask && e->xbutton.x == x && e->xbutton.y == y;
    default:
        return 0;
    }
}

int main(int argc, char **argv) {
    /* The runner names the expected stop, as for operator_window.c. */
    const char *name = argc > 0 ? strrchr(argv[0], '/') : NULL;
    int drag = name && !strcmp(name + 1, "windows-drag");
    int last = name && !strcmp(name + 1, "windows-input") ? 2 : drag ? 6 : 7;
    Display *d = XOpenDisplay(NULL);
    if (!d)
        return 1;
    Window a = open_window(d, "A"), b = None;
    GC gc = DefaultGC(d, DefaultScreen(d));
    struct pollfd fd = {.fd = ConnectionNumber(d), .events = POLLIN};
    int tick = 0, step = 0, painted = 0;
    Window focus = None;
    for (;;) {
        while (XPending(d)) {
            XEvent e;
            XNextEvent(d, &e);
            if (e.type == Expose || e.type == ConfigureNotify) {
                if (e.xany.window == b)
                    painted = 0;
                XSetForeground(d, gc, 0x32658f);
                XFillRectangle(d, e.xany.window, gc, 0, 0, 100, 100);
            }
            if (e.type == FocusIn) {
                focus = e.xfocus.window;
                fprintf(stderr, "\noperator_window %s\n", focus == a ? "A" : "B");
                if (b == None)
                    b = open_window(d, "B");
            } else if (e.type == FocusOut && e.xfocus.window == focus) {
                focus = None;
            } else if (e.type == KeyPress || e.type == KeyRelease || e.type == MotionNotify ||
                       e.type == ButtonPress || e.type == ButtonRelease) {
                if (e.xany.send_event || focus != b || e.xany.window != b || step >= last ||
                    !expected(&e, drag && step == 5 ? 7 : step)) {
                    fprintf(stderr, "\noperator_desktop_witness status=fail step=%d\n", step);
                    return 1;
                }
                if (++step == last)
                    fprintf(stderr, "\noperator_desktop_witness status=pass target=B%s\n",
                            drag ? " interrupted=drag" : "");
            }
        }
        if (b != None && !painted) {
            /* Keep composing during review. The image reader gets only a
             * composition made after the owner approved the frame stream. */
            /* A stopped drag never shows the second fill or the marks. */
            XSetForeground(d, gc, step == 7 ? 0x317cda : 0xad367c);
            XFillRectangle(d, b, gc, 0, 0, 2048, 2048);
            XSetForeground(d, gc, ++tick % 2 ? 0xffffff : 0);
            XFillRectangle(d, b, gc, 0, 0, 2, 2);
            if (step == 7) {
                /* Show where the press and release arrived, one pixel each. */
                XSetForeground(d, gc, 0xffe000);
                XFillRectangle(d, b, gc, x, y, 1, 1);
                XSetForeground(d, gc, 0x00e0ff);
                XFillRectangle(d, b, gc, x + 4, y + 1, 1, 1);
            }
            painted = step == last;
        }
        XFlush(d);
        if (poll(&fd, 1, 100) < 0)
            return 1;
    }
}
