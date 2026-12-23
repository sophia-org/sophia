/* Window-driver witness for the disposable operator check. No input injection. */
#define _POSIX_C_SOURCE 200809L /* clock_gettime */
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <X11/keysym.h>
#include <openssl/sha.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

/* Ignore unheld motion during setup. */
#define INPUT_MASK \
    (KeyPressMask | KeyReleaseMask | ButtonPressMask | ButtonReleaseMask | Button1MotionMask)

static int failed;
static const char *witness = "operator_window_driver";

/* Keep typed content and positions out of the log. */
static void fail(const char *reason) {
    if (!failed)
        fprintf(stderr, "%s status=fail reason=%s\n", witness, reason);
    failed = 1;
}

/* An application driven over 9P holds no XTEST admission. Session tells such
 * a client the extension is absent, by name and in the list. */
static int xtest_absent(Display *d) {
    int opcode, event, error, count = 0, listed = 0;
    if (XQueryExtension(d, "XTEST", &opcode, &event, &error))
        return 0;
    char **names = XListExtensions(d, &count);
    if (!names)
        return 0;
    for (int i = 0; i < count; i++)
        listed |= !strcmp(names[i], "XTEST");
    XFreeExtensionList(names);
    return count > 0 && !listed;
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

/* evdev 30, 31 and 32 are X keycodes 38, 39 and 40 (evdev + 8). Each must
 * type its unmodified US letter. The text is what the editor appends. */
static int typed(XKeyEvent *k, int index, char *text, int size) {
    static const KeySym letter[] = {XK_a, XK_s, XK_d};
    KeySym sym = NoSymbol;
    return k->keycode == 38u + (unsigned)index && XLookupString(k, text, size, &sym, NULL) == 1 &&
           text[0] == "asd"[index] && sym == letter[index];
}

/* The editor's whole application state. Nothing here is logged. */
static struct {
    char text[8];
    int length, keys, button, toggled, clicks, drags;
    int press_x, press_y, last_x, last_y, moved_x, moved_y;
} editor;

/* Apply one delivered event as a small editor would. */
static void edit(XEvent *e, const char *text) {
    if (e->type == KeyPress) {
        editor.keys++;
        for (; *text; text++) {
            if (editor.length == (int)sizeof editor.text) {
                fail("editor_full");
                return;
            }
            editor.text[editor.length++] = *text;
        }
    } else if (e->type == KeyRelease) {
        editor.keys--;
    } else if (e->type == ButtonPress) {
        editor.button = 1;
        editor.press_x = editor.last_x = e->xbutton.x;
        editor.press_y = editor.last_y = e->xbutton.y;
    } else {
        int x = e->type == MotionNotify ? e->xmotion.x : e->xbutton.x;
        int y = e->type == MotionNotify ? e->xmotion.y : e->xbutton.y;
        editor.moved_x += x - editor.last_x;
        editor.moved_y += y - editor.last_y;
        editor.last_x = x;
        editor.last_y = y;
        if (e->type == ButtonRelease) {
            editor.button = 0;
            /* A click toggles only when released where it was pressed. */
            if (x == editor.press_x && y == editor.press_y) {
                editor.toggled = !editor.toggled;
                editor.clicks++;
            } else {
                editor.drags++;
            }
        }
    }
}

static int edited(void) {
    return editor.length == 3 && !memcmp(editor.text, "asd", 3) && editor.toggled == 1 &&
           editor.clicks == 1 && editor.drags == 1 && editor.moved_x == -13 &&
           editor.moved_y == -34 && editor.keys == 0 && editor.button == 0;
}

/* One complete request, in any order the launcher permits. The event must be
 * a well-formed step of a key press, click or drag. Text is what X mapped. */
static int request_step(const XEvent *e, const char *text) {
    static unsigned keycode;
    static int root_dx, root_dy;
    switch (e->type) {
    case KeyPress:
        keycode = e->xkey.keycode;
        return !editor.keys && !editor.button && !e->xkey.state && strlen(text) == 1;
    case KeyRelease:
        return editor.keys == 1 && e->xkey.keycode == keycode;
    case ButtonPress:
        root_dx = e->xbutton.x_root - e->xbutton.x;
        root_dy = e->xbutton.y_root - e->xbutton.y;
        return !editor.keys && !editor.button && e->xbutton.button == Button1 &&
               !e->xbutton.state;
    case MotionNotify:
        return editor.button && (e->xmotion.state & Button1Mask) &&
               e->xmotion.x_root - e->xmotion.x == root_dx &&
               e->xmotion.y_root - e->xmotion.y == root_dy;
    case ButtonRelease:
        return editor.button && e->xbutton.button == Button1 &&
               (e->xbutton.state & Button1Mask) &&
               e->xbutton.x_root - e->xbutton.x == root_dx &&
               e->xbutton.y_root - e->xbutton.y == root_dy;
    }
    return 0;
}

/* The launcher predicts the final state and supplies only its digest. */
static int requested_state(const char *expected) {
    uint8_t state[sizeof editor.text + 16];
    size_t size = (size_t)editor.length;
    const uint32_t numbers[] = {(uint32_t)editor.clicks, (uint32_t)editor.drags,
                                (uint32_t)editor.moved_x, (uint32_t)editor.moved_y};
    uint8_t digest[SHA256_DIGEST_LENGTH];
    char actual[2 * sizeof digest + 1];
    memcpy(state, editor.text, size);
    for (size_t i = 0; i < 16; i++)
        state[size++] = (uint8_t)(numbers[i / 4] >> i % 4 * 8);
    if (!SHA256(state, size, digest))
        return 0;
    for (size_t i = 0; i < sizeof digest; i++)
        snprintf(actual + i * 2, 3, "%02x", digest[i]);
    return !editor.keys && !editor.button && !strcmp(actual, expected);
}

/* One step of a held input. 0 key down, 1 key up, 2 button down, 3 the cleanup
 * release at the press, 4 and 5 a different key pair under a later grant. */
static int hold_step(int step, const XEvent *e, const char *text) {
    static int root_dx, root_dy;
    int button = step == 2 || step == 3;
    if (!button)
        return e->type == (step % 4 ? KeyRelease : KeyPress) &&
               e->xkey.keycode == (step < 4 ? 38u : 39u) && text[0] == (step < 4 ? 'a' : 's') &&
               !text[1];
    int dx = e->xbutton.x_root - e->xbutton.x, dy = e->xbutton.y_root - e->xbutton.y;
    if (e->type != (step == 2 ? ButtonPress : ButtonRelease) || e->xbutton.button != Button1 ||
        !(e->xbutton.state & Button1Mask) != (step == 2) || e->xbutton.x != 12 ||
        e->xbutton.y != 34 || (step == 3 && (dx != root_dx || dy != root_dy)))
        return 0;
    root_dx = dx;
    root_dy = dy;
    return 1;
}

static long elapsed_ms(const struct timespec *since) {
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (now.tv_sec - since->tv_sec) * 1000 + (now.tv_nsec - since->tv_nsec) / 1000000;
}

/* Report each stage without its content. Session ends this application. A quiet
 * line needs a full second without input after the last expected release.
 * Never returns. */
static void hold(Display *d, int drag) {
    witness = "operator_hold_witness";
    Window a = open_window(d, "A"), b = None, focus = None;
    struct timespec released;
    int step = 0, waiting = 0;
    for (;;) {
        if (waiting && !XPending(d)) {
            struct pollfd fd = {.fd = ConnectionNumber(d), .events = POLLIN};
            long left = 1000 - elapsed_ms(&released);
            if (left <= 0) {
                waiting = 0;
                if (!failed)
                    fprintf(stderr, "\n%s quiet\n", witness);
            } else {
                poll(&fd, 1, (int)left);
            }
            continue;
        }
        XEvent e;
        XNextEvent(d, &e);
        if (e.type == Expose || e.type == ConfigureNotify) {
            XFillRectangle(d, e.xany.window, DefaultGC(d, DefaultScreen(d)), 0, 0, 100, 100);
        } else if (e.type == FocusIn && !e.xany.send_event) {
            focus = e.xfocus.window;
            fprintf(stderr, "\noperator_window %s\n", focus == a ? "A" : "B");
            if (b == None)
                b = open_window(d, "B");
        } else if (e.type == FocusOut) {
            if (e.xfocus.window == focus)
                focus = None;
        } else if (e.type == KeyPress || e.type == KeyRelease || e.type == ButtonPress ||
                   e.type == ButtonRelease || e.type == MotionNotify) {
            char text[8] = "";
            int cleanup = step == (drag ? 3 : 1);
            if (e.type == KeyPress || e.type == KeyRelease)
                XLookupString(&e.xkey, text, sizeof text - 1, NULL, NULL);
            /* A lock can take focus before it releases what was held. */
            if (e.xany.send_event || e.xany.window != b || (focus != b && !cleanup)) {
                fail("wrong_target");
            } else if (waiting) {
                fail("input_before_quiet");
            } else if (step > 5 || !hold_step(step, &e, text)) {
                fail(step > 5 ? "extra_event" : "hold_step");
            } else {
                if (step == 0) {
                    if (!xtest_absent(d))
                        fail("xtest_discovery");
                    else
                        fprintf(stderr, "\noperator_xtest status=absent\n");
                }
                if (step == (drag ? 2 : 0) || cleanup || step == 5)
                    fprintf(stderr, "\n%s %s\n", witness,
                            cleanup ? "released" : step == 5 ? "next" : "pressed");
                if (cleanup || step == 5) {
                    waiting = 1;
                    clock_gettime(CLOCK_MONOTONIC, &released);
                }
                step = cleanup ? 4 : step + 1;
            }
        }
    }
}

int main(int argc, char **argv) {
    /* The runner names the expected stop. Each mode has its own pass line. */
    const char *name = argc > 0 ? strrchr(argv[0], '/') : NULL;
    name = name ? name + 1 : "";
    int stop_key = !strcmp(name, "windows-key"), stop_drag = !strcmp(name, "windows-drag");
    /* Private fixture: three keys, a click, then the drag. Eleven events. */
    int editing = !strcmp(name, "windows-edit");
    static const signed char edit_phase[] = {0, 1, 0, 1, 0, 1, 2, 4, 2, 3, 4, 5};
    if (editing)
        witness = "operator_edit_witness";
    /* A stop before key up leaves only the cleanup release. A stop before the
     * drag skips the motion and releases at the press, never at -1,0. */
    int last = editing ? 11 : stop_key ? 2 : 5;
    /* A bridge request supplies its event count and final-state digest. */
    int requested = argc == 3 && !strcmp(name, "windows");
    if (requested) {
        char *end;
        long count = strtol(argv[1], &end, 10);
        if (*end || count < 1 || count > 16 || strlen(argv[2]) != 64) {
            fail("request");
            return 1;
        }
        last = (int)count;
    } else if (argc != 1) {
        fail("arguments");
        return 1;
    }
    int up_x = stop_drag ? 12 : -1, up_y = stop_drag ? 34 : 0;
    Display *d = XOpenDisplay(NULL);
    if (!d) {
        fail("display");
        return 1;
    }
    if (!strncmp(name, "windows-hold-", 13))
        hold(d, !strcmp(name + 13, "drag"));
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
        /* The edit fixture repeats the same checks in its own order. */
        int ok = 0, phase = requested ? (step < last ? 6 : 5) : editing ? edit_phase[step] : step;
        int key = editing ? step / 2 : 0;
        char text[8] = "";
        if (editing && step == 7) /* The click ends where it began. */
            up_x = 12, up_y = 34;
        else if (editing)
            up_x = -1, up_y = 0;
        switch (phase) {
        case 0:
            ok = e.type == KeyPress && typed(&e.xkey, key, text, sizeof text - 1);
            break;
        case 1:
            ok = e.type == KeyRelease && typed(&e.xkey, key, text, sizeof text - 1);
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
        case 6:
            if (e.type == KeyPress)
                XLookupString(&e.xkey, text, sizeof text - 1, NULL, NULL);
            ok = request_step(&e, text);
            break;
        }
        if (!ok) {
            static const char *const reason[] = {"key_press",    "key_release", "button_press",
                                                 "drag_motion",  "button_release", "extra_event",
                                                 "request_step"};
            fail(reason[phase]);
            continue;
        }
        /* Check the application's own connection after its first key press. */
        if (step == 0) {
            if (!xtest_absent(d)) {
                fail("xtest_discovery");
                return 1;
            }
            fprintf(stderr, "\noperator_xtest status=absent\n");
        }
        if (editing || requested)
            edit(&e, text);
        if (stop_drag && step == 2)
            step++; /* Skip motion. The only permitted next event is release. */
        if (++step == last && !failed) {
            XSync(d, False);
            /* Keep the target alive until the driver has read its last result. */
            sleep(1);
            XSync(d, False);
            if (editing && !XPending(d) && edited()) {
                /* One write, so no other writer can split the line. */
                static const char pass[] = "\noperator_edit_witness status=pass target=B source=keys"
                                           " length=3 clicks=1 drags=1\n";
                XCloseDisplay(d);
                return write(2, pass, sizeof pass - 1) != (ssize_t)(sizeof pass - 1);
            }
            if (editing) {
                fail(XPending(d) ? "unexpected_queue" : "final_state");
                continue;
            }
            if (requested && !requested_state(argv[2])) {
                fail("editor_state");
                continue;
            }
            if (!XPending(d)) {
                fprintf(stderr, "\noperator_window_driver status=pass%s\n",
                        stop_key ? " revoked=key" : stop_drag ? " revoked=drag" : "");
                XCloseDisplay(d);
                return 0;
            }
            fail("unexpected_queue");
        } else if (step >= last) {
            /* These steps have no case and report extra_event. */
            step = requested ? last : editing ? 11 : 5;
        }
    }
}
