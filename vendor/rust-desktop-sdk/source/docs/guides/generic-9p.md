# The generic 9P client

Generic callers can use `pipeline::VersionHandshake` for nonblocking version
negotiation with caller time and a shared `IoBudget`. `take_pipeline` transfers
ownership once without repeating Tversion. Existing blocking constructors remain
available. `limits`, `is_quiescent` and `owns_fid` support role handoff checks.

The dialect is plain 9P2000.L; wire error numbers are the Linux values
9P2000.L defines, whatever the host (see [the platform notes](../platforms.md)).
