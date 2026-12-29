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
for the development kernel and strict compiler. Use Procage
`darwin/native-program-probe` at `2c8188c` for the file grants. Cache the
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

In the window, click either surface or use Super+h and Super+l to move
focus. The focused window has a gold border. R restarts the WM. Press
Return or Escape to exit.

The automated check drives the guest's USB devices through QEMU. It checks
both columns and compares all display pixels with Engine's committed
rectangles and focus, including the margins. It waits 47 seconds before
the first key, clicks a surface, restarts the WM, waits for a fresh policy
cycle and checks another key. Both launches must show the sandbox denial
and retire before the guest exits. The CPU fixture paints synthetic content.
This check covers a private Session worker with a shared Factotum owner on
a virtual display. Physical input, login, lock and application rendering
require separate tests.
