#!/bin/sh
set -eu
[ "$$" = 1 ] || exit 1
if [ "${1:-}" != --ready ]; then
    exec /usr/bin/sophia-qemu-reroot /newroot /usr/bin/remote-init --ready
fi
export PATH=/usr/sbin:/usr/bin:/sbin:/bin
export HOME=/root LC_ALL=C
trap 'echo remote_test=ended; poweroff -f' EXIT
mount -t proc proc /proc
mount -t sysfs sysfs /sys
mount -t devtmpfs devtmpfs /dev
mkdir -p /dev/pts
mount -t devpts devpts /dev/pts
mount -t tmpfs tmpfs /run
mkdir -p /run/dbus /run/udev /run/user /run/systemd /tmp/.X11-unix /home/fixture /home/device /etc/pam.d /etc/dbus-1/system.d /var/lib/dbus /run/lock
chmod 1777 /tmp /tmp/.X11-unix
umask 022
cat >/etc/passwd <<'ACCOUNTS'
root:x:0:0:root:/root:/bin/sh
dbus:x:81:81::/:/bin/false
fixture:x:1000:1000::/home/fixture:/bin/sh
device:x:1001:1001::/home/device:/bin/false
relay:x:1002:1002::/:/bin/false
nobody:x:65534:65534::/:/bin/false
ACCOUNTS
cat >/etc/group <<'GROUPS'
root:x:0:
tty:x:5:
dbus:x:81:
video:x:27:
input:x:33:fixture
fixture:x:1000:
device:x:1001:
relay:x:1002:
nogroup:x:65534:
GROUPS
printf 'passwd: files\ngroup: files\nshadow: files\n' >/etc/nsswitch.conf
chmod 4755 /usr/bin/unix_chkpwd
echo 'fixture:$6$sophiaqemulock$0yAj5lhlkbYql3IR/RdeAxyKMuUneqNAuzv34feGFoNNv0K/XuBdCVIV3NTcHXc7/isi94OseMHhyTPDGjuJi0:20000:0:99999:7:::' >/etc/shadow
chmod 0600 /etc/shadow
chown 1000:1000 /home/fixture
chown 1001:1001 /home/device
chmod 0700 /home/fixture /home/device
printf 'auth required pam_unix.so\naccount required pam_unix.so\nsession required pam_elogind.so\n' >/etc/pam.d/login
cp /usr/share/sophia/pam.d/sophia-lock /etc/pam.d/sophia-lock
cp /usr/share/sophia/pam.d/sophia-lock /etc/pam.d/sophia-remote
chmod 0644 /etc/pam.d/sophia-remote /etc/pam.d/sophia-lock
dbus-uuidgen >/etc/machine-id
cp /etc/machine-id /var/lib/dbus/machine-id
mount -t tmpfs tmpfs /sys/fs/cgroup
mkdir -p /sys/fs/cgroup/elogind
mount -t cgroup -o none,name=elogind cgroup /sys/fs/cgroup/elogind
mount -t tmpfs -o nosuid,nodev,noexec,mode=0755 none /run/user
mount -t tmpfs -o nosuid,nodev,noexec,mode=0755 none /run/systemd
# The system bus resolves policy users when it starts.
if [ -x /usr/lib/polkit-1/polkitd ]; then
    echo 'polkitd:x:995:995:polkitd:/var/empty:/sbin/nologin' >>/etc/passwd
    echo 'polkitd:x:995:' >>/etc/group
fi
dbus-daemon --config-file=/usr/share/dbus-1/system.conf
if [ -x /usr/lib/polkit-1/polkitd ]; then /usr/lib/polkit-1/polkitd --no-debug & fi
udevd --daemon
udevadm control --log-priority=err
modprobe virtio_pci
modprobe virtio_gpu
modprobe virtio_input
modprobe evdev
udevadm trigger --action=add
udevadm settle --timeout=5
SYSTEMD_LOG_TARGET=console /usr/libexec/elogind/elogind >/dev/null 2>&1 &
sleep .5
if [ -x /usr/lib/polkit-1/polkitd ]; then chvt 1; fi
chvt 8
/usr/bin/python3 -ISBu /root/guest.py
