/* Boot only as PID 1 in a disposable initramfs. No host mounts, disks,
 * external connections or delegation to the SDK under test. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <grp.h>
#include <mqueue.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mount.h>
#include <sys/prctl.h>
#include <sys/reboot.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <unistd.h>

#define ROOT "/cg/lab"
#define SELF ROOT "/session"
#define SERVICE "/admit"
#define PEER_MAX (32 * 1024 * 1024)
#define CHECK(x) do { if (!(x)) { \
    dprintf(2, "guest failure line=%d errno=%d %s\n", __LINE__, errno, #x); \
    if (getpid() == 1) reboot(RB_POWER_OFF); \
    _exit(70); } } while (0)

static void put(const char *path, const char *text)
{
    int fd = open(path, O_WRONLY | O_CLOEXEC);
    CHECK(fd >= 0 && write(fd, text, strlen(text)) == (ssize_t)strlen(text));
    CHECK(close(fd) == 0);
}

static long value(const char *path, const char *key)
{
    char line[256];
    long n = -1;
    FILE *file = fopen(path, "r");
    CHECK(file);
    while (fgets(line, sizeof line, file)) {
        if (!strncmp(line, key, strlen(key))) {
            CHECK(sscanf(line + strlen(key), "%ld", &n) == 1);
            break;
        }
    }
    CHECK(fclose(file) == 0 && n >= 0);
    return n;
}

static void limits(const char *dir, const char *tasks, const char *bytes)
{
    CHECK(mkdir(dir, 0755) == 0 && chdir(dir) == 0);
    put("pids.max", tasks);
    put("memory.max", bytes);
    put("memory.swap.max", "0");
    CHECK(value("pids.max", "") == atol(tasks));
    CHECK(value("memory.max", "") == atol(bytes));
    CHECK(value("memory.swap.max", "") == 0);
    CHECK(value("cgroup.events", "populated ") == 0);
}

static void usage(const char *stage)
{
    printf("sample %s tasks=%ld current=%ld peak=%ld kernel=%ld sock=%ld swap=%ld\n",
           stage, value("pids.current", ""), value("memory.current", ""),
           value("memory.peak", ""), value("memory.stat", "kernel "),
           value("memory.stat", "sock "), value("memory.swap.current", ""));
    CHECK(value("memory.events", "max ") == 0);
    CHECK(value("memory.events", "oom ") == 0);
    CHECK(value("memory.events", "oom_kill ") == 0);
    CHECK(value("memory.swap.current", "") == 0);
}

static void ordinary(void)
{
    struct rlimit lock = {1048576, 1048576};
    CHECK(chdir("/") == 0 && setrlimit(RLIMIT_MEMLOCK, &lock) == 0);
    CHECK(setgroups(0, NULL) == 0 && setgid(1000) == 0 && setuid(1000) == 0);
    CHECK(prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0);
}

static pid_t wait_for(pid_t pid)
{
    int status;
    pid_t result = waitpid(pid, &status, WNOHANG);
    CHECK(result == 0 || (result == pid && WIFEXITED(status) && WEXITSTATUS(status) == 0));
    return result;
}

static void empty(void)
{
    for (int i = 0; i < 30000 && (value("cgroup.events", "populated ") ||
            value("pids.current", "")); i++)
        usleep(1000);
    CHECK(value("pids.current", "") == 0 && value("cgroup.events", "populated ") == 0);
}

/* The two children deliberately share one writer. A launcher that
 * observes only the first leaf will miss both the queued payload and
 * the surviving process. These controls run outside the SDK subtree. */
static int socket_bytes(int fd, int option)
{
    int bytes;
    socklen_t n = sizeof bytes;
    CHECK(getsockopt(fd, SOL_SOCKET, option, &bytes, &n) == 0);
    CHECK(n == sizeof bytes && bytes > 0);
    return bytes;
}

static void send_number(int fd, int n)
{
    CHECK(write(fd, &n, sizeof n) == (ssize_t)sizeof n);
}

