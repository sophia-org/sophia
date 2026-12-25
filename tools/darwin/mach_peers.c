// Private headless fixture. Two separately exec'd children receive private
// rendezvous rights from one trusted launcher. No named service, descriptor
// protocol or Session grant is inferred from this test.
#include <mach/mach.h>
#include <mach/mach_vm.h>
#include <signal.h>
#include <spawn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

enum { HELLO = 101, ROUTE, FRAME, BYTES = 640 * 360 * 4, CHUNK = 32768 };
struct message {
    mach_msg_header_t header;
    mach_msg_body_t body;
    mach_msg_port_descriptor_t right;
};

struct peer {
    pid_t pid;
    int control;
    mach_port_t inbox;
    audit_token_t token;
};

static void require(int ok, const char *step) {
    if (!ok) {
        fprintf(stderr, "mach peers failed at %s\n", step);
        exit(1);
    }
}

static void check(kern_return_t kr, const char *step) {
    if (kr != KERN_SUCCESS) {
        fprintf(stderr, "mach peers failed at %s (%d)\n", step, kr);
        exit(1);
    }
}

static void put(int fd, char byte) {
    require(write(fd, &byte, 1) == 1, "control write");
}

static void expect(int fd, char byte) {
    char got;
    require(read(fd, &got, 1) == 1 && got == byte, "control read");
}

static mach_port_t inbox(void) {
    mach_port_t port;
    check(mach_port_allocate(mach_task_self(), MACH_PORT_RIGHT_RECEIVE, &port), "inbox");
    check(mach_port_insert_right(mach_task_self(), port, port, MACH_MSG_TYPE_MAKE_SEND),
          "inbox send right");
    return port;
}

static void drop_send(mach_port_t right) {
    check(mach_port_deallocate(mach_task_self(), right), "drop send");
}

static void drop_inbox(mach_port_t port) {
    drop_send(port);
    check(mach_port_mod_refs(mach_task_self(), port, MACH_PORT_RIGHT_RECEIVE, -1), "drop inbox");
}

static void send_right(mach_port_t target, int id, mach_port_t right) {
    struct message msg = {
        .header = {
            .msgh_bits = MACH_MSGH_BITS_COMPLEX | MACH_MSGH_BITS(MACH_MSG_TYPE_COPY_SEND, 0),
            .msgh_size = sizeof(msg), .msgh_remote_port = target, .msgh_id = id,
        },
        .body.msgh_descriptor_count = 1,
        .right = {.name = right, .disposition = MACH_MSG_TYPE_COPY_SEND,
                  .type = MACH_MSG_PORT_DESCRIPTOR},
    };
    check(mach_msg(&msg.header, MACH_SEND_MSG | MACH_SEND_TIMEOUT, sizeof(msg), 0,
                   MACH_PORT_NULL, 3000, MACH_PORT_NULL), "send right");
}

enum decision { ACCEPT, WRONG_PEER, REVOKED };

static mach_port_t receive(mach_port_t port, int id, const audit_token_t *expected,
                           int active, enum decision wanted) {
    struct {
        struct message msg;
        mach_msg_audit_trailer_t trailer;
    } buf = {0};
    mach_msg_header_t *h = &buf.msg.header;
    mach_msg_option_t opts = MACH_RCV_MSG | MACH_RCV_TIMEOUT |
        MACH_RCV_TRAILER_ELEMENTS(MACH_RCV_TRAILER_AUDIT);
    check(mach_msg(h, opts, 0, sizeof(buf), port, 3000, MACH_PORT_NULL), "receive right");
    if (h->msgh_size != sizeof(buf.msg) || h->msgh_id != id ||
        !(h->msgh_bits & MACH_MSGH_BITS_COMPLEX) || h->msgh_remote_port != MACH_PORT_NULL ||
        h->msgh_voucher_port != MACH_PORT_NULL || buf.msg.body.msgh_descriptor_count != 1 ||
        buf.msg.right.type != MACH_MSG_PORT_DESCRIPTOR ||
        buf.msg.right.disposition != MACH_MSG_TYPE_PORT_SEND || !MACH_PORT_VALID(buf.msg.right.name) ||
        buf.trailer.msgh_trailer_type != MACH_MSG_TRAILER_FORMAT_0 ||
        buf.trailer.msgh_trailer_size < sizeof(buf.trailer)) {
        mach_msg_destroy(h);
        require(0, "malformed envelope");
    }
    mach_port_t right = buf.msg.right.name;
    enum decision actual = memcmp(&buf.trailer.msgh_audit, expected, sizeof(*expected))
        ? WRONG_PEER : (active ? ACCEPT : REVOKED);
    if (actual != ACCEPT || actual != wanted) {
        mach_msg_destroy(h);
        require(actual == wanted, "unexpected admission decision");
        // This fixture sends a distinct name on each negative path.
        mach_port_type_t type;
        require(mach_port_type(mach_task_self(), right, &type) == KERN_INVALID_NAME,
                "discarded right survived");
        return MACH_PORT_NULL;
    }
    return right;
}

