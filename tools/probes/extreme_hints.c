/* The output-unplug scenario's generic kkpy7cni client: a managed window whose
 * WM_NORMAL_HINTS states the largest maximum a client can, PMaxSize with
 * 2147483647 in each axis, as Electron does. Session once overflowed adding its
 * chrome clearance to that maximum, so the surface never reached the WM.
 *
 * The hints are written before the map and read back. The window starts at
 * 137,91; the generic WM places every surface at its output's work-area origin,
 * so a ConfigureNotify that moves it off its start is the WM having processed
 * this surface. A reparenting WM may place it before its MapNotify, so once
 * both have arrived, in either order, it holds for --hold-ms through the host's
 * action. Records go to stderr, one per stage:
 *
 *   sophia_qemu_extreme_hints schema=1 status=start|hints_set|mapped|placed|holding|complete
 *   sophia_qemu_extreme_hints schema=1 status=failed stage=... (exit 1)
 *
 * Any X error, a lost connection, no placement before the deadline, its
 * destruction, or an unmap while it holds fails. */
#define _POSIX_C_SOURCE 200809L
#include <errno.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <xcb/xcb.h>

#define START_X 137
#define START_Y 91
#define WIDTH 400
#define HEIGHT 300
#define EXTREME 0x7fffffffu
#define P_MAX_SIZE (1u << 5)
#define SIZE_HINTS_WORDS 18
/* How long the WM has to place the window after its map. */
#define PLACEMENT_MS 20000

static void record(const char *fields) {
    fprintf(stderr, "sophia_qemu_extreme_hints schema=1 %s\n", fields);
    fflush(stderr);
}

static int failed(const char *stage, unsigned detail) {
    fprintf(stderr, "sophia_qemu_extreme_hints schema=1 status=failed stage=%s detail=%u\n", stage, detail);
    fflush(stderr);
    return 1;
}