static int number(int fd)
{
    int n;
    CHECK(read(fd, &n, sizeof n) == (ssize_t)sizeof n);
    return n;
}

/* Match the resident listener in this x86-64 guest. No buffer tuning,
 * copied writers or auxiliary data. Only the test observer drains bytes
 * sent before accept. Session would reject them at its initial peek. */
#ifndef SO_PASSRIGHTS
#define SO_PASSRIGHTS 83
#endif
static void no_rights(int fd)
{
    int enabled = -1;
    socklen_t n = sizeof enabled;
    CHECK(getsockopt(fd, SOL_SOCKET, SO_PASSRIGHTS, &enabled, &n) == 0);
    int flags = fcntl(fd, F_GETFD);
    CHECK(n == sizeof enabled && !enabled && flags >= 0 && (flags & FD_CLOEXEC));
}

static void listener_control(size_t chunk, int pending)
{
    const struct sockaddr_un path = { .sun_family = AF_UNIX, .sun_path = "/tmp/pixel-v1.sock" };
    const int flags = SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC;
    const int off = 0;
    char leaf[64], data[32768];
    CHECK(chunk <= sizeof data);
    snprintf(leaf, sizeof leaf, "/cg/listener-%zu-%d", chunk, pending);
    limits(leaf, "1", "33554432");
    int report[2];
    CHECK(socketpair(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, report) == 0);
    int listener = socket(AF_UNIX, flags, 0);
    CHECK(listener >= 0);
    CHECK(setsockopt(listener, SOL_SOCKET, SO_PASSRIGHTS, &off, sizeof off) == 0);
    int receive = socket_bytes(listener, SO_RCVBUF);
    CHECK(bind(listener, (const void *)&path, sizeof path) == 0);
    CHECK(chown(path.sun_path, 1000, 1000) == 0 && chmod(path.sun_path, 0600) == 0);
    CHECK(listen(listener, 0) == 0);
    no_rights(listener);
    pid_t child = fork();
    CHECK(child >= 0);
    if (!child) {
        CHECK(close(listener) == 0 && close(report[0]) == 0);
        put("cgroup.procs", "0");
        ordinary();
        int fd = socket(AF_UNIX, flags, 0);
        CHECK(fd >= 0 && connect(fd, (const void *)&path, sizeof path) == 0);
        send_number(report[1], getpid());
        CHECK(number(report[1]) == 1);
        int total = 0, outq = -1;
        memset(data, 0x35, sizeof data);
        for (;;) {
            ssize_t n = write(fd, data, chunk);
            if (n < 0 && errno == EAGAIN) break;
            CHECK(n > 0 && total < 4 * 1024 * 1024);
            total += (int)n;
        }
        CHECK(ioctl(fd, TIOCOUTQ, &outq) == 0);
        send_number(report[1], socket_bytes(fd, SO_SNDBUF));
        send_number(report[1], total);
        send_number(report[1], outq);
        CHECK(number(report[1]) == 2 && close(fd) == 0);
        _exit(0);
    }
    CHECK(close(report[1]) == 0 && number(report[0]) == child);
    CHECK(value("cgroup.procs", "") == child);
    int peer = -1;
    if (!pending) {
        peer = accept4(listener, NULL, NULL, SOCK_CLOEXEC | SOCK_NONBLOCK);
        CHECK(peer >= 0 && close(listener) == 0 && unlink(path.sun_path) == 0);
        CHECK(recv(peer, data, 1, MSG_PEEK) == -1 && errno == EAGAIN);
    }
    send_number(report[0], 1);
    int sendbuf = number(report[0]), queued = number(report[0]), outq = number(report[0]);
    CHECK(queued > 0 && outq >= queued);
    usage("listener-full");
    send_number(report[0], 2);
    while (!wait_for(child)) usleep(1000);
    empty();
    usage("listener-end");
    CHECK(value("pids.peak", "") == 1 && close(report[0]) == 0);
    if (pending) {
        peer = accept4(listener, NULL, NULL, SOCK_CLOEXEC | SOCK_NONBLOCK);
        CHECK(peer >= 0 && close(listener) == 0 && unlink(path.sun_path) == 0);
    }
    no_rights(peer);
    struct ucred identity;
    socklen_t n = sizeof identity;
    CHECK(getsockopt(peer, SOL_SOCKET, SO_PEERCRED, &identity, &n) == 0);
    CHECK(n == sizeof identity && identity.pid == child && identity.uid == 1000);
    CHECK(socket_bytes(peer, SO_RCVBUF) == receive);
    int unread = 0, drained = 0;
    CHECK(ioctl(peer, FIONREAD, &unread) == 0 && unread == queued);
    while (drained < queued) {
        ssize_t got = read(peer, data, sizeof data);
        CHECK(got > 0);
        for (ssize_t i = 0; i < got; i++) CHECK(data[i] == 0x35);
        drained += (int)got;
    }
    CHECK(drained == queued && read(peer, data, 1) == 0 && close(peer) == 0);
    printf("listener phase=%s chunk=%zu pid=%d rcvbuf=%d sndbuf=%d queued=%d "
           "outq=%d unread=%d drained=%d rights=0 peak_tasks=1 eof=1\n",
           pending ? "pending" : "accepted", chunk, child, receive, sendbuf,
           queued, outq, unread, drained);
}

