// Bounded ARM64 virt fixture. Only the disposable guest receives USB events.
#include "frame_transfer.h"
#include <PDGOP.h>
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <string.h>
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
        execl("/portable_scene", "portable_scene", "window", NULL);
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
        if ((command != 'R' && command != 'N') ||
            fputs(command == 'R' ? "reset\n" : "next\n", commands) < 0 || fflush(commands))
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

static char read_key(int keyboard) {
    // PDHIDEventQueue.h, PDHIDKbdEvent. An empty queue returns EAGAIN.
    unsigned char event[8];
    for (int i = 0; i < 1000; i++) {
        ssize_t n = read(keyboard, event, sizeof(event));
        if (n == sizeof(event) && event[5] == 1) {
            switch (event[4]) {
            case 44: return 'N'; // Space
            case 21: return 'R'; // R
            case 40: return 'Q'; // Return
            }
        }
        if (n != sizeof(event) && !(n < 0 && (errno == EINTR || errno == EAGAIN)))
            return 0;
        usleep(10000);
    }
    return 0;
}

static int display(PDGOPFramebuffer *fb, int keyboard, const char *executable) {
    if (fb->width < FRAME_WIDTH || fb->height < FRAME_HEIGHT || fb->bpp != 32 ||
        fb->componentMasks[0] != 0xff0000 || fb->componentMasks[1] != 0xff00 ||
        fb->componentMasks[2] != 0xff || !fb->address || fb->stride < FRAME_STRIDE ||
        fb->size < (uint64_t)fb->stride * FRAME_HEIGHT)
        return 4;
    struct frame_channel channel = start_frames(executable);
    int result = 5;
    char command = 'R';
    while (command) {
        const unsigned char *view = request_frame(&channel, command, 1);
        for (size_t y = 0; y < FRAME_HEIGHT; y++)
            memcpy((void *)(uintptr_t)(fb->address + y * fb->stride),
                   view + y * FRAME_STRIDE, FRAME_STRIDE);
        retire_frame(view);
        if (PDGOPPresent(fb, 0, 0, FRAME_WIDTH, FRAME_HEIGHT))
            break;
        printf("SOPHIA_MACH_FRAME %d %c\n", channel.next - FIRST_FRAME, command);
        fflush(stdout);
        command = read_key(keyboard);
        if (command == 'Q') {
            result = 0;
            break;
        }
    }
    finish_frames(&channel);
    return result;
}

int main(int argc, char **argv) {
    char version[512];
    size_t size = sizeof(version);
    if (sysctlbyname("kern.version", version, &size, NULL, 0) ||
        size >= sizeof(version) || !memmem(version, size, "ARM64_VIRT", 10))
        return 1;
    signal(SIGPIPE, SIG_IGN);
    alarm(45);
    if (argc == 2 && !strcmp(argv[1], "--send-frames"))
        return send_scene();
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
