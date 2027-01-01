// A C++ program outside the SDK, with the installed headers and libraries only. It has no
// Session, so it checks that the calls link, and how they refuse. The sizes that it prints
// are compared with those of the build.
#include "sophia_shell_output_bar.h"
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <vector>

#define CHECK(x) ((x) ? (void)0 : (std::fprintf(stderr, "failed: %s\n", #x), std::exit(1)))

int main()
{
    const sophia_sf_negotiate base = sophia_ob_hello(0), pointer = sophia_ob_hello(1);
    CHECK(base.minimum_revision == 22 && base.maximum_revision == 22);
    CHECK(base.required_capabilities == 0x430040781 &&
          pointer.required_capabilities == 0x470040781);

    int fds[SOPHIA_OB_MAX_SOURCES];
    uint8_t *maps[SOPHIA_OB_MAX_SOURCES] = {};
    CHECK(sophia_ob_sources_parse("3,4", fds) == 2 && fds[0] == 3 && fds[1] == 4);
    CHECK(sophia_ob_sources_parse("3,3", fds) == -1);
    fds[0] = 1000000;
    CHECK(sophia_ob_sources_map(fds, 1, maps) == -1);
    sophia_ob_sources_unmap(maps);

    static sophia_ss session;
    const size_t bytes = sophia_ob_storage_bytes();
    std::vector<std::max_align_t> storage(bytes / sizeof(std::max_align_t) + 1);
    sophia_ob *bar = nullptr;
    sophia_ob_limits limits;
    CHECK(!sophia_ob_get_limits(&session, &limits));
    CHECK(sophia_ob_attach(&bar, &session, maps, 1, storage.data(), bytes) == SOPHIA_9P_ARGUMENT);
    CHECK(sophia_ob_attach(&bar, &session, maps, 1, storage.data(), bytes - 1) ==
          SOPHIA_9P_ARGUMENT);
    CHECK(sophia_ob_attach(&bar, &session, maps, 1, reinterpret_cast<char *>(storage.data()) + 1,
                           bytes) == SOPHIA_9P_ARGUMENT);
    CHECK(!bar);

    // Without an attached session nothing is known and nothing is sent.
    sophia_ob_binding binding;
    sophia_ob_target target;
    sophia_ob_picture picture;
    sophia_ob_loan loan;
    sophia_ob_stream stream;
    sophia_ob_pointer event;
    sophia_ob_scene scene = {};
    sophia_sf_allocation_request want = {};
    uint64_t id, ticket;
    CHECK(!sophia_ob_get_binding(bar, 0, &binding) && !sophia_ob_current(bar) &&
          !sophia_ob_outputs(bar));
    CHECK(!sophia_ob_held(bar, 1, SOPHIA_OB_BAR, &target) && sophia_ob_pixel_targets(bar) == -1);
    CHECK(!sophia_ob_newest(bar, 1, &picture) && !sophia_ob_next_picture(bar, 0, &picture));
    CHECK(!sophia_ob_get_loan(bar, 1, &loan) && !sophia_ob_offer_error(bar));
    CHECK(!sophia_ob_get_stream(bar, 1, &stream) && !sophia_ob_may_ask(bar, 1));
    CHECK(!sophia_ob_popout_busy(bar) && !sophia_ob_last_candidate(bar));
    CHECK(!sophia_ob_fill(bar, 1) && !sophia_ob_get_pointer(bar, &event));
    sophia_ob_abort(bar, 1);
    CHECK(sophia_ob_request(bar, &want, 1, &id, &ticket) == SOPHIA_9P_ARGUMENT);
    CHECK(sophia_ob_offer(bar, 1) == SOPHIA_9P_ARGUMENT);
    CHECK(sophia_ob_retire(bar, 1, &ticket) == SOPHIA_9P_ARGUMENT);
    CHECK(sophia_ob_open(bar, 1, &ticket) == SOPHIA_9P_ARGUMENT);
    CHECK(sophia_ob_close(bar, 1, &ticket) == SOPHIA_9P_ARGUMENT);
    CHECK(sophia_ob_commit(bar, &scene, &ticket) == SOPHIA_9P_ARGUMENT);
    CHECK(sophia_ob_answer(bar, 1, 1, &ticket) == SOPHIA_9P_ARGUMENT);
    CHECK(sophia_ob_activate(bar, 1, 1, &ticket) == SOPHIA_9P_ARGUMENT);
    CHECK(sophia_ob_ack(bar, &ticket) == SOPHIA_9P_ARGUMENT);
    std::printf("output bar SDK outside its tree: session %zu, client %zu bytes, %u objects\n",
                sizeof(sophia_ss), sizeof(sophia_sf_client), (unsigned)SOPHIA_SF_OBJECT_KINDS);
}
