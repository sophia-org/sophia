# One-shot launchd job on a disposable QEMU guest, with no interactive login.
export PATH=/bin:/usr/bin:/sbin:/usr/sbin
run_fixture() {
    setopt localoptions errreturn
    uname -a
    mkdir /test-input
    # Only the GPT system disk has a second partition. Device order varies.
    local disk=''
    for i in {1..30}; do
        if [[ -e /dev/disk0s2 && -e /dev/disk1 && ! -e /dev/disk1s2 ]]; then
            disk=/dev/disk1
        elif [[ -e /dev/disk1s2 && -e /dev/disk0 && ! -e /dev/disk0s2 ]]; then
            disk=/dev/disk0
        fi
        [[ -n $disk && -e /dev/usb_hid_mouse && -e /dev/usb_hid_kbd ]] && break
        sleep 1
    done
    [[ -n $disk && -e /dev/usb_hid_mouse && -e /dev/usb_hid_kbd ]]
    mount -t ext4 -o nosuid $disk /test-input
    cd /test-input
    ./check-library
    if [[ -f control ]]; then
        cp channel-probe probe.sb /
        ./rust-launch pinned
    else
        cp wm desktop.kdl portable_scene virt-frame libxkbcommon.dylib /
        /virt-frame --desktop
    fi
}
print SOPHIA_FULL_BOOT
run_fixture
print "EXIT=$?"
