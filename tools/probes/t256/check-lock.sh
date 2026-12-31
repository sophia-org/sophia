#!/bin/sh
# Run with cargo-slot sophia tools/probes/t256/check-lock.sh on x86-64 Linux.
set -eu
cd "$(dirname "$0")/../../.."
umask 022

# Direct launch authenticates these system files before it isolates the child.
# A surrounding user namespace can map their owner to the overflow UID.
if [ "$(id -u)" = 0 ]; then
    echo 'Run the lock comparison as an ordinary user.' >&2
    exit 1
fi
loader=$(readlink -ev /lib64/ld-linux-x86-64.so.2)
for file in "$loader" "${loader%/*}/libc.so.6" "${loader%/*}/libm.so.6"; do
    owner=$(stat -Lc %u -- "$file")
    if [ "$owner" != 0 ]; then
        printf 'Lock comparison requires UID 0 ownership of %s (saw UID %s).\n' "$file" "$owner" >&2
        echo 'Run the comparison as an ordinary user before the outer workspace sandbox.' >&2
        exit 1
    fi
done

private=$(mktemp -d /tmp/lk.XXXXXXXX)
trap 'rm -rf -- "$private"' EXIT
sdk=vendor/c-desktop-sdk/source/src
export SOPHIA_TEST_LOCK_PEER="$private/peer"
cc -std=c11 -O2 -Wall -Wextra -Werror -UNDEBUG -DSOPHIA_TEST_C_SDK \
    -I"$sdk" crates/sophia-session/tests/support/lock_authentication_peer.c \
    "$sdk"/nine_p/*.c "$sdk"/launch_auth/*.c "$sdk"/lock_files/*.c \
    "$sdk"/image_channel/*.c "$sdk"/image_producer/*.c \
    -o "$SOPHIA_TEST_LOCK_PEER"

export TMPDIR="$private" XDG_RUNTIME_DIR="$private"
cargo test --locked --offline -p sophia-runtime --features experimental-linux-lock \
    --test linux_lock --test linux_packaged_roles

# A misspelled Cargo filter would otherwise pass without testing either launcher.
suite=live_session::lock_provider::tests::authentication::direct
if ! cargo test --locked --offline -p sophia-session --lib \
    --features native-session,experimental-linux-lock,experimental-linux-services \
    "${suite}::" -- --include-ignored --skip direct_cpu_renderer_replaces_its_worker \
    --test-threads=1 --format pretty --color never >"$private/result"; then
    cat "$private/result"
    exit 1
fi
cat "$private/result"
for test in direct_lock_never_silently_substitutes_a_cpu_grant_for_a_render_node \
    direct_lock_replaces_the_revoked_renderer_and_retains_its_sealed_frame \
    bubblewrap_control_replaces_the_revoked_renderer_and_retains_its_sealed_frame; do
    grep -Fxq "test ${suite}::$test ... ok" "$private/result" || {
        echo "Missing passing lock test: $test" >&2
        exit 1
    }
done
