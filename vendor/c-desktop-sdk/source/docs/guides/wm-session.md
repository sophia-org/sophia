# WM codec and session

The WM file codec (`sophia_wm_files.h`) covers API-1 envelopes, typed scalar
bodies, cycle causes, complete section bounds and negotiated section disclosure.
`sophia_wm_records.h` supplies all 23 neutral fixed row codecs without socket
framing. These enforce structural wire rules; Session still validates scene,
geometry, policy phase and authority. The focused codec test uses literal
bodies and the pinned golden row corpus, not a live export. The fixed rows are
generated from the `row-layouts` block of the WM file KDL with
`python3 tools/generate_wm_rows.py`. `make check-generator` checks the
generated files and the generator's parser controls; Python is not a library
build dependency. `compatibility.json` sets `wm_files=true` because the
production WM export gate has passed (Sophia `c4e17899e`).

The WM session (`sophia_wm_session.h`) owns file bootstrap, immutable candidate
submission, custody tickets, cumulative acknowledgements and snapshot pins.
For authenticated endpoints, `sophia_ws_open_attached` continues on the exact
quiescent wire and root returned by `sophia_launch_auth`. It borrows both
without Tversion or another attach; callers retain their storage until close.
The constructor requires eight request slots, sixteen fids and no other live
fid or pending request. It schedules bootstrap immediately for poll-first
callers. See the header for storage and overlap requirements.
It accepts a borrowed fd and caller-owned storage; policy and profile decisions
remain with the caller and server. See [the WM API notes](../../src/README-wm.md) for
lifetimes, deadlines and evidence limits.
