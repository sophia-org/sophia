// Disposable fixtures only. No peer-supplied value authorizes a client.
#include <errno.h>
#include <fcntl.h>
#include <mach/mach.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/event.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <sys/utsname.h>
#include <sys/wait.h>
#include <unistd.h>

static _Noreturn void fail(const char *operation) {
    perror(operation);
    exit(1);
}

static _Noreturn void invalid(const char *reason) {
    fprintf(stderr, "probe: %s\n", reason);
    exit(1);
}

static void send_byte(int socket_fd, char byte) {
    if (write(socket_fd, &byte, 1) != 1)
        fail("send byte");
}

static void expect_byte(int socket_fd, char expected) {
    char byte;
    if (read(socket_fd, &byte, 1) != 1 || byte != expected) {
        fprintf(stderr, "probe synchronization failed at %c\n", expected);
        exit(1);
    }
}

// A test record is a tag and a terminator in separate writes. Only the tag
// may carry rights. These are synthetic fixtures, independent of the wire.
static void send_fragment(int socket_fd, char tag, int fd, int count) {
    union {
        struct cmsghdr alignment;
        char bytes[CMSG_SPACE(8 * sizeof(int))];
    } control = {0};
    struct iovec data = {&tag, 1};
    struct msghdr message = {.msg_iov = &data, .msg_iovlen = 1};
    if (count) {
        message.msg_control = control.bytes;
        message.msg_controllen = CMSG_SPACE(count * sizeof(int));
        struct cmsghdr *header = CMSG_FIRSTHDR(&message);
        header->cmsg_level = SOL_SOCKET;
        header->cmsg_type = SCM_RIGHTS;
        header->cmsg_len = CMSG_LEN(count * sizeof(int));
        for (int i = 0; i < count; i++)
            memcpy(CMSG_DATA(header) + i * sizeof(int), &fd, sizeof(fd));
    }
    if (sendmsg(socket_fd, &message, 0) != 1)
        fail("sendmsg");
}

// Read one byte per recvmsg so an unexpected right on the tail is visible.
// Account for each complete descriptor returned in the control buffer.
static int receive_record(int socket_fd, char tag, int *truncated) {
    int source = -1;
    int valid = 1;
    for (int part = 0; part < 2; part++) {
        union {
            struct cmsghdr alignment;
            char bytes[CMSG_SPACE(2 * sizeof(int))];
        } control = {0};
        char byte;
        struct iovec data = {&byte, 1};
        struct msghdr message = {.msg_iov = &data, .msg_iovlen = 1,
                                 .msg_control = control.bytes, .msg_controllen = sizeof(control.bytes)};
        ssize_t n = recvmsg(socket_fd, &message, 0);
        if (n < 0)
            fail("recvmsg");
        if (n == 0) {
            valid = 0;
            break;
        }
        if (message.msg_flags & MSG_CTRUNC)
            *truncated = 1;
        if (byte != (part ? '.' : tag) || (message.msg_flags & (MSG_TRUNC | MSG_CTRUNC)))
            valid = 0;
        if (message.msg_controllen > sizeof(control.bytes)) {
            valid = 0;
            message.msg_controllen = sizeof(control.bytes);
        }
        for (struct cmsghdr *h = CMSG_FIRSTHDR(&message); h; h = CMSG_NXTHDR(&message, h)) {
            // A truncated header may describe the original payload. Only
            // complete integers inside the returned prefix belong to us.
            size_t available = message.msg_controllen - ((char *)h - control.bytes);
            if (h->cmsg_len < CMSG_LEN(0) || available < CMSG_LEN(0)) {
                valid = 0;
                break;
            }
            if (h->cmsg_len > available) {
                valid = 0;
                h->cmsg_len = available;
            }
            if (h->cmsg_level != SOL_SOCKET || h->cmsg_type != SCM_RIGHTS) {
                valid = 0;
                continue;
            }
            size_t size = h->cmsg_len - CMSG_LEN(0);
            if (size != sizeof(int))
                valid = 0;
            for (size_t offset = 0; offset + sizeof(int) <= size; offset += sizeof(int)) {
                int fd;
                memcpy(&fd, CMSG_DATA(h) + offset, sizeof(fd));
                if (part || source >= 0) {
                    close(fd);
                    valid = 0;
                } else {
                    source = fd;
                }
            }
        }
    }
    if (!valid && source >= 0) {
        close(source);
        return -1;
    }
    return source;
}