static void stream_control(size_t chunk)
{
    int stream[2], control[2][2];
    pid_t child[2];
    char leaf[2][64], data[8192];
    memset(data, 0x35, sizeof data);
    CHECK(socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC | SOCK_NONBLOCK, 0, stream) == 0);
    int receive = socket_bytes(stream[0], SO_RCVBUF);
    for (int i = 0; i < 2; i++) {
        CHECK(socketpair(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, control[i]) == 0);
        snprintf(leaf[i], sizeof leaf[i], "/cg/stream-%zu-%d", chunk, i);
        limits(leaf[i], "1", "33554432");
    }
    for (int i = 0; i < 2; i++) {
        child[i] = fork();
        CHECK(child[i] >= 0);
        if (child[i]) continue;
        int fd = control[i][1];
        CHECK(close(control[i][0]) == 0 && close(control[1-i][0]) == 0);
        CHECK(close(control[1-i][1]) == 0 && close(stream[0]) == 0);
        CHECK(chdir(leaf[i]) == 0);
        put("cgroup.procs", "0");
        ordinary();
        send_number(fd, getpid());
        CHECK(number(fd) == 1);
        if (i == 0) {
            int request = 262144;
            CHECK(setsockopt(stream[1], SOL_SOCKET, SO_SNDBUF, &request, sizeof request) == 0);
            send_number(fd, socket_bytes(stream[1], SO_SNDBUF));
            int total = 0;
            for (;;) {
                ssize_t n = write(stream[1], data, chunk);
                if (n < 0 && errno == EAGAIN) break;
                CHECK(n > 0 && total < 4 * 1024 * 1024);
                total += (int)n;
            }
            send_number(fd, total);
        } else {
            CHECK(write(stream[1], "Z", 1) == 1);
            CHECK(shutdown(stream[1], SHUT_WR) == 0);
            send_number(fd, getpid());
        }
        CHECK(number(fd) == 2 && close(stream[1]) == 0);
        _exit(0);
    }
    CHECK(close(stream[1]) == 0);
    int first = control[0][0], copy = control[1][0];
    for (int i = 0; i < 2; i++) {
        CHECK(close(control[i][1]) == 0 && number(control[i][0]) == child[i]);
        CHECK(chdir(leaf[i]) == 0 && value("cgroup.procs", "") == child[i]);
    }
    printf("stream chunk=%zu first=%d copy=%d\n", chunk, child[0], child[1]);
    CHECK(chdir(leaf[0]) == 0);
    usage("stream-ready");
    send_number(first, 1);
    int sendbuf = number(first);
    int queued = number(first);
    CHECK(queued > 0 && socket_bytes(stream[0], SO_RCVBUF) == receive);
    usage("stream-full");
    send_number(first, 2);
    while (!wait_for(child[0])) usleep(1000);
    empty();
    usage("stream-first-end");
    int drained = 0;
    while (drained < queued) {
        ssize_t n = read(stream[0], data, sizeof data);
        CHECK(n > 0);
        for (ssize_t i = 0; i < n; i++) CHECK(data[i] == 0x35);
        drained += (int)n;
    }
    CHECK(drained == queued && read(stream[0], data, 1) == -1 && errno == EAGAIN);
    CHECK(chdir(leaf[1]) == 0 && value("cgroup.procs", "") == child[1]);
    send_number(copy, 1);
    CHECK(number(copy) == child[1]);
    CHECK(read(stream[0], data, 1) == 1 && data[0] == 'Z');
    CHECK(read(stream[0], data, 1) == 0 && wait_for(child[1]) == 0);
    usage("stream-eof");
    send_number(copy, 2);
    while (!wait_for(child[1])) usleep(1000);
    empty();
    usage("stream-copy-end");
    CHECK(close(first) == 0 && close(copy) == 0 && close(stream[0]) == 0);
    printf("stream done rcvbuf=%d sndbuf=%d queued=%d drained=%d marker=1 eof_live=1\n",
           receive, sendbuf, queued, drained);
}

