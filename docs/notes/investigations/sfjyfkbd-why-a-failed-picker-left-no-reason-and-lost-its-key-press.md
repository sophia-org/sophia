---
id: sfjyfkbd
date: 2026-12-24
kind: investigation
status: investigating
tags: [investigation, session, shell, diagnostics]
---
# Why a failed picker left no reason and lost its key press

<a id="t385"></a>

## Question

On 2026-12-24 at about 08:54, Super+Space did not open the application picker
in a live session. A replacement picker worked seconds later. What failed, and
why could the session's own record not say?

## Evidence

The session ran release commit `5ad5884a3`. Its retained records were read in
place. Nothing was run or changed in that session.

| Observed | Detail |
| --- | --- |
| Failure | One `catalog_failed` for slot 1, a picker that had run for about 13 hours |
| Recovery | The replacement negotiated about 3.3 seconds later and launched an application |
| Reason | Absent. The record held a free-text `reason=`, which reduction drops |
| Request | Absent. No record showed a request to open the picker or its result |
| History | Four segments covered about hours 4 to 13. The first four hours had rotated out |

**The cause of that failure is unknown and cannot be recovered.** One suspect
is a saturated content queue while the open picker republishes output facts.
`service_open` returns that error, while the call before it treats the same
error as "try again". Nothing in the evidence confirms it.

## Finding and resolution

Four separate gaps hid the failure or made it worse. Each has its own commit.

1. **No cause.** `catalog_failed` now carries `stage=`, the service step in
   progress, and `cause=`, a fixed code. The dock, panel, process, stop, poll,
   input, spawn and image drain failures carry a cause too. Error text selects
   the code and is never retained.
2. **No request trail.** `sophia_native_launcher` records `open_requested`,
   `open_sent` and `open_retried`, then exactly one of `open_presented`,
   `open_dropped` or `open_expired`. `open_refused` records a request that was
   never accepted. They hold the output, an opening number and a fixed cause.
   They never hold a key, query or application.
3. **A lost key press.** Session cancelled the request with the failed picker.
   It now offers the request to one replacement.
4. **Rotated failures.** Component failures, exits, negotiations, picker
   requests and catalog launches are also copied to `notable.log`. It is
   limited to 1 MiB and does not rotate. When full it says so once, and
   ordinary recording continues.

The retry has these limits:

- One retry, under the five second deadline of the original press.
- None once the display has shown that picker's pixels, even if Session had not
  yet handled the presentation.
- None after a lock, output drain or pause, even if the desktop returns.
- None when the request named an output that is not published. A new picker
  would fail the same way.
- None after a second loss, even if that picker was never told to open.
- Typed input is never repeated. Focus follows presentation, so none exists.

An opening is only reserved until the picker has been told. A full queue or an
unfinished close can hold it there. The first version of this change treated a
reserved opening as sent, so it could arrive after the deadline or after a
lock. Review found this. A reserved opening now ends at the deadline, at a lock,
or at an output drain if it was already retried. A fresh one may wait out a
drain within its deadline. Ending it also withdraws the copy the picker service
holds, matched by grant and opening. The deadline is checked again immediately
before publication.

No protocol, grant, focus, lock or permission check changed.

## Validation and remaining work

Checked at `2d78a3155`:

| Check | Result |
| --- | --- |
| Picker tests, 40 repeats at the retry commit | 14 of 14 each time |
| `sophia-session` library, all features | 1445 passed, 10 failed on the first run. All 10 passed when rerun |
| Other `sophia-session` and `sophia-cli` suites, all features | All passed |
| Clippy, workspace, all features and targets | No warnings |
| Format and `cargo xtask check layout` | Passed |

Nine of the ten first-run failures came from running the test program outside
`cargo-slot`, without `CARGO_TARGET_DIR`. The tenth,
`pending_grants_leave_twenty_four_supervised_attempts_and_lose_verified_access_on_issuer_stop`,
missed a wall-clock deadline while another workspace gate was running. It is
unrelated to this change. The full `cargo xtask check` was not run.

The reserved-opening correction has seven more tests. They fill the real
transport queue, or leave a real close unfinished, then end the request and let
the picker catch up. They check that nothing arrives later, that each request
has one outcome, and that the next request works.

| Check of the correction | Result |
| --- | --- |
| All 21 picker tests, 40 repeats | Passed each time |
| Same tests with the earlier code | 5 failed. Four reported "an ended request reached the picker" |
| Without withdrawing the held copy | 5 failed |
| Without the check before publication | Its one test failed |
| All `sophia-session` and `sophia-cli` suites, all features | 2205 passed, none failed |
| Workspace clippy, format and layout | Passed |

The retry tests failed before the retry existed. Disabling the `notable.log`
copy and inverting the presented check each failed the matching tests.

**Not run: a restart in a disposable desktop.** One was approved, but it cannot
show a picker. The operator trial refuses `native_scanout`, and Session starts
shell components only when native scanout can present them. The desktop would
have opened no picker, so the run was not used. The tests above join the real
catalog queue, service pass, 9P peer and runtime projection, with simulated
page flips. They start no picker process.

Remaining limits:

- Only the `open_request` and `input` stages have a failure test. The other
  stage names are checked by reading the code and by the reduction test.
- A picker already told to open before a lock can still appear after unlock, as
  before this change. An opening that was only reserved cannot.
- `poll_failed` and `image_drain_failed` can repeat on every pass, so they stay
  out of `notable.log`.
- A picker's own output still goes to `/dev/null`, because it could contain
  application names or typed text.
- Physical acceptance is not claimed.

## Connections

- [Session start options](../../live-session-bootstrap.md) describes reading a
  retained session.
- [Independent launcher plan](../plans/ptil1ejw-modular-native-shell-components-and-independent-launcher-critical-path.md)
  owns the component design this follows.