// Queue both records before the first read. Check the association using two
// independent pipes, even when the consumer reads one byte at a time.
static int associated(void) {
    int channel[2];
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, channel))
        fail("socketpair");
    for (int i = 0; i < 2; i++) {
        int witness[2];
        if (pipe(witness))
            fail("pipe");
        send_byte(witness[1], 'A' + i);
        close(witness[1]);
        send_fragment(channel[0], 'A' + i, witness[0], 1);
        send_byte(channel[0], '.');
        close(witness[0]);
    }
    close(channel[0]);
    int matched = 1;
    int truncated = 0;
    for (int i = 0; i < 2; i++) {
        int fd = receive_record(channel[1], 'A' + i, &truncated);
        char byte;
        if (fd < 0 || read(fd, &byte, 1) != 1 || byte != 'A' + i)
            matched = 0;
        if (fd >= 0)
            close(fd);
    }
    close(channel[1]);
    return matched;
}

// After refusal and teardown, EOF on a nonblocking pipe witnesses the
// release of the last write reference. Report it separately from rejection.
static void refusal(const char *name, int count, int tail_rights) {
    int channel[2], witness[2];
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, channel) || pipe(witness) ||
        fcntl(witness[0], F_SETFL, O_NONBLOCK))
        fail("refusal setup");
    send_fragment(channel[0], 'X', witness[1], count);
    if (tail_rights >= 0)
        send_fragment(channel[0], '.', witness[1], tail_rights);
    close(witness[1]);
    close(channel[0]);
    int truncated = 0;
    int fd = receive_record(channel[1], 'X', &truncated);
    if (fd >= 0)
        close(fd);
    close(channel[1]);
    char byte;
    ssize_t remaining = read(witness[0], &byte, 1);
    if (remaining < 0 && errno != EAGAIN)
        fail("cleanup witness");
    close(witness[0]);
    printf(",\"%s\":{\"rejected\":%d,\"pipe_eof\":%d,\"ctrunc\":%d}",
           name, fd < 0, remaining == 0, truncated);
}

// A disposable single-threaded receiver has no concurrent spawn. Check the
// last writer after it exits, including any rights outside the visible prefix.
static void isolated_refusal(void) {
    int channel[2], witness[2];
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, channel) || pipe(witness) ||
        fcntl(witness[0], F_SETFL, O_NONBLOCK))
        fail("isolated refusal setup");
    pid_t child = fork();
    if (child < 0)
        fail("fork receiver");
    if (!child) {
        alarm(5);
        close(channel[0]);
        close(witness[0]);
        close(witness[1]);
        int truncated = 0;
        int fd = receive_record(channel[1], 'X', &truncated);
        close(channel[1]);
        _exit(fd < 0 && truncated ? 0 : 1);
    }
    close(channel[1]);
    send_fragment(channel[0], 'X', witness[1], 8);
    send_byte(channel[0], '.');
    close(witness[1]);
    close(channel[0]);
    int status;
    if (waitpid(child, &status, 0) != child || !WIFEXITED(status))
        invalid("isolated receiver failed");
    char byte;
    ssize_t remaining = read(witness[0], &byte, 1);
    if (remaining < 0 && errno != EAGAIN)
        fail("isolated cleanup witness");
    close(witness[0]);
    printf(",\"isolated_overflow\":{\"rejected_truncated\":%d,\"pipe_eof_after_exit\":%d}",
           WEXITSTATUS(status) == 0, remaining == 0);
}

