# PureDarwin VM window

Run Sophia's portable scene on an Apple silicon Mac in a disposable
PureDarwin ARM64 guest. The scene uses Engine's layout, hit testing and
focus, and the CPU renderer. Its two surfaces have synthetic contents.
The default demo runs without a window manager. A separate
[protected WM check](#protected-wm-check) runs a policy process.
Both leave login, the shell and the X server out of the guest session.

## Start the guest

Use the repository's Rust toolchain through rustup, Xcode command line
tools, Homebrew Bash, flock, cargo-slot, Python 3.11 or later, QEMU with
HVF and Cocoa, libxkbcommon, zstd, xz, mtools and e2fsprogs. Run from the
checkout with Homebrew on PATH.

```sh
tools/darwin/run desktop
```

Wait for the two colored surfaces. Click one to focus it. The gold strip
shows focus. Space advances one step, R restores the initial scene and
Return or Escape exits. QEMU shows the host cursor. The guest reads
absolute positions from the [USB tablet queue](https://github.com/PureDarwin/PureDarwin/blob/v2026.12.1/src/Kernel/Extensions/IOHIDFamily/IOHIDSystem/PDHIDEventQueue.h),
removes the margins and scale, and sends the scene coordinates to the
renderer for hit testing.

The first run downloads the [minimal ARM64 image](https://github.com/PureDarwin/PureDarwin/releases/tag/v2026.12.1),
[fixed kernel](https://github.com/PureDarwin/PureDarwin/releases/tag/v2026.12.1-kernel-fix)
and [PDGOP framebuffer helper](https://github.com/PureDarwin/PureDarwin/tree/v2026.12.1/src/Libraries/PDGOP).
The launcher verifies their digests on each run. It uses a temporary
disk copy, relocates the keyboard library on the guest copy of the
executable and verifies files after writing them. The guest has no
network interface. The disk and guest changes disappear on exit.

## Check the virtual display

```sh
tools/darwin/run desktop-check
```

This boots the same guest program with the display hidden. QEMU clicks
the overlap and the exposed rear surface, resets and waits 47 seconds
to cross the 45-second request timeout. It then steps eight times and
resets. The test compares the complete 1280 × 800 RGB output with the
native 640 × 360 scene at double size, including both black margins.
It checks that Return exits successfully. All input goes to virtual
devices. Physical input and display acceptance require separate tests.

## Protected WM check

Use the same Mac tools and pinned disk as above. Follow the
[Rust launcher setup](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-the-rust-launcher-in-puredarwin)
for the development kernel, strict compiler and matching Procage fork.
Use PureDarwin `b6c30b34` with Procage `95702b79`. Cache the
workspace dependencies before building offline. The runner builds with a
local Procage patch and a copy of the lockfile in a Cargo slot.

Supply an ARM64 guest policy client and a desktop profile. This experiment
expects the profile to name `/wm`, use output key 1 and bind Super+h and
Super+l to horizontal focus actions. The client must accept the private
9P stream in `PROBE_ROLE_FD`, authenticate through `SOPHIA_LAUNCH_AUTH_FD`,
activate the staged candidate and request a refresh after checkpoint
recovery. There is no socket discovery. These are test launch conventions.

```sh
tools/darwin/run wm "$PD" "$PROCAGE" "$KC" "$WM" "$PROFILE"
tools/darwin/run wm-check "$PD" "$PROCAGE" "$KC" "$WM" "$PROFILE"
```

The separate `private_wm_policy_session` example uses the same
experimental feature. Select it with `policy` as the fourth argument to
`tools/darwin/build-private-session`. A paired driver passes
`policy_9p=True` and its own restart scenario to `PrivateSession`.
The client must read and clunk the private `policy` file on the authenticated
root before handing that root to the WM SDK. Both private 9P variants omit
the policy and checkpoint path grants. The policy-only variant keeps the
scene across a restart but loses the WM's private scroll position. See
[checkpoint recovery](#private-wm-checkpoint-recovery).

Click a visible surface or use Super+h and Super+l to move focus.
The focused window has a gold border. Press 3 to add a third synthetic
surface. The WM chooses its position. Pressing 3 again leaves the count
at three. Bind Super+1, Super+2 and Super+3 in the profile to select
workspaces. R restarts the WM with the same scene, even on an empty
workspace. Return or Escape exits.

The automated check drives the guest's USB devices through QEMU. It checks
both columns and compares all display pixels with Engine's committed
rectangles and focus, including the margins. It waits 47 seconds before
the first key, clicks a surface, restarts the WM, waits for a fresh policy
cycle and checks another key. Both launches must show the sandbox denial
and retire before the guest exits. The CPU fixture paints synthetic content.
This check covers a private Session worker with a shared Factotum owner on
a virtual display. Physical input, login, lock and application rendering
require separate tests.

The default check keeps two surfaces. An external desktop test can pass
a Python function as `scenario` to `PrivateSession` in `tools/darwin/private_session.py`
and call `puredarwin.run_wm(session, bundle, checking=True)`. The function
receives `press(*qcodes)`, `click(x, y)` in scene coordinates and
`frame(epoch, cycle, count=2, *, indicators=None, rejected=False)`. Each frame compares
the full virtual display with the clipped scene and returns the original
rectangles and focused index. Use `count=0` to require an empty background
and no focus. Pass a mapping of slot to state bits as `indicators` to
check the complete indicator set for that cycle. This distinguishes two
empty workspaces whose pixels match.

The host expects one committed outcome per frame. For a separate test
peer, pass `rejected=True` to require `RejectedInvalid` on that cycle.
Check that the previous layout stays visible. Either commit the next
action on the same connection or restart immediately to test recovery
after rejection. Restart the WM once per scenario. The runner checks
both launches and handles shutdown. Keep expected placements, indicator
values and navigation rules in the desktop test.

### Private WM checkpoint recovery

Select `private_wm_checkpoint_session` with `checkpoint` as the fourth
argument to `tools/darwin/build-private-session`. Pass `policy_9p=True`
and `checkpoint_9p=True` to `PrivateSession` with a matching test client.
This pair adds `checkpoint` beside `policy` on the authenticated WM
root. The separate launch channel carries no checkpoint bytes.

Before starting the WM dispatcher, read both files and clunk their fids.
A read-only open pins the last complete opaque checkpoint, or an empty
file on first use. The fixture allows one reader and one writer. Session
keeps one value in memory for a single WM role, namespace and profile
generation. A fresh launch must authenticate again. It receives that value
only for the same principal and profile digest. Ending Session discards it.

After a committed projection, open `checkpoint` write-only. Write exactly
12 bytes at offset zero, the transaction number (u64) followed by the
payload length (u32), both little-endian. Supply 1 to 1,048,576 bytes in
consecutive nonempty writes starting at offset 12, respecting the negotiated
message size and I/O unit. The WM dispatcher owns all replies, including
events received while saving. Wait for full write replies and clunk.

The last payload byte completes the replacement. The owner checks the
transaction against the commit before advancing the fixture. A rejected
projection grants no write. An incomplete upload, malformed fragment or
retired writer cannot replace the previous value. If the final reply is
lost, the save may have succeeded. End the launch without retrying.

The driver expects one save per displayed commit and none on rejection.
After restart it waits for reconciliation and a refresh before comparing
the display. This is a [private experiment](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#native-resources-and-containment).
The public WM tree and production launch rules are unchanged.

### Full ARM64 image

Build the full QEMU target on an x86-64 Linux host with Nix flakes,
Python 3.11 or later, GNU coreutils, sfdisk, debugfs, mtools, qemu-img
and qemu-io. Reserve room for the Nix build, two copies of the raw image
and a compressed bundle. Use a clean PureDarwin checkout for the image
and the separate development kernel from the protected WM setup.

```sh
git clone https://github.com/PureDarwin/PureDarwin.git upstream
git -C upstream checkout --detach b2385bf56d37946682209cd46994c95c7c43cc72
(cd upstream && nix build .#image-arm64-virt-full --no-write-lock-file)
python3 -B tools/darwin/prepare_full.py \
  upstream/result/puredarwin-arm64-virt-full.img "$KC" bundle
```

The preparer reads the GPT and edits a scratch copy. It disables the
Argon and console login jobs. PureDarwin's launchctl runs the test from
`/etc/rc.server` before submitting the system jobs. That hook returns
immediately so the guest can start the other services. The preparer
refuses to replace an existing hook. Rebuild older bundles if startup
stalls before `SOPHIA_FULL_BOOT`. The stock disk retains the upstream
kernel. A second disk overlays the EFI partition with the
development kernel. The preparer
checks the changed disk against the raw copy and records SHA-256 digests.
Keep the original build and transfer the whole `bundle` directory to
the Mac. Use a trusted build. The manifest detects mismatched files
but cannot authenticate its source.

```sh
PATH="$(brew --prefix e2fsprogs)/sbin:$PATH" python3 -B -m unittest discover -s tools/darwin
tools/darwin/run wm-check "$PD" "$PROCAGE" "$KC" "$WM" "$PROFILE" --full "$BUNDLE"
tools/darwin/run wm "$PD" "$PROCAGE" "$KC" "$WM" "$PROFILE" --full "$BUNDLE"
```

Each boot uses 6 GiB of guest memory, a fresh writable overlay and a
separate, temporary ext4 disk for the test programs. No login or network
is needed. The check boots the upstream kernel first and requires the
Rust launcher to refuse the unsupported program grant. It then boots
the development kernel and runs the same two-window checks as above.
Interactive mode boots only the development kernel. Omit `--full` to
repeat the minimal image control.

On both full boots, a separate probe loads the guest's
`/usr/lib/libsandbox.1.dylib`, sets a profile parameter, compiles a rule
and frees the profile. This tests the shipped library independently.
The protected launcher still links the development compiler for its
strict policy and requires kernel support for the program grant.
