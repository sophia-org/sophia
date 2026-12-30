// ARM64 virt fixture. Only the disposable guest receives USB events.
#include "frame_transfer.h"
#include <PDGOP.h>
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/sysctl.h>
#include <sys/wait.h>
#include <unistd.h>

// Keep the renderer's private pipe protocol behind the Mach sender. Only
// the sender has the display rendezvous and can publish snapshots.
static int send_scene(void) {
    mach_port_t port = frame_sender();
    // The spawn action leaves stdout closed. Reserve it before creating
    // pipes, so closing the original pipe ends cannot close a dup2 target.
    if (dup2(STDERR_FILENO, STDOUT_FILENO) < 0 ||
        task_set_bootstrap_port(mach_task_self(), MACH_PORT_NULL) != KERN_SUCCESS)
        return 2;
    int input[2], output[2];
    if (pipe(input) || pipe(output))
        return 2;
    pid_t child = fork();
    if (child < 0)
        return 2;
    if (!child) {
        if (dup2(input[0], 0) < 0 || dup2(output[1], 1) < 0)
            _exit(125);
        close(input[0]); close(input[1]); close(output[0]); close(output[1]);
        execl("/portable_scene", "portable_scene", NULL);
        _exit(126);
    }
    close(input[0]); close(output[1]);
    FILE *commands = fdopen(input[1], "w"), *frames = fdopen(output[0], "r");
    if (!frames || !commands)
        return 3;
    int sequence = FIRST_FRAME;
    char command;
    int result = 5;
    while (read(STDIN_FILENO, &command, 1) == 1) {
        if (command == 'Q') {
            result = 0;
            break;
        }
        if (command == 'P') {
            uint16_t xy[2];
            if (recv(STDIN_FILENO, xy, sizeof(xy), MSG_WAITALL) != sizeof(xy) ||
                xy[0] >= FRAME_WIDTH || xy[1] >= FRAME_HEIGHT ||
                fprintf(commands, "%u %u\n", xy[0], xy[1]) < 0)
                break;
#ifdef SOPHIA_PRIVATE_WM
        } else if (command == 'A') {
            if (fputs("add\n", commands) < 0)
                break;
        } else if (command >= '1' && command <= '3') {
            if (fprintf(commands, "Super+%c\n", command) < 0)
                break;
        } else if (command == 'H' || command == 'L') {
            if (fprintf(commands, "Super+%c\n", command == 'H' ? 'h' : 'l') < 0)
                break;
#endif
        } else if ((command != 'R' && command != 'N') ||
                   fputs(command == 'R' ? "reset\n" : "next\n", commands) < 0) {
            break;
        }
        if (fflush(commands))
            break;
        publish_frame(port, sequence++, frames);
    }
    mach_port_deallocate(mach_task_self(), port);
    fclose(commands);
    fclose(frames);
    int status;
    if (waitpid(child, &status, 0) != child || !WIFEXITED(status) || WEXITSTATUS(status))
        return 6;
    return result;
}

struct viewport {
    unsigned width, height, scale, left, top;
};

// PDHIDEventQueue.h, PDHIDMouseEvent. Absolute tablet axes are little-endian
// fractions of the whole output. Ignore clicks in the letterbox.
static int click(int mouse, struct viewport area, int *down, unsigned char *xy) {
    unsigned char event[12];
    for (int i = 0; i < 64; i++) {
        ssize_t n = read(mouse, event, sizeof(event));
        if (n < 0 && (errno == EAGAIN || errno == EINTR))
            return 0;
        if (n != sizeof(event))
            return -1;
        int pressed = event[5] & 1;
        int start = pressed && !*down;
        *down = pressed;
        if (!start || !(event[9] & 1))
            continue;
        unsigned x = (uint64_t)(event[6] | event[7] << 8) * area.width >> 16;
        unsigned y = (uint64_t)(event[10] | event[11] << 8) * area.height >> 16;
        if (x < area.left || y < area.top)
            continue;
        x = (x - area.left) / area.scale;
        y = (y - area.top) / area.scale;
        if (x < FRAME_WIDTH && y < FRAME_HEIGHT) {
            uint16_t point[] = {x, y};
            memcpy(xy, point, sizeof(point));
            return 1;
        }
    }
    return 0;
}

static char read_input(int keyboard, int mouse, struct viewport area, int *down, unsigned char *xy) {
    // PDHIDEventQueue.h, PDHIDKbdEvent. An empty queue returns EAGAIN.
    unsigned char event[8];
#ifdef SOPHIA_PRIVATE_WM
    static unsigned modifiers;
#endif
    for (;;) {
        ssize_t n = read(keyboard, event, sizeof(event));
#ifdef SOPHIA_PRIVATE_WM
        if (n == sizeof(event) && event[4] >= 224 && event[4] <= 231) {
            unsigned mask = 1u << (event[4] - 224);
            modifiers = event[5] ? modifiers | mask : modifiers & ~mask;
        }
#endif
        if (n == sizeof(event) && event[5] == 1) {
            switch (event[4]) {
#ifdef SOPHIA_PRIVATE_WM
            case 30: case 31: case 32: // Super+1 through Super+3
                if (modifiers == 8 || modifiers == 128)
                    return '1' + event[4] - 30;
                if (event[4] == 32 && !modifiers)
                    return 'A'; // Plain 3 adds the third synthetic surface.
                break;
            case 11: case 15: // Super+h and Super+l
                if (modifiers == 8 || modifiers == 128)
                    return event[4] == 11 ? 'H' : 'L';
                break;
#else
            case 44: return 'N'; // Space
#endif
            case 21: return 'R'; // Reset the fixture or restart its WM
            case 40: return 'Q'; // Return
            case 41: return 'Q'; // Escape
            }
        }
        if (n != sizeof(event) && !(n < 0 && (errno == EINTR || errno == EAGAIN)))
            return 0;
        int result = click(mouse, area, down, xy);
        if (result)
            return result > 0 ? 'P' : 0;
        usleep(10000);
    }
}

