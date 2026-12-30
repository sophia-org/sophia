#ifndef SOPHIA_ST1_LAUNCHER_H
#define SOPHIA_ST1_LAUNCHER_H
/* Private Linux launcher. Keep the state and borrowed source alive until
 * disconnect. Bind each new allocation only after settling the prior loan. */
#include "producer.h"
#include "../sophia_shell_native_session.h"

#define SOPHIA_LAUNCHER_PULL_MASK UINT64_C(0x100009a0)
enum { SOPHIA_LAUNCHER_BYTES = 4194304 };
struct sophia_launcher_pull {
    struct st1 loan;
    uint64_t grant, request, allocation, generation, output, output_generation, topology;
    uint32_t width, height;
    uint64_t id, generations[2];
    unsigned reason;
    uint8_t discovery[88];
};

int sophia_launcher_source(const char *decimal, int relay);
void *sophia_launcher_map(int fd);
int sophia_launcher_peers(int role, int relay);
int sophia_launcher_bind(struct sophia_ns *, struct sophia_launcher_pull *, uint64_t topology);
int sophia_launcher_ready(struct sophia_ns *);
int sophia_launcher_offer(struct sophia_ns *, uint64_t topology, void *source,
                          const void *pixels, size_t bytes, uint64_t id);
/* BUSY until exact Rwrite, status and release. Accepted enters the
 * existing native resource registry. Cancellation installs nothing. */
int sophia_launcher_finish(struct sophia_ns *, int *accepted);
#endif
