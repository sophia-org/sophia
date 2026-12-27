#ifndef SOPHIA_NAMESPACE_H
#define SOPHIA_NAMESPACE_H
#include <stddef.h>
#include <stdint.h>

#define SOPHIA_NS_DIRECTORY_ENV "SOPHIA_NAMESPACE_DIR"
#define SOPHIA_NS_DISCOVERY_FILE "discovery"
#define SOPHIA_NS_MAX_BYTES 131072u
#define SOPHIA_NS_MAX_ENDPOINTS 64u

enum sophia_ns_protocol { SOPHIA_NS_9P2000L = 1, SOPHIA_NS_X11 = 2 };
enum sophia_ns_availability { SOPHIA_NS_AVAILABLE = 1, SOPHIA_NS_WAITING = 2, SOPHIA_NS_RECOVERING = 3 };
struct sophia_ns_endpoint {
    char path[1024], interface[256];
    uint64_t service, generation;
    uint32_t version;
    enum sophia_ns_protocol protocol;
    enum sophia_ns_availability availability;
};
struct sophia_ns_discovery {
    uint64_t revision;
    size_t count;
    struct sophia_ns_endpoint endpoints[SOPHIA_NS_MAX_ENDPOINTS];
};

/* Passive visibility records, never credentials or operation grants.
 * Parse returns 0 or -1/EINVAL; output is unchanged on failure. No heap
 * allocation. Caller owns the bounded input and output storage. */
int sophia_ns_parse(struct sophia_ns_discovery *, const void *, size_t);
const struct sophia_ns_endpoint *sophia_ns_find(const struct sophia_ns_discovery *, const char *);

/* Linux: pin an absolute directory without following symlinks, read/validate
 * discovery, and return an owned CLOEXEC directory fd. The caller closes it.
 * At most MAX_BYTES+1 temporary bytes are allocated. Output is unchanged on
 * failure. No implicit environment access or process-wide chdir. */
int sophia_ns_open(const char *directory, struct sophia_ns_discovery *);
/* Nonblocking connect through a pinned socket inode. Returns an owned CLOEXEC
 * stream fd, or -1 with errno. Caller checks protocol/interface and performs
 * its authentication. Neither availability nor a successful connect grants
 * permission. Other platforms refuse ENOTSUP. */
int sophia_ns_connect(int directory_fd, const struct sophia_ns_discovery *, const char *path);
/* Owned nonblocking CLOEXEC seqpacket socket beside the advertised role.
 * Supply the checked endpoint leaf from the authenticated role's Channel.
 * The pinned namespace descriptor and discovery are borrowed. */
int sophia_ns_image_channel(int directory_fd, const struct sophia_ns_discovery *,
                            const char *role, const char *leaf);
/* Once after inspection attach, before the first file operation. Returns
 * an owned side fd for sophia_9p_local_begin after that round trip.
 * ENOENT keeps the admitted socket. Both arguments are borrowed. */
int sophia_ns_inspection_channel(int directory_fd, int stream);

struct sophia_9p_client;
struct sophia_9p_local;
/* Blocking worker call for a provisioned inspection stream that launch
 * authentication has just made ready: root its only fid, no tag outstanding,
 * room for a second fid. Without room for a third the socket is kept.
 * Borrows directory_fd, the client and root. local must be zeroed and stay at
 * a stable address. Where the build supports the local ring this opens the
 * side channel itself, walks and opens "snapshot" read-only on the socket,
 * then negotiates the switch to completion. A missing endpoint, an
 * unsupported build or a clean host refusal keeps the socket; there is no
 * transport flag. At most three seconds of CLOCK_MONOTONIC in total, the
 * switch's own deadline included. On 0, *snapshot is the open fid and
 * sophia_9p_local_active(local) reports the ring. While local->wire is set,
 * drive it as sophia_9p_local.h describes and end it before closing the
 * stream. Otherwise drive the client directly. ARGUMENT leaves the
 * connection unchanged. All failures set *snapshot to NOFID if supplied.
 * Retire the connection on any other failure. A refused initial walk or
 * open returns SOPHIA_9P_REMOTE. No wire number is placed in errno.
 * Nothing is replayed. */
int sophia_ns_inspection_open(int directory_fd, struct sophia_9p_client *, uint32_t root,
                              struct sophia_9p_local *, uint32_t *snapshot);
/* Once after portal-client authentication, open the read-only "api" fid.
 * Keep the launch relay alive. The same worker, ownership, deadline,
 * fallback and failure rules apply as for sophia_ns_inspection_open. */
int sophia_ns_portal_open(int directory_fd, struct sophia_9p_client *, uint32_t root,
                          struct sophia_9p_local *, uint32_t *api);

/* These variants also report the full Rlerror number on SOPHIA_9P_REMOTE.
 * Zero is a possible refusal. Use the return status to tell. On other
 * returns the number is cleared. Supply two distinct, non-null outputs. */
int sophia_ns_inspection_open_with_error(int directory_fd, struct sophia_9p_client *,
                                         uint32_t root, struct sophia_9p_local *,
                                         uint32_t *snapshot, uint32_t *remote_error);
int sophia_ns_portal_open_with_error(int directory_fd, struct sophia_9p_client *,
                                     uint32_t root, struct sophia_9p_local *,
                                     uint32_t *api, uint32_t *remote_error);

#define SOPHIA_NS_ISSUER_ENV "SOPHIA_GRANT_ISSUER_FD"
enum sophia_ns_operation { SOPHIA_NS_ISSUE=1, SOPHIA_NS_RENEW, SOPHIA_NS_REVOKE,
                           SOPHIA_NS_RESET, SOPHIA_NS_LIST };
struct sophia_ns_entry { uint64_t grant, lifetime; char recipe[65]; };
struct sophia_ns_result {
    int relay;
    uint64_t grant, lifetime;
    char directory[4096];
    size_t count;
    struct sophia_ns_entry grants[16];
};
/* Blocking worker calls, five seconds total. directory is borrowed from
 * sophia_ns_open. Issue takes a recipe, Renew/Revoke an ID. Supply NULL
 * and zero for unused arguments. Success returns 0. On Issue the caller
 * owns a nonblocking CLOEXEC relay for sophia_la_init. All other operations
 * return relay -1. Failure returns -1, leaves out untouched, never replays.
 * EACCES denied, ENOENT unknown, EAGAIN unavailable, EPROTO invalid result.
 * The first call consumes issuer on all exits. The second borrows it. */
int sophia_ns_provision(int directory, int issuer, enum sophia_ns_operation,
                        const char *recipe, uint64_t grant, struct sophia_ns_result *out);
int sophia_ns_provision_borrowed(int directory, int issuer, enum sophia_ns_operation,
                                 const char *recipe, uint64_t grant, struct sophia_ns_result *out);
#endif
