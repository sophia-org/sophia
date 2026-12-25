// A bounded test on PureDarwin's ARM64 virt image only. The only device
// event produced by the host is a virtual spacebar in the disposable guest.
#include <PDGOP.h>
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/sysctl.h>
#include <sys/wait.h>
#include <unistd.h>

enum { WIDTH = 640, HEIGHT = 360, STRIDE = WIDTH * 4 };
static unsigned char frame[HEIGHT][STRIDE];

static int space_pressed(int keyboard) {
    // PDHIDEventQueue.h, PDHIDKbdEvent. An empty queue returns EAGAIN.
    unsigned char event[8];
    for (int i = 0; i < 1000; i++) {
        ssize_t n = read(keyboard, event, sizeof(event));
        if (n == sizeof(event) && event[4] == 44 && event[5] == 1)
            return 1;
        if (n != sizeof(event) && !(n < 0 && (errno == EINTR || errno == EAGAIN)))
            return 0;
        usleep(10000);
    }
    return 0;
}

static int show(PDGOPFramebuffer *fb, FILE *frames, FILE *commands, const char *command) {
    if (fprintf(commands, "%s\n", command) < 0 || fflush(commands) ||
        fread(frame, 1, sizeof(frame), frames) != sizeof(frame))
        return 0;
    for (size_t y = 0; y < HEIGHT; y++)
        memcpy((void *)(uintptr_t)(fb->address + y * fb->stride), frame[y], STRIDE);
    return PDGOPPresent(fb, 0, 0, WIDTH, HEIGHT) == 0;
}

int main(void) {
    char version[512];
    size_t size = sizeof(version);
    if (sysctlbyname("kern.version", version, &size, NULL, 0) ||
        size >= sizeof(version) || !memmem(version, size, "ARM64_VIRT", 10))
        return 1;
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
    signal(SIGPIPE, SIG_IGN);
    FILE *commands = fdopen(input[1], "w"), *frames = fdopen(output[0], "r");
    int keyboard = open("/dev/usb_hid_kbd", O_RDONLY | O_NONBLOCK);
    if (!frames || !commands || keyboard < 0)
        return 3;
    PDGOPFramebuffer fb;
    if (PDGOPOpen(&fb) != 0) {
        fprintf(stderr, "PDGOP open failed at %s\n", PDGOPLastErrorStage());
        return 4;
    }
    int result = 5;
    fprintf(stderr, "display %ux%u stride=%u bpp=%u RGB=%x,%x,%x\n",
            fb.width, fb.height, fb.stride, fb.bpp, fb.componentMasks[0],
            fb.componentMasks[1], fb.componentMasks[2]);
    if (fb.width >= WIDTH && fb.height >= HEIGHT && fb.bpp == 32 &&
        fb.componentMasks[0] == 0xff0000 && fb.componentMasks[1] == 0xff00 &&
        fb.componentMasks[2] == 0xff && fb.address && fb.stride >= STRIDE &&
        fb.size >= (uint64_t)fb.stride * HEIGHT && show(&fb, frames, commands, "reset")) {
        puts("SOPHIA_FRAME_READY");
        fflush(stdout);
        if (space_pressed(keyboard) && show(&fb, frames, commands, "next")) {
            puts("SOPHIA_FRAME_STEPPED");
            fflush(stdout);
            sleep(3);
            result = 0;
        }
    }
    PDGOPClose(&fb);
    close(keyboard);
    fclose(commands);
    fclose(frames);
    int status;
    if (waitpid(child, &status, 0) != child || !WIFEXITED(status) || WEXITSTATUS(status))
        return 6;
    return result;
}