/* Exercise task enforcement separately from the ordinary SDKs. All four
 * threads have a message to send. Only two fit until the owner drains. */
static mqd_t writer;
static pthread_barrier_t barrier;
static void *send_chunk(void *arg)
{
    char data[8192] = {0};
    data[0] = (char)(long)arg;
    int result = pthread_barrier_wait(&barrier);
    CHECK(result == 0 || result == PTHREAD_BARRIER_SERIAL_THREAD);
    CHECK(mq_send(writer, data, sizeof data, 0) == 0);
    return NULL;
}

static void task_control(void)
{
    limits(ROOT "/control", "4", "33554432");
    int go[2];
    CHECK(pipe(go) == 0);
    struct mq_attr attr = { .mq_maxmsg = 2, .mq_msgsize = 8192 };
    mqd_t reader = mq_open("/test", O_CREAT | O_RDONLY | O_EXCL, 0600, &attr);
    CHECK(reader >= 0);
    writer = mq_open("/test", O_WRONLY);
    CHECK(writer >= 0 && mq_unlink("/test") == 0);
    pid_t pid = fork();
    CHECK(pid >= 0);
    if (!pid) {
        put("cgroup.procs", "0");
        ordinary();
        CHECK(close(go[0]) == 0 && mq_close(reader) == 0);
        CHECK(pthread_barrier_init(&barrier, NULL, 4) == 0);
        pthread_t thread[4];
        for (long i = 0; i < 3; i++)
            CHECK(pthread_create(&thread[i], NULL, send_chunk, (void *)i) == 0);
        CHECK(pthread_create(&thread[3], NULL, send_chunk, NULL) == EAGAIN);
        CHECK(write(go[1], "G", 1) == 1);
        send_chunk((void *)3L);
        for (int i = 0; i < 3; i++)
            CHECK(pthread_join(thread[i], NULL) == 0);
        _exit(0);
    }
    char buf[8192];
    CHECK(close(go[1]) == 0 && mq_close(writer) == 0);
    CHECK(read(go[0], buf, 1) == 1 && buf[0] == 'G' && close(go[0]) == 0);
    do {
        usleep(1000);
        CHECK(mq_getattr(reader, &attr) == 0);
    } while (attr.mq_curmsgs != 2);
    CHECK(value("pids.peak", "") == 4 && value("pids.events", "max ") > 0);
    usage("control-full");
    unsigned mask = 0;
    for (int i = 0; i < 4; i++) {
        CHECK(mq_receive(reader, buf, sizeof buf, NULL) == (ssize_t)sizeof buf);
        CHECK((unsigned char)buf[0] < 4);
        mask |= 1u << buf[0];
    }
    CHECK(mask == 15 && mq_close(reader) == 0);
    while (!wait_for(pid)) usleep(1000);
    empty();
    usage("control-end");
    puts("control task_peak=4 fifth=EAGAIN depth=2 drained=32768 populated=0");
}

