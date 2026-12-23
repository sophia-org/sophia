/* Only the exact sequence, including the release owed on takeover, ends in
 * the final color. The reader and the virtual scanout sample it separately.
 * The process name carries the step while the lock hides the window. The
 * held key is not in the local password, so any leaked key is an error. */
#include <X11/Xlib.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <sys/prctl.h>
#include <sys/signalfd.h>
#include <unistd.h>

int main(void) {
    Display *d = XOpenDisplay(NULL);
    if (!d) return 1;
    Window w = XCreateSimpleWindow(d, DefaultRootWindow(d), 0, 0, 480, 280, 0, 0, 0);
    XSelectInput(d, w, ExposureMask | KeyPressMask | KeyReleaseMask |
                 ButtonPressMask | ButtonReleaseMask | PointerMotionMask);
    XMapWindow(d, w);
    const unsigned long colors[] = {0x6f12ce, 0x2360de, 0x179954, 0x9136c3, 0xe2a13f, 0xe01218};
    /* The diskless guest can change the picture with no desktop input. */
    sigset_t signals;
    sigemptyset(&signals);
    for (int i = 0; i < 5; i++) sigaddset(&signals, SIGRTMIN + i);
    if (sigprocmask(SIG_BLOCK, &signals, NULL)) return 1;
    int fd = signalfd(-1, &signals, SFD_CLOEXEC);
    if (fd < 0) return 1;
    int step = 0, drag = 0, x = 0, y = 0;
    for (;;) {
        XEvent e = {0};
        if (!XPending(d)) {
            struct pollfd fds[] = {{ConnectionNumber(d), POLLIN, 0}, {fd, POLLIN, 0}};
            if (poll(fds, 2, -1) <= 0) return 1;
            if (fds[1].revents & POLLIN) {
                struct signalfd_siginfo signal;
                if (read(fd, &signal, sizeof signal) != sizeof signal) return 1;
                if (step != 5) step = (int)signal.ssi_signo - SIGRTMIN;
                e.type = Expose;
            }
        }
        if (!e.type) XNextEvent(d, &e);
        if (e.type == KeyPress || e.type == KeyRelease) {
            KeySym key = XLookupKeysym(&e.xkey, 0);
            /* The lock chord starts on the unlocked desktop. */
            if (key == XStringToKeysym("Super_L") || key == XStringToKeysym("Escape")) continue;
            step = !drag && key == XStringToKeysym("x") && step == (e.type == KeyPress ? 2 : 3)
                ? step + 1 : 5;
        } else if (e.type == ButtonPress && step == 0 && e.xbutton.button == Button1) {
            x = e.xbutton.x;
            y = e.xbutton.y;
            step = 1;
        } else if (e.type == MotionNotify && (e.xmotion.state & Button1Mask)) {
            step = (step == 1 || (drag && step == 2)) &&
                   e.xmotion.x == x + 4 * step && e.xmotion.y == y + step ? step + 1 : 5;
            drag = 1;
        } else if (e.type == ButtonRelease && e.xbutton.button == Button1) {
            if (drag)
                step = step == 3 && e.xbutton.x == x + 8 && e.xbutton.y == y + 2 ? 4 : 5;
            else
                step = step == 1 ? 2 : 5;
        } else if (e.type == ButtonPress || e.type == ButtonRelease ||
                   (e.type == MotionNotify && drag && step < 4)) {
            step = 5;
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
        snprintf(name, sizeof name, "%s-%d", drag ? "drag" : "witness", step);
        prctl(PR_SET_NAME, name);
    }
}
