/* Linux software control for check.c. One parent publishes the records of
   one trial. Its child consumes them. Only the wake policy varies. */
#include <poll.h>
#include <stdatomic.h>
#include <sys/eventfd.h>

enum { PLACES = 32 };
struct inbox {
    _Atomic unsigned head, tail, pending;
    struct message records[PLACES];
    unsigned writes; /* Parent only. */
    unsigned drains, received; /* Child only until waitpid. */
};

static struct inbox *queue;
static enum { EVERY, COALESCE, LOSE_FIRST } policy;

static void select_policy(const char *name) {
    if (!strcmp(name, "every")) policy = EVERY;
    else if (!strcmp(name, "coalesce")) policy = COALESCE;
    else if (!strcmp(name, "lose-first")) policy = LOSE_FIRST;
    else CHECK(0);
}

static void open_notices(int ends[2]) {
    queue = mmap(NULL, sizeof *queue, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANON, -1, 0);
    CHECK(queue != MAP_FAILED);
    atomic_init(&queue->head, 0);
    atomic_init(&queue->tail, 0);
    atomic_init(&queue->pending, 0);
    CHECK(atomic_is_lock_free(&queue->head));
    ends[0] = eventfd(0, EFD_NONBLOCK | EFD_CLOEXEC);
    CHECK(ends[0] >= 0);
    ends[1] = dup(ends[0]);
    CHECK(ends[1] >= 0);
}

static void post_notice(int fd, struct message message) {
    unsigned head = atomic_load(&queue->head);
    CHECK(head - atomic_load(&queue->tail) < PLACES);
    queue->records[head % PLACES] = message;
    atomic_store(&queue->head, head + 1);
    /* Only this producer sets pending. Its preceding write has completed
       before it can skip a later one. This rule needs a single producer. */
    unsigned pending = atomic_exchange(&queue->pending, 1);
    if (policy == COALESCE && pending) return;
    if (policy == LOSE_FIRST && !head) return;
    CHECK(eventfd_write(fd, 1) == 0);
    ++queue->writes;
}

static struct message take_notice(int fd, unsigned *end) {
    unsigned tail = atomic_load(&queue->tail);
    while (tail == *end) {
        struct pollfd wait = {.fd = fd, .events = POLLIN};
        int ready = poll(&wait, 1, 3000);
        if (ready < 0 && errno == EINTR) continue;
        if (!ready && atomic_load(&queue->head) != tail) {
            fputs("queued record without wake\n", stderr);
            _exit(77);
        }
        CHECK(ready == 1 && wait.revents == POLLIN);
        eventfd_t count;
        CHECK(eventfd_read(fd, &count) == 0);
        ++queue->drains;
        queue->received += (unsigned)count;
        /* Clear before inspecting the queue. A racing write can leave an
           extra wake, so an empty drain must go back to the wait. */
        atomic_store(&queue->pending, 0);
        *end = atomic_load(&queue->head);
    }
    struct message message = queue->records[tail % PLACES];
    atomic_store(&queue->tail, tail + 1);
    return message;
}

static void check_notices(unsigned width, unsigned height, int path,
                          const char *name, unsigned sent) {
    unsigned records = atomic_load(&queue->head);
    CHECK(records == atomic_load(&queue->tail));
    /* Per offer, one fill, one outcome and one release. Then END. */
    CHECK(records == 3 * sent + 1);
    CHECK(queue->drains && queue->drains <= queue->received);
    CHECK(queue->received <= queue->writes && queue->writes <= records);
    if (policy == EVERY) CHECK(queue->writes == records);
    fprintf(stderr, "%ux%u %s %s %s records=%u writes=%u drains=%u\n",
            width, height, path == T466_DIRECT ? "direct" : "snapshot", name,
            policy == EVERY ? "every" : "coalesce", records, queue->writes, queue->drains);
    CHECK(munmap(queue, sizeof *queue) == 0);
}