static const struct sockaddr_un address = { .sun_family = AF_UNIX, .sun_path = SERVICE };

/* The trusted stub keeps its PID, command pipes and arguments across exec.
 * PID 1 moves this stub before it lets any client code run. */
static void stub(int argc, char **argv)
{
    CHECK(getuid() == 1000 && getpid() > 1 && getppid() > 1);
    CHECK(!strcmp(argv[0], "/c") || !strcmp(argv[0], "/rust"));
    CHECK(argc == 1 || (argc == 2 && !strcmp(argv[1], "--frames")));
    int fd = socket(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0);
    CHECK(fd >= 0 && connect(fd, (const void *)&address, sizeof address) == 0);
    char ready;
    CHECK(read(fd, &ready, 1) == 1 && ready == 'G' && close(fd) == 0);
    argv[0] = !strcmp(argv[0], "/c") ? "/c-sdk" : "/rust-sdk";
    execv(argv[0], argv);
    _exit(71);
}

static unsigned serial;
static void admit(int listener, pid_t owner, const char *sdk)
{
    int fd = accept4(listener, NULL, NULL, SOCK_CLOEXEC);
    struct ucred peer;
    socklen_t size = sizeof peer;
    CHECK(fd >= 0 && getsockopt(fd, SOL_SOCKET, SO_PEERCRED, &peer, &size) == 0);
    CHECK(size == sizeof peer && peer.uid == 1000 && peer.pid > 1);
    char path[96], pid[32], leaf[64];
    snprintf(path, sizeof path, "/proc/%d/status", peer.pid);
    CHECK(value(path, "PPid:") == owner && value(path, "Threads:") == 1);
    snprintf(leaf, sizeof leaf, ROOT "/peer-%u", ++serial);
    limits(leaf, "4", "33554432");
    snprintf(pid, sizeof pid, "%d", peer.pid);
    put("cgroup.procs", pid);
    CHECK(value("pids.current", "") == 1 && value("cgroup.procs", "") == peer.pid);
    CHECK(value("pids.events", "max ") == 0);
    usage("peer-ready");
    CHECK(value("cgroup.events", "populated ") == 1);
    printf("start leaf=%u pid=%d owner=%d tasks=4 memory=%d\n", serial, peer.pid, owner, PEER_MAX);
    CHECK(write(fd, "G", 1) == 1 && close(fd) == 0);
    snprintf(path, sizeof path, "/proc/%d/exe", peer.pid);
    char image[96];
    for (;;) {
        ssize_t n = readlink(path, image, sizeof image - 1);
        CHECK(n > 0);
        image[n] = 0;
        if (!strcmp(image, sdk)) break;
        usleep(100);
    }
    CHECK(value("cgroup.procs", "") == peer.pid);
    printf("exec leaf=%u pid=%d sdk=%s\n", serial, peer.pid, image);
    usage("peer-exec");
    empty();
    CHECK(value("pids.max", "") == 4 && value("memory.max", "") == PEER_MAX);
    CHECK(value("pids.events", "max ") == 0);
    usage("peer-end");
    printf("end leaf=%u pid=%d task_peak=%ld populated=0\n", serial, peer.pid, value("pids.peak", ""));
}

