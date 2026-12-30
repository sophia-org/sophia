/* Fixture controls on stdin. Only the fixed slot carries the image. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/resource.h>
#include <unistd.h>

struct packet {
    uint64_t index, epoch, frame, offset, size;
    unsigned char data[65536];
};
static struct packet p;
static uint64_t held_result;

static uint64_t submit(void)
{
    return ioctl(1, 0xe109, &p) == 0 ? 0 : (uint64_t)errno;
}

static void *held_submit(void *unused)
{
    (void)unused;
    held_result = submit();
    return NULL;
}

static void exchange(void *buf, size_t length, int output)
{
    unsigned char *b = buf;
    while (length) {
        ssize_t n = output ? write(0, b, length) : read(0, b, length);
        if (n <= 0) _exit(2);
        b += n;
        length -= (size_t)n;
    }
}

int main(void)
{
    const char *channel = getenv("SOPHIA_LAUNCH_AUTH_FD");
    if (!channel || fcntl(atoi(channel), F_GETFD) < 0 || getpid() != 1) return 3;
    struct rlimit lock = {1048576, 1048576};
    if (setrlimit(RLIMIT_MEMLOCK, &lock)) return 4;
    pthread_t worker;
    int held = 0;
    uint64_t result = 1;
    exchange(&result, sizeof result, 1);
    for (;;) {
        uint64_t cmd[6];
        exchange(cmd, sizeof cmd, 0);
        /* An epoch of zero selects a fixture command. Both threads
         * submit the same immutable packet until the join succeeds. */
        if (held) {
            if (cmd[1]) return 6;
            if (cmd[0] == 1) {
                result = submit();
            } else if (cmd[0] == 2) {
                if (pthread_join(worker, NULL)) return 7;
                held = 0;
                result = held_result;
            } else return 8;
            exchange(&result, sizeof result, 1);
            continue;
        }
        if (!cmd[1]) return cmd[0] == 0 ? 0 : 9;
        int async = (int)(cmd[5] >> 63);
        cmd[5] &= UINT64_MAX >> 1;
        p.index = cmd[0];
        p.epoch = cmd[1];
        p.frame = cmd[2];
        p.offset = cmd[3];
        p.size = cmd[4];
        if (!p.size || p.size > sizeof p.data + 1) return 5;
        for (size_t i = 0; i < sizeof p.data; ++i) {
            uint64_t pos = i + p.offset;
            if (pos < 16) {
                uint64_t word = pos < 8 ? p.frame : cmd[5];
                p.data[i] = (unsigned char)(word >> (8 * (pos % 8)));
            } else {
                /* The two 500-pixel panel updates have to arrive
                 * together when the first destination is reused. */
                uint64_t pixel = (pos - 16) / 4;
                uint64_t frame = p.frame;
                if (p.index == 1 && frame >= 2) {
                    if (frame >= 3)
                        pixel = pixel / 1000 * 2560 + 10 + pixel % 1000;
                    uint64_t x = pixel % 2560;
                    if (x < 10 || x >= 1010) frame = 1;
                    else if (x < 510) frame = frame == 4 ? 4 : 2;
                    else frame = frame >= 3 ? 3 : 1;
                }
                p.data[i] = pos % 4 == 3 ? 255 :
                    (unsigned char)(pixel + 4 + frame * 19 + p.epoch);
            }
        }
        if (async) {
            held = 1;
            result = (uint64_t)pthread_create(&worker, NULL, held_submit, NULL);
        } else {
            result = submit();
        }
        exchange(&result, sizeof result, 1);
    }
}