// Each source has a retained producer and an independently opened reader.
// Remove the name before transferring anything. The regular file is a
// mutable control for the POSIX shared-memory experiment.
static void produce(int socket_fd, int shared, size_t size) {
    char name[32];
    int writer, reader;
    if (shared) {
        snprintf(name, sizeof(name), "/sophia-%08x", arc4random());
        writer = shm_open(name, O_RDWR | O_CREAT | O_EXCL, 0600);
        if (writer < 0) {
            int error = errno;
            send_byte(socket_fd, 'U');
            if (write(socket_fd, &error, sizeof(error)) != sizeof(error))
                fail("shm errno");
            return;
        }
        reader = shm_open(name, O_RDONLY, 0);
        if (shm_unlink(name))
            fail("shm_unlink");
    } else {
        strcpy(name, "/tmp/sophia-src.XXXXXX");
        writer = mkstemp(name);
        if (writer < 0)
            fail("mkstemp");
        reader = open(name, O_RDONLY);
        if (unlink(name))
            fail("unlink");
    }
    if (reader < 0 || ftruncate(writer, size))
        fail("source setup");
    char *memory = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_SHARED, writer, 0);
    if (memory == MAP_FAILED)
        fail("producer mmap");
    memory[0] = 'A';
    send_byte(socket_fd, 'R');
    send_fragment(socket_fd, shared ? 'S' : 'F', reader, 1);
    send_byte(socket_fd, '.');
    close(reader);
    expect_byte(socket_fd, 'A');
    memory[0] = 'B';
    send_byte(socket_fd, 'B');
    expect_byte(socket_fd, 'D');
    munmap(memory, size);
    int grow = ftruncate(writer, size * 2) == 0;
    int shrink = ftruncate(writer, 0) == 0;
    send_byte(socket_fd, grow ? '1' : '0');
    send_byte(socket_fd, shrink ? '1' : '0');
    close(writer);
}

static int read_flag(int socket_fd) {
    char byte;
    if (read(socket_fd, &byte, 1) != 1 || (byte != '0' && byte != '1'))
        invalid("expected a flag");
    return byte == '1';
}

static void inspect_source(int socket_fd, int shared, size_t size) {
    const char *kind = shared ? "shm" : "file";
    char state;
    if (read(socket_fd, &state, 1) != 1)
        fail("source status");
    if (state == 'U') {
        int error;
        if (recv(socket_fd, &error, sizeof(error), MSG_WAITALL) != sizeof(error))
            fail("source error");
        printf("\"%s\":{\"open_errno\":%d},", kind, error);
        return;
    }
    int truncated = 0;
    int fd = receive_record(socket_fd, shared ? 'S' : 'F', &truncated);
    if (state != 'R' || fd < 0)
        invalid("expected one source descriptor");
    int flags = fcntl(fd, F_GETFD);
    int copy = dup(fd);
    struct stat info;
    if (flags < 0 || copy < 0 || fstat(fd, &info))
        fail("received source");
    if (info.st_size != (off_t)size)
        invalid("unexpected source size");
    close(fd);
    char *memory = mmap(NULL, size, PROT_READ, MAP_SHARED, copy, 0);
    if (memory == MAP_FAILED)
        fail("reader mmap");
    if (memory[0] != 'A')
        invalid("unexpected initial source byte");
    send_byte(socket_fd, 'A');
    expect_byte(socket_fd, 'B');
    int changed = memory[0] == 'B';
    int upgraded = mprotect(memory, size, PROT_READ | PROT_WRITE) == 0;
    munmap(memory, size);
    void *writable = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_SHARED, copy, 0);
    if (writable != MAP_FAILED)
        munmap(writable, size);
    int wrote = pwrite(copy, "C", 1, 0) == 1;
    int resized = ftruncate(copy, size * 2) == 0;
    close(copy);
    send_byte(socket_fd, 'D');
    int grow = read_flag(socket_fd);
    int shrink = read_flag(socket_fd);
    printf("\"%s\":{\"cloexec\":%d,\"regular\":%d,\"producer_change_visible\":%d,"
           "\"reader_upgrade\":%d,\"reader_map_write\":%d,\"reader_write\":%d,"
           "\"reader_resize\":%d,\"producer_grow\":%d,\"producer_shrink\":%d},",
           kind, !!(flags & FD_CLOEXEC), !!S_ISREG(info.st_mode), changed,
           upgraded, writable != MAP_FAILED, wrote, resized, grow, shrink);
}

static kern_return_t task_token(mach_port_t task, audit_token_t *token) {
    mach_msg_type_number_t count = TASK_AUDIT_TOKEN_COUNT;
    kern_return_t result = task_info(task, TASK_AUDIT_TOKEN, (task_info_t)token, &count);
    if (result == KERN_SUCCESS && count != TASK_AUDIT_TOKEN_COUNT)
        invalid("unexpected audit token size");
    return result;
}

