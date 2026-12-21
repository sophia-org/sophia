/* Window-driver witness for the disposable operator check. No input injection. */
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <X11/keysym.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

/* Ignore unheld motion during setup. */
#define INPUT_MASK \
    (KeyPressMask | KeyReleaseMask | ButtonPressMask | ButtonReleaseMask | Button1MotionMask)

static int failed;

/* Keep typed content and positions out of the log. */
static void fail(const char *reason) {
    if (!failed)
        fprintf(stderr, "operator_window_driver status=fail reason=%s\n", reason);
    failed = 1;
}

static Window open_window(Display *d, const char *name) {
    Window w = XCreateSimpleWindow(d, DefaultRootWindow(d), 0, 0, 240, 120, 0, 0, 0xffffff);
    XWMHints hints = {.flags = InputHint, .input = True};
    XSetWMHints(d, w, &hints);
    XStoreName(d, w, name);
    XSelectInput(d, w, FocusChangeMask | ExposureMask | StructureNotifyMask | INPUT_MASK);
    XMapWindow(d, w);
    return w;
}

/* evdev 30 is X keycode 38 (evdev + 8) and must type an unmodified "a". */
static int typed_a(XKeyEvent *k) {
    char text[8];
    KeySym sym = NoSymbol;
    return k->keycode == 38 && XLookupString(k, text, sizeof text, &sym, NULL) == 1 &&
           text[0] == 'a' && sym == XK_a;
}

int main(int argc, char **argv) {
    /* The runner names the expected stop. Each mode has its own pass line. */
    const char *name = argc > 0 ? strrchr(argv[0], '/') : NULL;
    name = name ? name + 1 : "";
    int stop_key = !strcmp(name, "windows-key"), stop_drag = !strcmp(name, "windows-drag");
    /* A stop before key up leaves only the cleanup release. A stop before the
     * drag skips the motion and releases at the press, never at -1,0. */
    int last = stop_key ? 2 : 5, up_x = stop_drag ? 12 : -1, up_y = stop_drag ? 34 : 0;
    Display *d = XOpenDisplay(NULL);
    if (!d) {
        fail("display");
        return 1;
    }
    Window a = open_window(d, "A"), b = None, focus = None;
    /* 0 key down, 1 key up, 2 button down, 3 drag, 4 button up, 5 done */
    int step = 0, root_dx = 0, root_dy = 0;
    for (;;) {
        XEvent e;
        XNextEvent(d, &e);
        if (e.type == Expose || e.type == ConfigureNotify) {
            XFillRectangle(d, e.xany.window, DefaultGC(d, DefaultScreen(d)), 0, 0, 100, 100);
            continue;
        }
        if (e.type != FocusIn && e.type != FocusOut && e.type != KeyPress &&
            e.type != KeyRelease && e.type != ButtonPress && e.type != ButtonRelease &&
            e.type != MotionNotify)
            continue;
        if (e.xany.send_event) {
            fail("send_event");
            continue;
        }
        if (e.type == FocusIn) {
            focus = e.xfocus.window;
            /* Session can write a diagnostic and its newline separately. */
            fprintf(stderr, "\noperator_window %s\n", focus == a ? "A" : "B");
            if (b == None)
                b = open_window(d, "B");
            continue;
        }
        if (e.type == FocusOut) {
            if (e.xfocus.window == focus)
                focus = None;
            continue;
        }
        if (e.xany.window != b) {
            fail("window_a_event");
            continue;
        }
        if (focus != b) {
            fail("unfocused_event");
            continue;
        }
        int ok = 0;
        switch (step) {
        case 0:
            ok = e.type == KeyPress && typed_a(&e.xkey);
            break;
        case 1:
            ok = e.type == KeyRelease && typed_a(&e.xkey);
            break;
        case 2:
            ok = e.type == ButtonPress && e.xbutton.button == Button1 &&
                 !(e.xbutton.state & Button1Mask) && e.xbutton.x == 12 && e.xbutton.y == 34;
            root_dx = e.xbutton.x_root - e.xbutton.x;
            root_dy = e.xbutton.y_root - e.xbutton.y;
            break;
        case 3:
            /* The drag must stay with the press even outside the window. */
            ok = e.type == MotionNotify && (e.xmotion.state & Button1Mask) &&
                 e.xmotion.x == -1 && e.xmotion.y == 0 &&
                 e.xmotion.x_root - e.xmotion.x == root_dx &&
                 e.xmotion.y_root - e.xmotion.y == root_dy;
            if (ok)
                XDrawLine(d, b, DefaultGC(d, DefaultScreen(d)), 12, 34, e.xmotion.x, e.xmotion.y);
            break;
        case 4:
            ok = e.type == ButtonRelease && e.xbutton.button == Button1 &&
                 (e.xbutton.state & Button1Mask) && e.xbutton.x == up_x && e.xbutton.y == up_y &&
                 e.xbutton.x_root - e.xbutton.x == root_dx &&
                 e.xbutton.y_root - e.xbutton.y == root_dy;
            break;
        }
        if (!ok) {
            static const char *const reason[] = {"key_press",    "key_release", "button_press",
                                                 "drag_motion",  "button_release", "extra_event"};
            fail(reason[step]);
            continue;
        }
        if (stop_drag && step == 2)
            step++; /* Skip motion. The only permitted next event is release. */
        if (++step == last && !failed) {
            XSync(d, False);
            /* Keep the target alive until the driver has read its last result. */
            sleep(1);
            XSync(d, False);
            if (!XPending(d)) {
                fprintf(stderr, "\noperator_window_driver status=pass%s\n",
                        stop_key ? " revoked=key" : stop_drag ? " revoked=drag" : "");
                XCloseDisplay(d);
                return 0;
            }
            fail("unexpected_queue");
        } else if (step >= last) {
            /* Step 5 has no case and reports extra_event. */
            step = 5;
        }
    }
}
