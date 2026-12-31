# Verify the private Linux role comparison

Run this check offline on the artifacts of two separate boots. Use the
[same Session test binary](../../../docs/notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#check-packaged-linux-roles)
for both. Keep the ordinary Bubblewrap guest and its checks separate.

* In `roles/`, use the four tests for direct WM recovery, metadata,
  CPU lock replacement and output rollback. Session is `/usr/bin/session`.
* In `shell/`, use the [paired menu test](../../../docs/notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#check-the-packaged-linux-shell).
  Session is `/owner`. The panel has the service reader. The menu receives input
  while the panel is still presenting.

Keep the original executable in `portable/session`. Each boot supplies
one uncompressed `newc` initramfs named `initrd` and a serial capture named
`compared.log`. Record SHA-256 for the executable and both images before
booting them. Append the log hashes after the guests finish. Keep this
five-line `sha256sum` file as `receipt` in the comparison directory.
Preserve the original receipt independently when archiving the evidence.

Supply a separate three-line `sha256sum` file for the reviewed client
binaries. Use their guest paths with the boot directory as a prefix,
such as `roles/usr/bin/wm`, `shell/usr/bin/panel` and `shell/usr/bin/menu`.
Use hashes from the approved build inputs. The checker compares each
path and digest with the archive and checks any extra package copies
against the two shell clients.

```sh
python3 tools/probes/t256/verify.py /path/to/comparison --clients /path/to/clients.sha256
python3 tools/tests/qemu_native_roles_test.py
```

The checker reads the archived files directly. It checks both Session
digests, the runtime files named by each package, the program paths,
named test results and final cgroup drains. It rejects wrapper paths,
extra programs, a second archive and mismatched package copies. It
does not use the staging directory or run any guest program.

The receipt must come from a trusted run. This check cannot identify a
renamed executable by its behavior, detect failed attempts to invoke
an absent program or establish that the two boots constitute a login.
It does not cover compressed dracut images, physical displays or PAM.
