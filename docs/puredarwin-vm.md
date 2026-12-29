# PureDarwin VM window

Run Sophia's portable scene on an Apple silicon Mac in a disposable
PureDarwin ARM64 guest. The scene uses Engine's layout, hit testing and
focus, and the CPU renderer. Its two surfaces have synthetic contents.
The VM starts no login session, window manager, shell or X server.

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