static audit_token_t token_for(mach_port_t task) {
    audit_token_t token;
    mach_msg_type_number_t count = TASK_AUDIT_TOKEN_COUNT;
    check(task_info(task, TASK_AUDIT_TOKEN, (task_info_t)&token, &count), "audit token");
    require(count == TASK_AUDIT_TOKEN_COUNT, "audit token length");
    return token;
}

static struct peer launch(const char *exe, char *role) {
    int fds[2];
    require(!socketpair(AF_UNIX, SOCK_STREAM, 0, fds), "control pair");
    mach_port_t bootstrap = inbox();
    posix_spawnattr_t attr;
    posix_spawn_file_actions_t actions;
    require(!posix_spawnattr_init(&attr) &&
            !posix_spawnattr_setspecialport_np(&attr, bootstrap, TASK_BOOTSTRAP_PORT) &&
            !posix_spawnattr_setflags(&attr, POSIX_SPAWN_CLOEXEC_DEFAULT) &&
            !posix_spawn_file_actions_init(&actions) &&
            !posix_spawn_file_actions_adddup2(&actions, fds[1], STDIN_FILENO) &&
            !posix_spawn_file_actions_addinherit_np(&actions, STDERR_FILENO), "spawn setup");
    char *args[] = {(char *)exe, role, NULL};
    char *env[] = {NULL};
    struct peer p = {.control = fds[0]};
    require(!posix_spawn(&p.pid, exe, &actions, &attr, args, env), "spawn");
    posix_spawn_file_actions_destroy(&actions);
    posix_spawnattr_destroy(&attr);
    close(fds[1]);
    expect(p.control, 'H');
    mach_port_t task;
    check(task_name_for_pid(mach_task_self(), p.pid, &task), "child task name");
    p.token = token_for(task);
    drop_send(task);
    p.inbox = receive(bootstrap, HELLO, &p.token, 1, ACCEPT);
    siginfo_t status = {0};
    require(!waitid(P_PID, p.pid, &status, WEXITED | WNOHANG | WNOWAIT) && !status.si_pid,
            "live child");
    drop_inbox(bootstrap);
    return p;
}

static void finish(struct peer p) {
    int status = 0;
    require(waitpid(p.pid, &status, 0) == p.pid && WIFEXITED(status) && !WEXITSTATUS(status),
            "child exit");
    drop_send(p.inbox);
    close(p.control);
}

static vm_size_t extent(void) {
    vm_size_t page = getpagesize();
    return (BYTES + sizeof(uint64_t) + page - 1) / page * page;
}

static unsigned char pixel(size_t i) {
    return (unsigned char)(i * 17 + i / 2560);
}

static void producer(mach_port_t port, const audit_token_t *supervisor) {
    mach_port_t target = receive(port, ROUTE, supervisor, 1, ACCEPT);
    vm_address_t base = 0;
    vm_size_t size = extent();
    check(vm_allocate(mach_task_self(), &base, size, VM_FLAGS_ANYWHERE), "producer memory");
    check(vm_inherit(mach_task_self(), base, size, VM_INHERIT_NONE), "no fork alias");
    uint64_t *generation = (uint64_t *)base;
    unsigned char *pixels = (unsigned char *)(generation + 1);
    for (size_t i = 0; i < BYTES; ++i)
        pixels[i] = pixel(i);
    *generation = 2;
    mach_port_t entry;
    memory_object_size_t length = size;
    check(mach_make_memory_entry_64(mach_task_self(), &length, base, MAP_MEM_VM_SHARE | VM_PROT_READ,
                                    &entry, MACH_PORT_NULL), "reader entry");
    require(length == size, "exact producer extent");
    send_right(target, FRAME, entry);
    expect(STDIN_FILENO, 'M');
    *generation = 3;
    memset(pixels, 0xa5, BYTES);
    *generation = 4;
    send_right(target, FRAME, entry);
    expect(STDIN_FILENO, 'Q');
    drop_send(entry);
    drop_send(target);
    check(vm_deallocate(mach_task_self(), base, size), "producer unmap");
}

