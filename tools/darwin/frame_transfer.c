// Private launch fixture. Only the rendezvous send right exists before exec.
// The producer creates each image and its memory entry after exec.
#include "frame_transfer.h"
#include <signal.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

struct frame_message {
    mach_msg_header_t header;
    mach_msg_body_t body;
    mach_msg_port_descriptor_t entry;
};

static void require(int ok, const char *step) {
    if (!ok) {
        fprintf(stderr, "frame transfer failed: %s\n", step);
        exit(1);
    }
}

static void check_mach(kern_return_t status, const char *step) {
    if (status != KERN_SUCCESS) {
        fprintf(stderr, "frame transfer failed: %s (%d)\n", step, status);
        exit(1);
    }
}

static vm_size_t frame_extent(void) {
    vm_size_t page = getpagesize();
    return (FRAME_BYTES + page - 1) / page * page;
}

void publish_frame(mach_port_t inbox, int frame, FILE *source) {
    vm_address_t image = 0;
    vm_size_t size = frame_extent();
    check_mach(vm_allocate(mach_task_self(), &image, size, VM_FLAGS_ANYWHERE), "allocate");
    unsigned char *bytes = (unsigned char *)image;
    require(fread(bytes, 1, FRAME_BYTES, source) == FRAME_BYTES, "short scene frame");
    memory_object_size_t extent = size;
    mach_port_t entry;
    check_mach(mach_make_memory_entry_64(mach_task_self(), &extent, image,
                                          MAP_MEM_VM_COPY | VM_PROT_READ, &entry,
                                          MACH_PORT_NULL), "snapshot");
    require(extent == size, "entry extent");
    struct frame_message message = {
        .header = {
            .msgh_bits = MACH_MSGH_BITS_COMPLEX | MACH_MSGH_BITS(MACH_MSG_TYPE_COPY_SEND, 0),
            .msgh_size = sizeof(message),
            .msgh_remote_port = inbox,
            .msgh_id = frame,
        },
        .body.msgh_descriptor_count = 1,
        .entry = {.name = entry, .disposition = MACH_MSG_TYPE_MOVE_SEND,
                  .type = MACH_MSG_PORT_DESCRIPTOR},
    };
    check_mach(mach_msg(&message.header, MACH_SEND_MSG | MACH_SEND_TIMEOUT, sizeof(message),
                        0, MACH_PORT_NULL, 3000, MACH_PORT_NULL), "send entry");
    memset(bytes, 0, size);
    check_mach(vm_deallocate(mach_task_self(), image, size), "release producer view");
    require(write(STDIN_FILENO, "P", 1) == 1, "published");
}

static void expect(int fd, char expected) {
    char byte;
    require(read(fd, &byte, 1) == 1 && byte == expected, "control handshake");
}

mach_port_t frame_sender(void) {
    mach_port_t port;
    check_mach(task_get_bootstrap_port(mach_task_self(), &port), "private rendezvous");
    require(write(STDIN_FILENO, "R", 1) == 1, "ready");
    return port;
}

static vm_address_t receive_frame(mach_port_t inbox, pid_t child, mach_port_t task,
                                  int frame) {
    struct {
        struct frame_message message;
        mach_msg_audit_trailer_t trailer;
    } packet = {0};
    mach_msg_header_t *header = &packet.message.header;
    mach_msg_option_t options = MACH_RCV_MSG | MACH_RCV_TIMEOUT |
        MACH_RCV_TRAILER_ELEMENTS(MACH_RCV_TRAILER_AUDIT);
    check_mach(mach_msg(header, options, 0, sizeof(packet), inbox, 3000, MACH_PORT_NULL), "receive");
    require(header->msgh_size == sizeof(packet.message) &&
            header->msgh_id == frame && (header->msgh_bits & MACH_MSGH_BITS_COMPLEX) &&
            packet.message.body.msgh_descriptor_count == 1 &&
            packet.message.entry.type == MACH_MSG_PORT_DESCRIPTOR &&
            packet.message.entry.disposition == MACH_MSG_TYPE_PORT_SEND &&
            MACH_PORT_VALID(packet.message.entry.name), "message shape");
    audit_token_t expected;
    mach_msg_type_number_t count = TASK_AUDIT_TOKEN_COUNT;
    check_mach(task_info(task, TASK_AUDIT_TOKEN, (task_info_t)&expected, &count), "task token");
    siginfo_t status = {0};
    require(count == TASK_AUDIT_TOKEN_COUNT &&
            packet.trailer.msgh_trailer_type == MACH_MSG_TRAILER_FORMAT_0 &&
            packet.trailer.msgh_trailer_size >= sizeof(packet.trailer) &&
            !memcmp(&packet.trailer.msgh_audit, &expected, sizeof(expected)) &&
            !waitid(P_PID, child, &status, WEXITED | WNOHANG | WNOWAIT) && !status.si_pid,
            "live producer");
    mach_port_t entry = packet.message.entry.name;
    vm_address_t view = 0;
    check_mach(vm_map(mach_task_self(), &view, frame_extent(), 0, VM_FLAGS_ANYWHERE,
                      entry, 0, FALSE, VM_PROT_READ, VM_PROT_READ, VM_INHERIT_NONE),
               "map transferred frame");
    check_mach(mach_port_deallocate(mach_task_self(), entry), "release received right");
    mach_port_type_t type;
    require(mach_port_type(mach_task_self(), entry, &type) == KERN_INVALID_NAME,
            "entry name still live");
    return view;
}

