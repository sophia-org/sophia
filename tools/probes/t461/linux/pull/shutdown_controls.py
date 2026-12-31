"""No guest execution. Check exact shell exit records independently of workload."""
from contextlib import redirect_stdout
from io import StringIO
from desktop_check import shutdown, require

stop = "sophia_live_session_lifecycle schema=1 status=stopping_frontend"
bar = "sophia_shell_component schema=1 status=process_exited slot=0 connection_epoch=1 exit=success"
menu = "sophia_shell_component schema=1 status=process_exited slot=1 connection_epoch=2 exit=success"
quiet = "sophia_shell_components_shutdown schema=1 status=quiescent"
proof = "desktop subreaper children=none"
observation = "hagia: WM SDK dispatch failed: -1 remote=116"
good = "\n".join([stop, observation, menu, bar, quiet, "desktop exit=0", "desktop drained", proof, ""])
for log in (good, good.replace(menu, "swap").replace(bar, menu).replace("swap", bar)):
    report = StringIO()
    with redirect_stdout(report):
        shutdown(log)
    require(report.getvalue() == "shutdown observation " + observation + "\n", "observation lost")
print("Both exit orders accepted with separate shutdown observation")


def reject(label, log):
    with redirect_stdout(StringIO()):
        try:
            shutdown(log)
        except ValueError:
            pass
        else:
            raise AssertionError(label)
    print("Rejected", label)


for role, row in [("bar", bar), ("menu", menu)]:
    for kind, bad in [("missing", ""), ("duplicate", row + "\n" + row),
                      ("wrong epoch", row.replace("epoch=", "epoch=9")),
                      ("failed", row.replace("success", "failure")),
                      ("trailing text", row + " extra")]:
        reject(role + " " + kind, good.replace(row, bad))
    reject(role + " premature", row + "\n" + good.replace(row, ""))
    reject(role + " late", good.replace(row, "").replace(quiet, quiet + "\n" + row))
reject("orphan", "teardown orphan=123 status=0\n" + good)
reject("no proof", good.replace(proof, ""))
reject("extra exit", good + bar.replace("slot=0", "slot=2") + "\n")
reject("duplicate stop", stop + "\n" + good)
