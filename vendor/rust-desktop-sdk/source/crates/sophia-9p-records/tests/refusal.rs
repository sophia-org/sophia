use sophia_9p_records::Errno;

#[test]
fn named_refusals_use_the_same_numbers_on_every_host() {
    for (wire, error) in [
        (1, Errno::EPERM),
        (2, Errno::ENOENT),
        (5, Errno::EIO),
        (9, Errno::EBADF),
        (11, Errno::EAGAIN),
        (13, Errno::EACCES),
        (16, Errno::EBUSY),
        (20, Errno::ENOTDIR),
        (21, Errno::EISDIR),
        (22, Errno::EINVAL),
        (24, Errno::EMFILE),
        (28, Errno::ENOSPC),
        (34, Errno::ERANGE),
        (38, Errno::ENOSYS),
        (42, Errno::ENOMSG),
        (71, Errno::EPROTO),
        (90, Errno::EMSGSIZE),
        (93, Errno::EPROTONOSUPPORT),
        (95, Errno::EOPNOTSUPP),
        (110, Errno::ETIMEDOUT),
        (114, Errno::EALREADY),
        (116, Errno::ESTALE),
        (125, Errno::ECANCELED),
    ] {
        assert_eq!(error, Errno(wire));
    }
}