static void connect_child(const struct sockaddr_un *address, size_t size) {
    alarm(12);
    int client = socket(AF_UNIX, SOCK_STREAM, 0);
    if (client < 0 || connect(client, (const struct sockaddr *)address, sizeof(*address)))
        fail("connect");
    // This self-report is a fixture cross-check, never a credential.
    audit_token_t token = {0};
    send_byte(client, task_token(mach_task_self(), &token) == KERN_SUCCESS ? '1' : '0');
    if (write(client, &token, sizeof(token)) != sizeof(token))
        fail("send reference");
    expect_byte(client, 'G');
    produce(client, 0, size);
    expect_byte(client, 'S');
    produce(client, 1, size);
    close(client);
    _exit(0);
}

// The supervisor owns this unreaped child. Query its task name directly,
// independently of both the path connector and the child's self-report.
static int matches_live_child(int peer, pid_t child, mach_port_t task) {
    audit_token_t expected, actual;
    socklen_t length = sizeof(actual);
    siginfo_t status = {0};
    return MACH_PORT_VALID(task) && task_token(task, &expected) == KERN_SUCCESS &&
           !getsockopt(peer, SOL_LOCAL, LOCAL_PEERTOKEN, &actual, &length) &&
           length == sizeof(actual) && !memcmp(&expected, &actual, sizeof(actual)) &&
           !waitid(P_PID, child, &status, WEXITED | WNOHANG | WNOWAIT) && status.si_pid == 0;
}

static void observe_child(int peer, pid_t child, size_t size) {
    pid_t pid = -1;
    socklen_t length = sizeof(pid);
    int pid_error = getsockopt(peer, SOL_LOCAL, LOCAL_PEERPID, &pid, &length) ? errno : 0;
    int pid_matches = !pid_error && length == sizeof(pid) && pid == child;
    uid_t uid;
    gid_t gid;
    int credentials = getpeereid(peer, &uid, &gid) == 0 && uid == geteuid() && gid == getegid();
    audit_token_t token, reference;
    length = sizeof(token);
    int token_error = getsockopt(peer, SOL_LOCAL, LOCAL_PEERTOKEN, &token, &length) ? errno : 0;
    int reference_ok = read_flag(peer);
    if (recv(peer, &reference, sizeof(reference), MSG_WAITALL) != sizeof(reference))
        fail("receive reference");
    int token_matches = !token_error && length == sizeof(token) && reference_ok &&
                        memcmp(&token, &reference, sizeof(token)) == 0;

    // Register against the known, unreaped child, independently of socket EOF.
    int queue = kqueue();
    struct kevent event;
    EV_SET(&event, child, EVFILT_PROC, EV_ADD | EV_ONESHOT, NOTE_EXIT, 0, NULL);
    int watch_error = queue < 0 || kevent(queue, &event, 1, NULL, 0, NULL) < 0 ? errno : 0;
    mach_port_t task = MACH_PORT_NULL;
    kern_return_t lookup = task_name_for_pid(mach_task_self(), child, &task);
    if (lookup != KERN_SUCCESS)
        task = MACH_PORT_NULL;
    int initial = matches_live_child(peer, child, task);
    // Same uid and gid, different task. Use the socket's actual peer token.
    int other = matches_live_child(peer, child, mach_task_self());
    send_byte(peer, 'G');
    inspect_source(peer, 0, size);
    // The sender waits for the next acknowledgement while the check runs.
    int recheck = matches_live_child(peer, child, task);
    send_byte(peer, 'S');
    inspect_source(peer, 1, size);
    char byte;
    int eof = read(peer, &byte, 1) == 0;
    struct timespec timeout = {.tv_sec = 2};
    int exited = !watch_error && kevent(queue, NULL, 0, &event, 1, &timeout) == 1 &&
                 event.filter == EVFILT_PROC && event.ident == (uintptr_t)child &&
                 !(event.flags & EV_ERROR) && (event.fflags & NOTE_EXIT);
    if (queue >= 0)
        close(queue);
    siginfo_t exit_info = {0};
    int observed = !waitid(P_PID, child, &exit_info, WEXITED | WNOWAIT) &&
                   exit_info.si_pid == child;
    int stale = matches_live_child(peer, child, task);
    if (MACH_PORT_VALID(task))
        mach_port_deallocate(mach_task_self(), task);
    printf("\"supervisor\":{\"task_name_kr\":%d,\"initial\":%d,\"recheck\":%d,"
           "\"other_matched\":%d,\"observed_exit\":%d,\"stale_matched\":%d},",
           lookup, initial, recheck, other, observed, stale);
    int status;
    if (waitpid(child, &status, 0) != child)
        fail("waitpid");
    if (!WIFEXITED(status) || WEXITSTATUS(status))
        invalid("producer did not exit successfully");
    length = sizeof(pid);
    int retained = !getsockopt(peer, SOL_LOCAL, LOCAL_PEERPID, &pid, &length) &&
                   length == sizeof(pid) && pid == child;
    printf("\"peer\":{\"pid_errno\":%d,\"child_pid\":%d,\"credentials\":%d,"
           "\"token_errno\":%d,\"reference_available\":%d,\"token_matches\":%d,"
           "\"watch_errno\":%d,\"exit_event\":%d,\"eof\":%d,\"pid_after_exit\":%d},",
           pid_error, pid_matches, credentials, token_error, reference_ok, token_matches,
           watch_error, exited, eof, retained);
}

