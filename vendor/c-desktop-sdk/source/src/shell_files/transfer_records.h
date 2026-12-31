/* Layout shared by the ST1 controls and SP1 producers. Each caller
 * selects its own wire magic and owns the state transitions. */
#ifndef SOPHIA_TRANSFER_RECORDS_H
#define SOPHIA_TRANSFER_RECORDS_H
#include "internal.h"

struct binding {
    uint64_t grant, channel, allocation, output, output_generation;
    uint32_t width, height;
    int window;
    uint64_t generation, topology, id, resource_generation;
};

static void scope(uint8_t *b, const char *magic, size_t length, uint64_t epoch, struct binding t)
{
    memcpy(b, magic, 4);
    sf_put(b + 4, length, 4);
    sf_put(b + 8, epoch, 8);
    sf_put(b + 16, t.grant, 8);
    sf_put(b + 24, t.channel, 8);
}

static void target(uint8_t *b, struct binding t)
{
    sf_put(b, t.allocation, 8);
    sf_put(b + 8, t.generation, 8);
    sf_put(b + 16, t.output, 8);
    sf_put(b + 24, t.output_generation, 8);
}

static void rectangle(uint8_t *b, struct binding t)
{
    memset(b, 0, 8);
    sf_put(b + 8, t.width, 4);
    sf_put(b + 12, t.height, 4);
}

static void resource(uint8_t *b, struct binding t, uint64_t frame)
{
    sf_put(b, t.id ? t.id : t.window ? 1 : frame, 8);
    sf_put(b + 8, t.id ? t.resource_generation : t.window ? frame : 1, 8);
}

static void write_offer(uint8_t out[128], const char *magic, struct binding t,
                        uint64_t epoch, uint64_t frame, uint64_t topology)
{
    scope(out, magic, 128, epoch, t);
    sf_put(out + 32, frame, 8);
    resource(out + 40, t, frame);
    target(out + 56, t);
    sf_put(out + 88, topology, 8);
    sf_put(out + 96, t.width, 4);
    sf_put(out + 100, t.height, 4);
    sf_put(out + 104, t.width * 4, 4);
    sf_put(out + 108, 1, 4);
    rectangle(out + 112, t);
}

static int matches_control(const uint8_t *bytes, size_t length, const char *magic,
                           struct binding t, uint64_t epoch, uint64_t frame,
                           uint64_t sequence, unsigned reason, int request)
{
    uint8_t expected[96] = {0};
    scope(expected, magic, sizeof expected, epoch, t);
    sf_put(expected + 32, sequence, 8);
    sf_put(expected + 40, frame, 8);
    resource(expected + 48, t, frame);
    if (request) {
        rectangle(expected + 64, t);
        sf_put(expected + 80, t.width * t.height * 4, 8);
    }
    if (!request)
        sf_put(expected + 88, reason, 8);
    return sequence && length == sizeof expected && !memcmp(bytes, expected, sizeof expected);
}
#endif