static int64_t now_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (int64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

static int checked(xcb_connection_t *c, xcb_void_cookie_t cookie, const char *stage) {
    xcb_generic_error_t *error = xcb_request_check(c, cookie);
    if (error == NULL)
        return 0;
    unsigned code = error->error_code;
    free(error);
    return failed(stage, code);
}

int main(int argc, char **argv) {
    long hold_ms = 30000;
    for (int i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "--hold-ms") && i + 1 < argc) {
            char *end = NULL;
            errno = 0;
            hold_ms = strtol(argv[++i], &end, 10);
            if (errno || *end || hold_ms < 0 || hold_ms > 60000)
                return failed("arguments", 0);
        } else {
            return failed("arguments", (unsigned)i);
        }
    }

    xcb_connection_t *c = xcb_connect(NULL, NULL);
    if (xcb_connection_has_error(c))
        return failed("connect", (unsigned)xcb_connection_has_error(c));
    xcb_screen_t *screen = xcb_setup_roots_iterator(xcb_get_setup(c)).data;
    xcb_window_t window = xcb_generate_id(c);
    char line[160];
    snprintf(line, sizeof line, "status=start x=%d y=%d width=%d height=%d hold_ms=%ld", START_X, START_Y,
             WIDTH, HEIGHT, hold_ms);
    record(line);

    uint32_t values[2] = {screen->white_pixel, XCB_EVENT_MASK_EXPOSURE | XCB_EVENT_MASK_STRUCTURE_NOTIFY};
    if (checked(c,
                xcb_create_window_checked(c, XCB_COPY_FROM_PARENT, window, screen->root, START_X, START_Y,
                                          WIDTH, HEIGHT, 0, XCB_WINDOW_CLASS_INPUT_OUTPUT,
                                          screen->root_visual, XCB_CW_BACK_PIXEL | XCB_CW_EVENT_MASK, values),
                "create_window"))
        return 1;
    /* WM_SIZE_HINTS: flags, x, y, width, height, min, max, increment, min and
     * max aspect, base, gravity. Only the maximum is stated. */
    uint32_t hints[SIZE_HINTS_WORDS] = {0};
    hints[0] = P_MAX_SIZE;
    hints[7] = EXTREME;
    hints[8] = EXTREME;
    if (checked(c,
                xcb_change_property_checked(c, XCB_PROP_MODE_REPLACE, window, XCB_ATOM_WM_NORMAL_HINTS,
                                            XCB_ATOM_WM_SIZE_HINTS, 32, SIZE_HINTS_WORDS, hints),
                "set_hints"))
        return 1;
    static const char name[] = "sophia-qemu-extreme-hints";
    if (checked(c,
                xcb_change_property_checked(c, XCB_PROP_MODE_REPLACE, window, XCB_ATOM_WM_NAME,
                                            XCB_ATOM_STRING, 8, sizeof name - 1, name),
                "set_name"))
        return 1;

    /* Read back what the server now holds, so the record states the hints the
     * Session can see, not the ones this client meant to send. */
    xcb_get_property_reply_t *reply = xcb_get_property_reply(
        c, xcb_get_property(c, 0, window, XCB_ATOM_WM_NORMAL_HINTS, XCB_ATOM_WM_SIZE_HINTS, 0, SIZE_HINTS_WORDS),
        NULL);
    if (reply == NULL || reply->format != 32 || reply->type != XCB_ATOM_WM_SIZE_HINTS ||
        xcb_get_property_value_length(reply) != SIZE_HINTS_WORDS * 4) {
        free(reply);
        return failed("read_hints", 0);
    }
    const uint32_t *held = xcb_get_property_value(reply);
    uint32_t flags = held[0], max_width = held[7], max_height = held[8];
    free(reply);
    if (flags != P_MAX_SIZE || max_width != EXTREME || max_height != EXTREME)
        return failed("hints_changed", flags);
    snprintf(line, sizeof line, "status=hints_set flags=%u max_width=%u max_height=%u", flags, max_width,
             max_height);
    record(line);

    /* White with a black band: Session's startup readiness needs nonzero RGB
     * pixels on the focused surface, and the band gives it detail. */
    xcb_gcontext_t gc = xcb_generate_id(c);
    uint32_t gc_values[2] = {screen->white_pixel, screen->black_pixel};
    if (checked(c,
                xcb_create_gc_checked(c, gc, window, XCB_GC_FOREGROUND | XCB_GC_BACKGROUND, gc_values),
                "create_gc"))
        return 1;
    if (checked(c, xcb_map_window_checked(c, window), "map"))
        return 1;

    int mapped = 0, placed = 0, holding = 0;
    int64_t deadline = now_ms() + PLACEMENT_MS;
    struct pollfd fd = {.fd = xcb_get_file_descriptor(c), .events = POLLIN};
    for (;;) {
        xcb_generic_event_t *event;
        while ((event = xcb_poll_for_event(c)) != NULL) {
            uint8_t type = event->response_type & 0x7f;
            if (type == 0) {
                unsigned code = ((xcb_generic_error_t *)event)->error_code;
                free(event);
                return failed("x_error", code);
            }
            if (type == XCB_DESTROY_NOTIFY && ((xcb_destroy_notify_event_t *)event)->window == window) {
                free(event);
                return failed("destroyed", 0);
            }
            /* A reparenting WM may unmap it before its placement; not after. */
            if (type == XCB_UNMAP_NOTIFY && holding && ((xcb_unmap_notify_event_t *)event)->window == window) {
                free(event);
                return failed("unmapped", 0);
            }
            if (type == XCB_MAP_NOTIFY && !mapped && ((xcb_map_notify_event_t *)event)->window == window) {
                mapped = 1;
                record("status=mapped");
            } else if (type == XCB_CONFIGURE_NOTIFY && !placed) {
                xcb_configure_notify_event_t *configure = (void *)event;
                if (configure->window == window && (configure->x != START_X || configure->y != START_Y)) {
                    placed = 1;
                    snprintf(line, sizeof line, "status=placed x=%d y=%d width=%u height=%u synthetic=%u",
                             configure->x, configure->y, configure->width, configure->height,
                             (event->response_type & 0x80) != 0);
                    record(line);
                }
            } else if (type == XCB_EXPOSE) {
                xcb_rectangle_t all = {0, 0, WIDTH, HEIGHT}, band = {0, HEIGHT / 3, WIDTH, HEIGHT / 3};
                uint32_t white = screen->white_pixel, black = screen->black_pixel;
                xcb_change_gc(c, gc, XCB_GC_FOREGROUND, &white);
                xcb_poly_fill_rectangle(c, window, gc, 1, &all);
                xcb_change_gc(c, gc, XCB_GC_FOREGROUND, &black);
                xcb_poly_fill_rectangle(c, window, gc, 1, &band);
                xcb_flush(c);
            }
            free(event);
            if (mapped && placed && !holding) {
                holding = 1;
                snprintf(line, sizeof line, "status=holding hold_ms=%ld", hold_ms);
                record(line);
                deadline = now_ms() + hold_ms;
            }
        }
        if (xcb_connection_has_error(c))
            return failed("connection", (unsigned)xcb_connection_has_error(c));
        int64_t left = deadline - now_ms();
        if (left <= 0)
            break;
        poll(&fd, 1, left < 100 ? (int)left : 100);
    }
    if (!holding)
        return failed(!mapped ? "never_mapped" : "never_placed", 0);
    record("status=complete");
    xcb_disconnect(c);
    return 0;
}