// Use the same tight BGRA extent as one scene output. Check the rounded
// tail separately so padding cannot masquerade as part of the image.
enum { IMAGE_BYTES = 640 * 360 * 4 };

static void read_view(int channel, vm_address_t view, vm_size_t size) {
    alarm(10);
    expect_byte(channel, 'D');
    const unsigned char *bytes = (const unsigned char *)view;
    int original = 1, updated = 1, clean = 1;
    for (vm_size_t i = 0; i < IMAGE_BYTES; i++) {
        original &= bytes[i] == 'A';
        updated &= bytes[i] == 'B';
    }
    for (vm_size_t i = IMAGE_BYTES; i < size; i++)
        clean &= bytes[i] == 0;
    int upgrade = vm_protect(mach_task_self(), view, size, FALSE, VM_PROT_DEFAULT);
    send_byte(channel, original ? '1' : '0');
    send_byte(channel, updated ? '1' : '0');
    send_byte(channel, clean ? '1' : '0');
    send_byte(channel, upgrade == KERN_SUCCESS ? '1' : '0');
    _exit(0);
}

// The reader inherits only the read-only view. No Mach port crosses a
// public endpoint. Compare a snapshot with a live view of the same pattern.
static void memory_entry(const char *kind, vm_prot_t mode, vm_size_t page) {
    mach_port_t self = mach_task_self();
    vm_size_t size = (IMAGE_BYTES + page - 1) / page * page;
    vm_address_t producer = 0;
    if (vm_allocate(self, &producer, size, VM_FLAGS_ANYWHERE) ||
        vm_inherit(self, producer, size, VM_INHERIT_NONE))
        invalid("VM source allocation");
    memset((void *)producer, 'A', IMAGE_BYTES);
    memory_object_size_t extent = size;
    mach_port_t entry = MACH_PORT_NULL;
    kern_return_t created = mach_make_memory_entry_64(self, &extent, producer,
                                                      mode | VM_PROT_READ, &entry, MACH_PORT_NULL);
    printf("\"%s\":{\"create_kr\":%d,\"bytes\":%llu,\"image_bytes\":%d",
           kind, created, (unsigned long long)extent, IMAGE_BYTES);
    if (created != KERN_SUCCESS) {
        vm_deallocate(self, producer, size);
        printf("},");
        return;
    }
    vm_address_t view = 0, extra = 0;
    kern_return_t mapped = vm_map(self, &view, size, 0, VM_FLAGS_ANYWHERE, entry, 0,
                                  FALSE, VM_PROT_READ, VM_PROT_READ, VM_INHERIT_SHARE);
    kern_return_t larger = vm_map(self, &extra, size + page, 0, VM_FLAGS_ANYWHERE, entry, 0,
                                  FALSE, VM_PROT_READ, VM_PROT_READ, VM_INHERIT_NONE);
    if (larger == KERN_SUCCESS)
        vm_deallocate(self, extra, size + page);
    extra = 0;
    kern_return_t writable = vm_map(self, &extra, size, 0, VM_FLAGS_ANYWHERE, entry, 0,
                                    FALSE, VM_PROT_DEFAULT, VM_PROT_DEFAULT, VM_INHERIT_NONE);
    if (writable == KERN_SUCCESS)
        vm_deallocate(self, extra, size);
    mach_port_deallocate(self, entry);
    printf(",\"read_kr\":%d,\"oversize_kr\":%d,\"write_kr\":%d", mapped, larger, writable);
    if (mapped != KERN_SUCCESS) {
        vm_deallocate(self, producer, size);
        printf("},");
        return;
    }
    if (extent != size || memcmp((void *)producer, (void *)view, size))
        invalid("unexpected initial Mach entry");

    int pair[2];
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, pair))
        fail("Mach reader channel");
    pid_t child = fork();
    if (child < 0)
        fail("fork reader");
    if (child == 0) {
        close(pair[0]);
        read_view(pair[1], view, size);
    }
    close(pair[1]);
    memset((void *)producer, 'B', IMAGE_BYTES);
    if (vm_deallocate(self, producer, size) || vm_deallocate(self, view, size))
        invalid("VM source release");
    send_byte(pair[0], 'D');
    int original = read_flag(pair[0]);
    int updated = read_flag(pair[0]);
    int clean = read_flag(pair[0]);
    int upgrade = read_flag(pair[0]);
    close(pair[0]);
    int status;
    if (waitpid(child, &status, 0) != child || !WIFEXITED(status) || WEXITSTATUS(status))
        invalid("Mach reader failed");
    printf(",\"original\":%d,\"updated\":%d,\"zero_padding\":%d,\"reader_upgrade\":%d},",
           original, updated, clean, upgrade);
}