struct frame_channel start_frames(const char *executable) {
    int control[2];
    require(socketpair(AF_UNIX, SOCK_STREAM, 0, control) == 0, "socketpair");
    mach_port_t self = mach_task_self(), inbox;
    check_mach(mach_port_allocate(self, MACH_PORT_RIGHT_RECEIVE, &inbox), "create inbox");
    check_mach(mach_port_insert_right(self, inbox, inbox, MACH_MSG_TYPE_MAKE_SEND), "send right");
    // The disposable producer has no service dependencies. Give it a
    // private bootstrap port at spawn without registering a global name.
    posix_spawnattr_t attributes;
    posix_spawn_file_actions_t actions;
    require(!posix_spawnattr_init(&attributes) &&
            !posix_spawnattr_setspecialport_np(&attributes, inbox, TASK_BOOTSTRAP_PORT) &&
            !posix_spawnattr_setflags(&attributes, POSIX_SPAWN_CLOEXEC_DEFAULT) &&
            !posix_spawn_file_actions_init(&actions) &&
            !posix_spawn_file_actions_adddup2(&actions, control[1], STDIN_FILENO) &&
            !posix_spawn_file_actions_addinherit_np(&actions, STDERR_FILENO), "spawn setup");
    char *arguments[] = {(char *)executable, "--send-frames", NULL};
    char *environment[] = {NULL};
    pid_t child;
    require(!posix_spawn(&child, executable, &actions, &attributes, arguments, environment),
            "spawn producer");
    posix_spawn_file_actions_destroy(&actions);
    posix_spawnattr_destroy(&attributes);
    close(control[1]);
    expect(control[0], 'R');
    mach_port_t task;
    check_mach(task_name_for_pid(self, child, &task), "post-exec task name");
    return (struct frame_channel){inbox, task, child, control[0], FIRST_FRAME};
}

const unsigned char *request_frame(struct frame_channel *channel, const void *command,
                                   size_t length) {
    require(write(channel->control, command, length) == (ssize_t)length, "request");
    expect(channel->control, 'P');
    return (const unsigned char *)receive_frame(channel->inbox, channel->child, channel->task,
                                                channel->next++);
}

void retire_frame(const unsigned char *view) {
    check_mach(vm_deallocate(mach_task_self(), (vm_address_t)view, frame_extent()), "retire frame");
}

void finish_frames(struct frame_channel *channel) {
    mach_port_t self = mach_task_self(), inbox = channel->inbox;
    pid_t child = channel->child;
    require(write(channel->control, "Q", 1) == 1, "quit");
    char byte;
    require(read(channel->control, &byte, 1) == 0, "disconnect");
    close(channel->control);
    int status;
    require(waitpid(child, &status, 0) == child && WIFEXITED(status) && !WEXITSTATUS(status),
            "producer exit");
    check_mach(mach_port_deallocate(self, channel->task), "release task");
    check_mach(mach_port_deallocate(self, inbox), "release send right");
    check_mach(mach_port_mod_refs(self, inbox, MACH_PORT_RIGHT_RECEIVE, -1), "release inbox");
}