// Fill the virtual head at an integer scale, with black bars on each
// unused edge.
static int present(PDGOPFramebuffer *fb, const unsigned char *view, struct viewport area) {
    unsigned scale = area.scale;
    unsigned char *base = (unsigned char *)(uintptr_t)fb->address;
    for (size_t y = 0; y < FRAME_HEIGHT; y++) {
        unsigned char *row = base + (area.top + y * scale) * fb->stride + area.left * 4;
        const unsigned char *src = view + y * FRAME_STRIDE;
        if (scale == 1) {
            memcpy(row, src, FRAME_STRIDE);
            continue;
        }
        for (size_t x = 0; x < FRAME_WIDTH * scale; x++)
            memcpy(row + x * 4, src + (x / scale) * 4, 4);
        for (size_t dy = 1; dy < scale; dy++)
            memcpy(row + dy * fb->stride, row, FRAME_STRIDE * scale);
    }
    return PDGOPPresent(fb, 0, 0, area.width, area.height);
}

static int display(PDGOPFramebuffer *fb, int keyboard, const char *executable) {
    if (fb->width < FRAME_WIDTH || fb->height < FRAME_HEIGHT || fb->bpp != 32 ||
        fb->componentMasks[0] != 0xff0000 || fb->componentMasks[1] != 0xff00 ||
        fb->componentMasks[2] != 0xff || !fb->address || fb->stride / 4 < fb->width ||
        fb->size < (uint64_t)fb->stride * fb->height)
        return 4;
    int down = 0;
    int mouse = open("/dev/usb_hid_mouse", O_RDONLY | O_NONBLOCK);
    if (mouse < 0) {
        perror("USB tablet");
        return 3;
    }
    unsigned sx = fb->width / FRAME_WIDTH, sy = fb->height / FRAME_HEIGHT;
    unsigned scale = sx < sy ? sx : sy;
    struct viewport area = {fb->width, fb->height, scale,
                             (fb->width - FRAME_WIDTH * scale) / 2,
                             (fb->height - FRAME_HEIGHT * scale) / 2};
    memset((void *)(uintptr_t)fb->address, 0, (size_t)fb->stride * fb->height);
    struct frame_channel channel = start_frames(executable);
    int result = 5;
    unsigned char command[5] = {'R'};
    while (command[0]) {
        size_t length = command[0] == 'P' ? sizeof(command) : 1;
        const unsigned char *view = request_frame(&channel, command, length);
        int failed = present(fb, view, area);
        retire_frame(view);
        if (failed)
            break;
        if (channel.next == FIRST_FRAME + 1) {
            printf("SOPHIA_MACH_FRAME %d %c\n", channel.next - FIRST_FRAME, command[0]);
            fflush(stdout);
        }
        alarm(0);
        command[0] = read_input(keyboard, mouse, area, &down, command + 1);
        alarm(45);
        if (command[0] == 'Q') {
            result = 0;
            break;
        }
    }
    finish_frames(&channel);
    close(mouse);
    return result;
}

int main(int argc, char **argv) {
    char version[512];
    size_t size = sizeof(version);
    if (sysctlbyname("kern.version", version, &size, NULL, 0) ||
        size >= sizeof(version) || !memmem(version, size, "ARM64_VIRT", 10))
        return 1;
    signal(SIGPIPE, SIG_IGN);
    // The display owner bounds startup, each request and shutdown. The
    // producer waits on its control socket, which closes with the owner.
    if (argc == 2 && !strcmp(argv[1], "--send-frames"))
        return send_scene();
    if (argc != 2 || strcmp(argv[1], "--desktop"))
        return 2;
    alarm(45);
    int keyboard = open("/dev/usb_hid_kbd", O_RDONLY | O_NONBLOCK);
    if (keyboard < 0)
        return 3;
    PDGOPFramebuffer fb;
    if (PDGOPOpen(&fb) != 0) {
        fprintf(stderr, "PDGOP open failed at %s\n", PDGOPLastErrorStage());
        return 4;
    }
    fprintf(stderr, "display %ux%u stride=%u bpp=%u RGB=%x,%x,%x\n",
            fb.width, fb.height, fb.stride, fb.bpp, fb.componentMasks[0],
            fb.componentMasks[1], fb.componentMasks[2]);
    int result = display(&fb, keyboard, argv[0]);
    PDGOPClose(&fb);
    close(keyboard);
    return result;
}