int send_frames(void);
void transfer_frames(const char *executable);

int main(int argc, char **argv) {
    alarm(20);
    signal(SIGPIPE, SIG_IGN);
    if (argc == 2 && !strcmp(argv[1], "--send-frames"))
        return send_frames();
    if (argc != 1)
        invalid("unexpected arguments");
    struct utsname host;
    if (uname(&host))
        fail("uname");
    int pair[2];
    int seq_error = 0;
    if (socketpair(AF_UNIX, SOCK_SEQPACKET, 0, pair) == 0) {
        close(pair[0]);
        close(pair[1]);
    } else {
        seq_error = errno;
    }
    char directory[] = "/tmp/sophia-peer.XXXXXX";
    if (!mkdtemp(directory))
        fail("mkdtemp");
    struct sockaddr_un address = {.sun_len = sizeof(address), .sun_family = AF_UNIX};
    snprintf(address.sun_path, sizeof(address.sun_path), "%s/listener", directory);
    int listener = socket(AF_UNIX, SOCK_STREAM, 0);
    if (listener < 0 || bind(listener, (struct sockaddr *)&address, sizeof(address)) ||
        listen(listener, 1)) {
        int error = errno;
        unlink(address.sun_path);
        rmdir(directory);
        errno = error;
        fail("listen");
    }
    size_t size = getpagesize();
    pid_t child = fork();
    if (child == 0) {
        close(listener);
        connect_child(&address, size);
    }
    int peer = child < 0 ? -1 : accept(listener, NULL, NULL);
    int error = errno;
    close(listener);
    unlink(address.sun_path);
    rmdir(directory);
    if (peer < 0) {
        errno = error;
        fail(child < 0 ? "fork" : "accept");
    }
    printf("{\"kernel\":\"%s\",\"machine\":\"%s\",\"seqpacket_errno\":%d,",
           host.release, host.machine, seq_error);
    observe_child(peer, child, size);
    close(peer);
    memory_entry("mach_share", MAP_MEM_VM_SHARE, size);
    memory_entry("mach_copy", MAP_MEM_VM_COPY, size);
    transfer_frames(argv[0]);
    printf("\"stream\":{\"associated\":%d", associated());
    refusal("missing", 0, 0);
    refusal("extra", 2, 0);
    refusal("late", 0, 1);
    refusal("partial", 1, -1);
    isolated_refusal();
    // Run truncation last so any unaccounted reference dies with the probe.
    refusal("overflow", 8, 0);
    puts("}}");
    return 0;
}