static void copy_bytes(vm_address_t src, void *dst, size_t size) {
    for (size_t i = 0; i < size; i += CHUNK) {
        mach_vm_size_t copied = 0, length = size - i < CHUNK ? size - i : CHUNK;
        check(mach_vm_read_overwrite(mach_task_self(), src + i, length,
                                     (mach_vm_address_t)dst + i, &copied), "private copy");
        require(copied == length, "short copy");
    }
}

static uint64_t generation(vm_address_t view) {
    uint64_t value;
    copy_bytes(view, &value, sizeof(value));
    return value;
}

static void receiver(mach_port_t port, const audit_token_t *writer) {
    // An otherwise valid message from the launcher must fail sender matching.
    receive(port, FRAME, writer, 1, WRONG_PEER);
    put(STDIN_FILENO, 'D');
    mach_port_t entry = receive(port, FRAME, writer, 1, ACCEPT);
    vm_address_t view = 0;
    check(vm_map(mach_task_self(), &view, extent(), 0, VM_FLAGS_ANYWHERE, entry, 0, FALSE,
                 VM_PROT_READ, VM_PROT_READ, VM_INHERIT_NONE), "read-only mapping");
    drop_send(entry);
    unsigned char *private = malloc(BYTES);
    require(private != NULL, "private storage");
    require(generation(view) == 2, "initial generation");
    copy_bytes(view + sizeof(uint64_t), private, BYTES);
    require(generation(view) == 2, "copy generation");
    // The launcher's next command allows mutation only after this capture.
    put(STDIN_FILENO, 'C');
    receive(port, FRAME, writer, 0, REVOKED);
    put(STDIN_FILENO, 'R');
    expect(STDIN_FILENO, 'E');
    require(generation(view) == 4, "live alias after producer exit");
    unsigned char changed[CHUNK];
    for (size_t i = 0; i < BYTES; i += CHUNK) {
        size_t n = BYTES - i < CHUNK ? BYTES - i : CHUNK;
        copy_bytes(view + sizeof(uint64_t) + i, changed, n);
        for (size_t j = 0; j < n; j++)
            require(changed[j] == 0xa5, "alias update");
    }
    check(vm_deallocate(mach_task_self(), view, extent()), "retire view");
    for (size_t i = 0; i < BYTES; i++)
        require(private[i] == pixel(i), "private bytes after retirement");
    free(private);
}

static void child(int sending) {
    mach_port_t bootstrap, port = inbox();
    check(task_get_bootstrap_port(mach_task_self(), &bootstrap), "private bootstrap");
    send_right(bootstrap, HELLO, port);
    drop_send(bootstrap);
    put(STDIN_FILENO, 'H');
    audit_token_t expected;
    require(recv(STDIN_FILENO, &expected, sizeof(expected), MSG_WAITALL) == sizeof(expected),
            "expected identity");
    if (sending)
        producer(port, &expected);
    else
        receiver(port, &expected);
    drop_inbox(port);
}

int main(int argc, char **argv) {
    alarm(15);
    if (argc == 2) {
        require(!strcmp(argv[1], "send") || !strcmp(argv[1], "receive"), "role");
        child(!strcmp(argv[1], "send"));
        return 0;
    }
    require(argc == 1, "arguments");
    struct peer reader = launch(argv[0], "receive");
    struct peer writer = launch(argv[0], "send");
    audit_token_t parent = token_for(mach_task_self());
    require(memcmp(&reader.token, &writer.token, sizeof(parent)) &&
            memcmp(&writer.token, &parent, sizeof(parent)), "distinct peers");
    require(write(reader.control, &writer.token, sizeof(parent)) == sizeof(parent) &&
            write(writer.control, &parent, sizeof(parent)) == sizeof(parent), "expected identities");
    mach_port_t control = inbox();
    send_right(reader.inbox, FRAME, control);
    expect(reader.control, 'D');
    drop_inbox(control);
    send_right(writer.inbox, ROUTE, reader.inbox);
    expect(reader.control, 'C');
    put(writer.control, 'M');
    expect(reader.control, 'R');
    put(writer.control, 'Q');
    finish(writer);
    put(reader.control, 'E');
    finish(reader);
    printf("mach peers PASS bytes=%d separate_exec=2 wrong_sender=discarded revoked=discarded "
           "alias=changed private=retained\n", BYTES);
    return 0;
}
