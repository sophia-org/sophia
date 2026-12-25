// Private, single-producer fixtures. The receiver owns one request at a time.
#pragma once

#include <mach/mach.h>
#include <stdio.h>
#include <sys/types.h>

enum { FRAME_WIDTH = 640, FRAME_HEIGHT = 360, FRAME_STRIDE = FRAME_WIDTH * 4,
       FRAME_BYTES = FRAME_HEIGHT * FRAME_STRIDE, FIRST_FRAME = 101 };

struct frame_channel {
    mach_port_t inbox, task;
    pid_t child;
    int control;
    int next;
};

struct frame_channel start_frames(const char *executable);
const unsigned char *request_frame(struct frame_channel *channel, char command, int active);
void retire_frame(const unsigned char *view);
void finish_frames(struct frame_channel *channel);

mach_port_t frame_sender(void);
void publish_frame(mach_port_t inbox, int frame, FILE *source);

int send_frames(void);
void transfer_frames(const char *executable);