static void run(int listener, const char *suite, const char *sdk, int frames)
{
    const char *name = frames
        ? "shell_component_connections::panel::tests::progress::peers::sdk_retained_frames"
        : "shell_component_connections::panel::tests::progress::peers::sdk_panel_with_window_and_neighbours";
    unsigned before = serial;
    printf("case suite=%s sdk=%s frames=%d\n", suite, sdk, frames);
    /* Keep libtest's partial writes off the serial channel until the
     * controller has finished recording this case's last SDK exit. */
    FILE *log = tmpfile();
    CHECK(log && chdir(SELF) == 0);
    pid_t owner = fork();
    CHECK(owner >= 0);
    if (!owner) {
        CHECK(dup2(fileno(log), STDOUT_FILENO) == STDOUT_FILENO);
        CHECK(fclose(log) == 0);
        put("cgroup.procs", "0");
        ordinary();
        CHECK(setenv("SOPHIA_PRIVATE_PANEL_PEER", sdk, 1) == 0);
        execl(suite, suite, "--ignored", "--exact", name, "--test-threads=1", (char *)NULL);
        _exit(72);
    }
    int status;
    pid_t done;
    while ((done = waitpid(owner, &status, WNOHANG)) == 0) {
        struct pollfd p = { .fd = listener, .events = POLLIN };
        int rc = poll(&p, 1, 10);
        CHECK(rc >= 0);
        if (rc) admit(listener, owner, !strcmp(sdk, "/c") ? "/c-sdk" : "/rust-sdk");
    }
    CHECK(done == owner && fseek(log, 0, SEEK_SET) == 0);
    char line[1024];
    while (fgets(line, sizeof line, log)) fputs(line, stdout);
    CHECK(!ferror(log) && fclose(log) == 0);
    CHECK(WIFEXITED(status) && WEXITSTATUS(status) == 0);
    CHECK(serial - before == (frames ? 1u : 3u));
    CHECK(chdir(SELF) == 0);
    empty();
    CHECK(value("pids.events", "max ") == 0);
    usage("session-end");
    CHECK(chdir(ROOT) == 0);
    empty();
    // The separate four-task control intentionally hit its own limit.
    CHECK(value("pids.events.local", "max ") == 0);
    usage("parent-end");
    puts("case complete");
}

int main(int argc, char **argv)
{
    if (getpid() != 1) stub(argc, argv);
    CHECK(getpid() == 1 && !strcmp(argv[0], "/init"));
    setbuf(stdout, NULL);
    CHECK(mount("proc", "/proc", "proc", 0, NULL) == 0);
    FILE *cmdline = fopen("/proc/cmdline", "r");
    char boot[256];
    CHECK(cmdline && fgets(boot, sizeof boot, cmdline) && fclose(cmdline) == 0);
    CHECK(strstr(boot, "sophia.t461=disposable"));
    CHECK(mount("devtmpfs", "/dev", "devtmpfs", 0, NULL) == 0);
    CHECK(mount("none", "/cg", "cgroup2", 0, NULL) == 0);
    CHECK(chmod("/tmp", 01777) == 0);
    put("/cg/cgroup.subtree_control", "+memory +pids");
    stream_control(1);
    stream_control(8192);
    for (int pending = 1; pending >= 0; pending--) {
        listener_control(1, pending);
        listener_control(8192, pending);
        listener_control(32768, pending);
    }
    limits(ROOT, "128", "536870912");
    put("cgroup.subtree_control", "+memory +pids");
    limits(SELF, "64", "402653184");
    task_control();
    int listener = socket(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0);
    CHECK(listener >= 0 && bind(listener, (const void *)&address, sizeof address) == 0);
    CHECK(chmod(SERVICE, 0666) == 0 && listen(listener, 1) == 0);
    const char *suites[] = { "/supplied", "/resident" };
    const char *peers[] = { "/c", "/rust" };
    for (unsigned i = 0; i < 2; i++)
        for (unsigned j = 0; j < 2; j++)
            for (int k = 0; k < 2; k++)
                run(listener, suites[i], peers[j], k);
    CHECK(serial == 16);
    puts("guest complete SDK launches=16 cases=8");
    reboot(RB_POWER_OFF);
    return 0;
}
