#!/usr/bin/env python3
"""Independent checks of the revision 20 pointer records (t535).

Written from docs/sophia-shell-r20.md, protocol/sophia-shell-r20.kdl and the
golden cases, without reading Engine, Session or either SDK.

    check_shell_r20_pointer.py            check the contract, the model and itself
    check_shell_r20_pointer.py vectors    print record bytes with accept or refuse
    check_shell_r20_pointer.py scenarios  print inputs and the records they produce
    check_shell_r20_pointer.py trace FILE check a recorded JSON-lines trace
"""

import hashlib
import json
import random
import re
import struct
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
KDL = ROOT / "protocol/sophia-shell-r20.kdl"
GOLDEN = ROOT / "protocol/golden/sophia-shell-r20-pointer.tsv"

HOVER, PRESS, STEPS_V, STEPS_H, DRAG_X, DRAG_Y = (1 << n for n in range(6))
STEPS, DRAG = STEPS_V | STEPS_H, DRAG_X | DRAG_Y
FLAGS = dict(HOVER=HOVER, PRESS=PRESS, STEPS_VERTICAL=STEPS_V, STEPS_HORIZONTAL=STEPS_H,
             DRAG_X=DRAG_X, DRAG_Y=DRAG_Y)

# ---- Records. Written out by hand, then compared with the KDL. ----

GRANT = "transaction:Q grant_connection_epoch:Q grant_content_epoch:Q "
TARGET = GRANT + (
    "output_id:Q output_generation:Q candidate_generation:Q presentation_epoch:Q "
    "interaction_generation:Q allocation_id:Q allocation_generation:Q target_id:Q "
    "target_generation:Q action_id:Q event_id:Q "
)
BODIES = {
    "PointerHover": (60, TARGET + "state:H reason:H reserved:I sequence:Q"),
    "PointerPress": (61, TARGET + "press_id:Q reserved:Q"),
    "PointerPressEnd": (62, GRANT + "event_id:Q press_id:Q outcome:H reason:H reserved:I"),
    "PointerDrag": (63, GRANT + "event_id:Q press_id:Q x:I y:I final:H reserved:H "
                                "reserved_tail:I sequence:Q"),
    "PointerSteps": (64, TARGET + "steps_vertical:h steps_horizontal:h reserved:I sequence:Q"),
    "PointerAck": (283, GRANT + "sequence:Q kind:H reserved:H reserved_tail:I"),
}
BODIES = {name: (kind, [f.split(":") for f in body.split()]) for name, (kind, body) in BODIES.items()}
IDENTITY = [f.split(":")[0] for f in TARGET.split()][3:13]


def encode(name, values):
    fields = BODIES[name][1]
    return struct.pack("<" + "".join(t for _, t in fields), *(values[f] for f, _ in fields))


def decode(name, data):
    """The fields, or None for a malformed record."""
    fields = BODIES[name][1]
    form = "<" + "".join(t for _, t in fields)
    if len(data) != struct.calcsize(form):
        return None
    v = dict(zip((f for f, _ in fields), struct.unpack(form, data)))
    if any(v[f] for f in v if f.startswith("reserved")):
        return None
    free = {"state", "reason", "outcome", "x", "y", "final", "steps_vertical", "steps_horizontal", "kind"}
    needed = [f for f in v if f not in free and not f.startswith("reserved")]
    ok = True
    if name == "PointerHover":
        over = v["state"] == 1
        needed = [f for f in needed if f not in IDENTITY]
        ok = v["state"] in (1, 2) and v["reason"] <= 8
        ok &= all(bool(v[f]) == over for f in IDENTITY) and over != bool(v["reason"])
    elif name == "PointerPressEnd":
        ok = v["reason"] in {1: [0], 2: [0], 3: range(2, 9)}.get(v["outcome"], ())
    elif name == "PointerDrag":
        ok = v["x"] <= 4096 and v["y"] <= 4096 and v["final"] <= 1
    elif name == "PointerSteps":
        ok = all(-16 <= v[f] <= 16 for f in ("steps_vertical", "steps_horizontal"))
        ok &= bool(v["steps_vertical"] or v["steps_horizontal"])
    elif name == "PointerAck":
        ok = 1 <= v["kind"] <= 3
    return v if ok and all(v[f] for f in needed) else None


def flags_ok(flags, bit, hover, press, drag):
    if flags and not bit or flags & ~0x3F:
        return False
    if flags & HOVER and not hover or flags & (PRESS | STEPS) and not press:
        return False
    return not flags & DRAG or bool(drag and flags & PRESS)


def limits_ok(hover, press, drag, steps, rate):
    if max(hover, press, drag) > 1:
        return False
    if not drag:
        return steps == rate == 0
    return 16 <= steps <= 4096 and 1000 <= rate <= 240000 and rate % 1000 == 0


def vectors():
    """(case, record, bytes, accepted). One change at a time from a valid record."""
    def base(name, **change):
        v = {f: 0 if f.startswith("reserved") else 0x0101010101010101 * (i + 1) & (2**63 - 1)
             for i, (f, _) in enumerate(BODIES[name][1])}
        v.update({f: d for f, d in dict(state=1, reason=0, outcome=1, x=128, y=0, final=0,
                 steps_vertical=-2, steps_horizontal=1, kind=1).items() if f in v})
        return v | change

    none = {f: 0 for f in IDENTITY} | {"state": 2}
    good = {
        "PointerHover": [("over", {})] + [(f"none-reason-{r}", none | {"reason": r}) for r in range(1, 9)],
        "PointerPress": [("press", {})],
        "PointerPressEnd": [("inside", {}), ("outside", {"outcome": 2})]
        + [(f"cancelled-{r}", {"outcome": 3, "reason": r}) for r in range(2, 9)],
        "PointerDrag": [("value", {}), ("left-end", {"x": 0}), ("largest", {"x": 4096, "y": 4096}),
                        ("final", {"final": 1})],
        "PointerSteps": [("both", {}), ("bounds", {"steps_vertical": 16, "steps_horizontal": -16}),
                         ("vertical", {"steps_horizontal": 0}), ("horizontal", {"steps_vertical": 0})],
        "PointerAck": [(f"kind-{k}", {"kind": k}) for k in (1, 2, 3)],
    }
    bad = {
        "PointerHover": [("state-0", {"state": 0}), ("state-3", {"state": 3}), ("over-with-reason", {"reason": 1}),
                         ("none-reason-0", none), ("none-reason-9", none | {"reason": 9})]
        + [(f"none-with-{f}", none | {"reason": 1, f: 1}) for f in IDENTITY],
        "PointerPress": [],
        "PointerPressEnd": [("outcome-0", {"outcome": 0}), ("outcome-4", {"outcome": 4}),
                            ("inside-with-reason", {"reason": 2}),
                            ("outside-with-reason", {"outcome": 2, "reason": 2}),
                            ("cancelled-0", {"outcome": 3}), ("cancelled-1", {"outcome": 3, "reason": 1}),
                            ("cancelled-9", {"outcome": 3, "reason": 9})],
        "PointerDrag": [("x-4097", {"x": 4097}), ("y-4097", {"y": 4097}), ("final-2", {"final": 2})],
        "PointerSteps": [("no-steps", {"steps_vertical": 0, "steps_horizontal": 0}),
                         ("down-17", {"steps_vertical": 17}), ("up-17", {"steps_vertical": -17}),
                         ("right-17", {"steps_horizontal": 17}), ("left-17", {"steps_horizontal": -17})],
        "PointerAck": [("kind-0", {"kind": 0}), ("kind-4", {"kind": 4})],
    }
    optional = {"reason", "x", "y", "final", "steps_vertical", "steps_horizontal"}
    for name, (_, fields) in BODIES.items():
        for case, change in good[name]:
            yield case, name, encode(name, base(name, **change)), True
        for case, change in bad[name]:
            yield case, name, encode(name, base(name, **change)), False
        for f, _ in fields:
            if f.startswith("reserved"):
                yield f"{f}-1", name, encode(name, base(name, **{f: 1})), False
            elif f not in optional | {"state", "outcome", "kind"}:
                yield f"{f}-0", name, encode(name, base(name, **{f: 0})), False
        whole = encode(name, base(name))
        yield "one-byte-short", name, whole[:-1], False
        yield "one-byte-long", name, whole + b"\0", False


def check_layout():
    text = KDL.read_text()
    size = {"u16": "H", "u32": "I", "u64": "Q", "i16": "h"}
    for name, (kind, fields) in BODIES.items():
        assert re.search(rf'(event|candidate) "{name}" kind={kind}\b', text), name
        total, body = re.search(rf'^body "{name}" size=(\d+) \{{\n(.*?)^\}}', text, re.M | re.S).groups()
        rows = re.findall(r'field "(\w+)" type="(\w+)" offset=(\d+)', body)
        offset = 0
        for (field, form), (kdl_field, kdl_type, kdl_offset) in zip(fields, rows, strict=True):
            assert (field, form, offset) == (kdl_field, size[kdl_type], int(kdl_offset)), (name, field)
            assert offset % struct.calcsize(form) == 0, (name, field)
            offset += struct.calcsize(form)
        assert offset == int(total), name
    for flag, value in FLAGS.items():
        assert 1 << int(re.search(rf'flag "{flag}" bit=(\d+)', text)[1]) == value
    others = "".join(p.read_text() for p in (ROOT / "protocol").glob("sophia-shell-files*.kdl"))
    taken = {int(k) for k in re.findall(r'(?:event|candidate|object) "\w+" kind=(\d+)', others)}
    assert taken and not taken & {k for k, _ in BODIES.values()}, "a kind is used twice"


# ---- A model of what Session sends to one component. ----


class Fatal(Exception):
    pass


class Session:
    """Inputs are methods. `out` is a trace: what the component sees, acks and the lock."""

    broken = ""  # the name of a rule to break, for the test of these checks

    def __init__(self, targets, hover=0, press=0, drag=0, steps=256, rate=60000, places=8):
        self.hover, self.press, self.drag = hover, press, drag
        self.axis, self.interval, self.places = steps, 1e6 / rate if rate else 0, places
        self.targets = {}
        self.out = [{"limits": dict(hover=hover, press=press, drag=drag, axis=steps, rate=rate)}]
        self.commit(targets)
        self.now, self.event, self.press_id = 0, 0, 0
        self.sent, self.acked = [0, 0, 0, 0], [0, 0, 0, 0]
        self.pointer, self.told, self.locked, self.foreign, self.swallow = None, None, False, False, False
        self.held, self.held_flags, self.plain, self.dismissed = None, 0, None, False
        self.actions, self.place, self.dismissals = [], 0, 0
        self.count, self.count_key = [0, 0], None
        self.value, self.last_value = None, -1e9

    # What the client is sent.
    def send(self, record, **fields):
        self.event += 1
        self.out.append({"send": record, "event_id": self.event, "time_ms": self.now, **fields})

    def sequence(self, kind):
        self.sent[kind] += 1
        return self.sent[kind]

    def outstanding(self, kind):
        return self.sent[kind] - self.acked[kind]

    def say(self, key, reason=0):
        self.told = key
        self.send("PointerHover", over=list(key) if key else None, reason=reason, sequence=self.sequence(1))

    def act(self, kind, key=None):
        self.send("Action", kind=kind, target=list(key) if key else None)
        self.actions.append((self.event, key))

    # Hover.
    def key(self, name):
        return (name, self.targets[name]["generation"]) if name in self.targets else None

    def flags(self, key):
        t = self.targets.get(key[0]) if key else None
        return t["flags"] if t and t["generation"] == key[1] else 0

    def reachable(self, name):
        popout = any(t["popout"] for t in self.targets.values())
        dismissed = self.dismissed and self.broken != "dismissed-popout-takes-presses"
        return name in self.targets and not self.foreign and not dismissed and (
            not popout or self.targets[name]["popout"])

    def want(self):
        key = self.key(self.pointer)
        if self.locked or self.swallow or self.dismissed or not self.flags(key) & HOVER:
            return None
        holding = self.held or self.broken != "click-frees-hover" and self.plain
        if holding:
            return key if key == holding and not self.foreign else None
        return key if self.reachable(self.pointer) else None

    def settle(self, reason=1):
        """Send the current hover if it changed and may be sent now."""
        if not self.hover or self.want() == self.told:
            return
        if self.want() is None:
            self.say(None, reason)
        elif not self.outstanding(1) or self.broken == "ordinary-ignores-acks":
            self.say(self.want())

    def can_be_current(self, key):
        return (not self.hover or self.told == key or not self.flags(key) & HOVER
                or self.outstanding(1) <= 1 or self.broken == "required-ignores-acks")

    def make_current(self, key):
        need = key if self.flags(key) & HOVER else None
        if self.hover and self.told != need and self.broken != "no-flush":
            self.say(need, 0 if need else 1)

    # Input.
    def move(self, name, x=0, y=0):
        if name != self.pointer:
            self.drop_steps()
        self.pointer, self.x, self.y = name, x, y
        self.settle()
        self.drag_value()

    def down(self):
        key = self.key(self.pointer)
        if self.held or self.plain or self.locked or self.swallow:
            return
        if self.foreign or self.dismissed and self.broken != "dismissed-popout-takes-presses":
            self.swallow = True
            return
        if not key or not self.reachable(self.pointer):
            return
        flags = self.flags(key)
        if not flags & PRESS:
            self.plain = key
            return
        full = len(self.actions) + self.dismissals >= self.places and not flags & DRAG
        slow = bool(flags & DRAG and self.outstanding(2))
        if self.broken == "step-blocks-drag":
            slow |= bool(flags & DRAG and self.outstanding(3))
        if self.broken == "refused-press-drops-steps" and slow:
            self.count = [0, 0]
        only = HOVER if self.broken != "three-blocks-every-press" else PRESS
        crowded = self.hover and flags & only and (self.told == key or only == PRESS) and self.outstanding(1) > 2
        if self.broken == "admit-at-three":
            crowded = False
        if self.broken == "admit-without-place":
            full = False
        if self.broken == "drag-press-ignores-acks":
            slow = False
        if full or slow or crowded or not self.can_be_current(key):
            return
        self.make_current(key)
        self.held, self.held_flags, self.place, self.seen = key, flags, int(not flags & DRAG), None
        self.press_id += 1
        self.send("PointerPress", target=list(key), press_id=self.press_id)
        if flags & DRAG and self.broken != "drag-keeps-steps":
            self.count = [0, 0]
        self.drag_value()

    def up(self):
        plain, self.plain = self.plain, None
        self.swallow = False
        if self.held:
            inside = self.pointer == self.held[0] or self.broken == "outside-is-inside"
            self.end_press(1 if inside else 2)
        elif plain and plain == self.key(self.pointer):
            self.activate(1, plain)
        # A press may have kept hover on a target that a popout has since closed off.
        blocked = self.pointer in self.targets and not self.reachable(self.pointer)
        self.settle(3 if blocked else 1)

    def secondary(self):
        key = self.key(self.pointer)
        flags = self.flags(key)
        if self.held or self.plain or self.locked or self.swallow or not self.reachable(self.pointer):
            return
        if flags & PRESS and (not flags & DRAG or self.broken == "secondary-on-track"):
            self.activate(4, key)

    def activate(self, kind, key):
        if len(self.actions) + self.dismissals < self.places and self.can_be_current(key):
            self.make_current(key)
            self.act(kind, key)

    def end_press(self, outcome, reason=0):
        held, flags = self.held, self.held_flags
        early = self.broken == "final-before-over"
        if early and flags & DRAG:
            self.send_value(final=1)
        if outcome == 1 and self.broken != "no-over-at-release":
            self.make_current(held)
        if flags & DRAG and self.broken != "no-final" and not early:
            self.send_value(final=1)
        if self.broken != "no-end":
            if self.broken == "cancel-without-reason":
                reason = 0
            self.send("PointerPressEnd", press_id=self.press_id, outcome=outcome, reason=reason)
        if outcome == 1 and not flags & DRAG:
            self.act(1, held)
        self.held, self.place, self.value = None, 0, None

    def wheel(self, vertical, horizontal=0):
        key = self.key(self.pointer)
        flags = self.flags(key)
        if self.locked or self.swallow or not self.reachable(self.pointer) or not flags & STEPS:
            return
        holding = self.held or self.plain
        if holding and holding != key and self.broken != "steps-elsewhere-during-press":
            return
        if self.held and self.held_flags & DRAG and self.broken != "steps-during-drag":
            return
        for axis, (steps, flag) in enumerate(((vertical, STEPS_V), (horizontal, STEPS_H))):
            if flags & flag:
                self.count[axis] = max(-16, min(16, self.count[axis] + steps))
        self.count_key = key
        self.flush_steps()

    def flush_steps(self):
        if not any(self.count) or self.outstanding(3) or not self.can_be_current(self.count_key):
            return
        self.make_current(self.count_key)
        self.send("PointerSteps", target=list(self.count_key), steps=self.count, sequence=self.sequence(3))
        self.drop_steps()

    def drop_steps(self):
        if self.broken != "steps-survive" or self.outstanding(3) == 0:
            self.count = [0, 0]

    # Drag.
    def drag_value(self):
        if self.held and self.held_flags & DRAG:
            seen, self.seen = self.seen, self.place_on_track()
            self.value = self.value or seen != self.seen
            self.pace()

    def pace(self):
        early = self.now - self.last_value < self.interval and self.broken != "no-rate"
        if self.value and not self.outstanding(2) and not early:
            self.send_value(final=0)

    def place_on_track(self):
        clamp = (lambda v: v) if self.broken == "no-clamp" else (lambda v: max(0, min(self.axis, v)))
        return tuple(clamp(v) if self.held_flags & f else 0 for v, f in ((self.x, DRAG_X), (self.y, DRAG_Y)))

    def send_value(self, final):
        x, y = self.place_on_track()
        self.value = None
        if not final:
            self.last_value = self.now
        self.send("PointerDrag", press_id=self.press_id, x=x, y=y, final=final, sequence=self.sequence(2))

    def wait(self, milliseconds):
        self.now += milliseconds
        self.pace()

    # What the client says.
    def ack(self, kind, sequence, grant=True):
        self.out.append({"ack": kind, "sequence": sequence})
        if not grant or not 1 <= kind <= 3 or not sequence or sequence > self.sent[kind]:
            raise Fatal
        self.acked[kind] = sequence if self.broken == "ack-goes-back" else max(self.acked[kind], sequence)
        if self.locked:
            return
        if self.broken != "no-retry":
            self.settle()
        self.flush_steps()
        self.pace()

    def ack_all(self):
        for kind in (1, 2, 3):
            if self.sent[kind]:
                self.ack(kind, self.sent[kind])

    def ack_action(self):
        if self.actions:
            self.out.append({"ack_action": self.actions.pop(0)[0]})
        self.dismiss_due()

    def cancel_action(self):
        """The newest action. Its cancel repeats its event_id and identity and needs no ack."""
        if not self.actions:
            return
        event, key = self.actions.pop()
        mark = self.event
        if self.broken == "cancel-has-new-event":
            event = mark = mark + 1
        if self.broken == "cancel-names-another-target":
            key = ("Z", 1)
        self.send("Action", kind=3, target=list(key) if key else None)
        self.out[-1]["event_id"] = event
        self.event = event if self.broken == "cancel-lowers-the-mark" else mark
        self.dismiss_due()

    # What else happens on the screen.
    def commit(self, targets):
        """Present a scene: name -> flags, or (flags, changes) with generation, bounds or popout."""
        scene = {}
        for name, row in targets.items():
            flags, change = row if isinstance(row, tuple) else (row, {})
            assert flags_ok(flags, True, self.hover, self.press, self.drag)
            scene[name] = {"flags": flags, "generation": 1, "bounds": 1, "popout": False} | change
        before, self.targets = self.targets, scene
        self.out.append({"targets": scene})
        if not before:
            return
        # Any change to its row ends a press and drops steps. Hover outlives a change of
        # flags that leaves HOVER set.
        changed = lambda key: key and scene.get(key[0]) != before.get(key[0])
        place = lambda row: row and {k: v for k, v in row.items() if k != "flags"}
        moved = lambda key: key and place(scene.get(key[0])) != place(before.get(key[0]))
        # Steps outside an open popout go nowhere, also those that already wait.
        covered = self.count_key and not self.reachable(self.count_key[0])
        if (changed(self.count_key) or covered) and self.broken != "steps-survive":
            self.count = [0, 0]
        if self.dismissed and not any(t["popout"] for t in scene.values()):
            self.dismissed = False
        if self.told and (moved(self.told) or not scene[self.told[0]]["flags"] & HOVER):
            if self.broken == "replaced-directly" and self.want() and not self.held:
                self.say(self.want())
            elif self.broken == "replaced-behind-a-waiting-over" and self.key(self.pointer) != (
                    self.told[0], (self.key(self.told[0]) or (0, 0))[1]):
                pass
            elif self.broken != "lost-hover-is-silent" or moved(self.told):
                self.say(None, 2 if self.broken != "none-without-reason" else 0)
        if changed(self.held) and (moved(self.held) or self.broken != "press-outlives-flags"):
            self.end_press(3, 2)
        if changed(self.plain):
            self.plain = None
        self.settle(3 if any(t["popout"] for t in scene.values()) else 1)

    def foreign_open(self):
        self.foreign = True
        self.interrupt(3)

    def foreign_close(self):
        self.foreign = False
        self.settle()

    def dismiss(self):
        """A press outside closes this component's popout."""
        if self.told and self.targets[self.told[0]]["popout"]:
            self.say(None, 3)
        self.dismissals += 1
        self.dismiss_due()
        self.swallow = self.dismissed = True

    def dismiss_due(self):
        if self.dismissals and len(self.actions) + self.place + 1 <= self.places:
            self.dismissals -= 1
            self.act(2)

    def due(self):
        self.dismissals += 1
        self.dismiss_due()

    def interrupt(self, reason):
        if self.told:
            self.say(None, reason)
        if self.held:
            self.end_press(3, reason)
        self.plain, self.count = None, [0, 0]

    def device_lost(self):
        """The pointer's device goes away, and with it any release that it still owed."""
        self.interrupt(7)
        self.pointer, self.swallow = None, False

    def lock(self):
        if self.broken != "lock-keeps-hover":
            self.interrupt(8)
        if self.broken == "lock-ends-the-barrier":
            self.swallow = self.dismissed = False
        self.locked = True
        self.out.append({"locked": True})

    def unlock(self):
        self.locked = False
        self.out.append({"locked": False})
        self.settle()


# ---- What any trace must obey, checked without the model. ----


def problems(trace, finished=False):
    """Every rule that a client can see broken. A finished trace may not stop during a press."""
    found, limits, targets, locked = [], {}, {}, False
    event, press_id, told, held, final, due = 0, 0, None, None, 0, None
    actions, acknowledged, cancelled = {}, set(), set()
    stale, ended, told_at_final = False, False, None
    sent, acked = {1: 0, 2: 0, 3: 0}, {1: 0, 2: 0, 3: 0}
    owed, ordinary, values = None, 0, []
    kinds = {"PointerHover": 1, "PointerDrag": 2, "PointerSteps": 3}

    def fail(line, text):
        found.append(f"line {line}: {text}")

    for line, r in enumerate(trace, 1):
        limits, locked = r.get("limits", limits), r.get("locked", locked)
        if "targets" in r:
            old, targets = targets, r["targets"]
            was, row = (old.get(told[0]), targets.get(told[0])) if told else (None, None)
            stale |= bool(told) and (not row or not row["flags"] & HOVER or row | {"flags": 0} != was | {"flags": 0})
            ended |= bool(held) and old.get(held[0]) != targets.get(held[0])
        # An ack and a cancel may cross, so either can come first, but each only once.
        if "ack_action" in r:
            if r["ack_action"] not in actions or r["ack_action"] in acknowledged:
                fail(line, "an action ack for no waiting action")
            acknowledged.add(r["ack_action"])
        if "ack" in r:
            kind, sequence = r["ack"], r["sequence"]
            if kind not in sent or not 1 <= sequence <= sent[kind]:
                fail(line, "an ack that ends the connection")
            else:
                acked[kind] = max(acked[kind], sequence)
        if "send" not in r:
            continue
        name = r["send"]
        key = tuple(r.get("target") or ()) or None
        flags = targets.get(key[0], {}).get("flags", 0) if key else 0
        if locked and name.startswith("Pointer"):
            fail(line, f"{name} while locked")
        if name == "Action" and r["kind"] == 3:
            if actions.get(r["event_id"], "none") != key or r["event_id"] in cancelled:
                fail(line, "a cancel must repeat the event_id and identity of one earlier action, once")
            cancelled.add(r["event_id"])
            continue
        if r["event_id"] <= event:
            fail(line, "event_id does not rise")
        event = r["event_id"]
        if name == "Action":
            actions[event] = key
        elif stale:
            if name != "PointerHover" or r["over"] or r["reason"] != 2:
                fail(line, "a hovered target that was replaced, moved or lost HOVER needs none with reason 2 first")
            stale = False
        if owed and not (name in ("PointerPress", "PointerSteps", "PointerPressEnd", "PointerDrag")
                         or name == "Action" and r["kind"] in (1, 4)):
            fail(line, "hover was sent past an unacknowledged one and nothing needed it")
        owed = None
        if due and not (name == "Action" and r["kind"] == 1 and key == due):
            fail(line, "a release inside is not followed by its action")
        after_press, due = due, None
        if name in kinds:
            kind = kinds[name]
            if r["sequence"] != sent[kind] + 1:
                fail(line, f"{name} sequence is not the next one")
            waiting = sent[kind] - acked[kind]
            sent[kind] = r["sequence"]
            if waiting + 1 > {1: 5, 2: 2, 3: 1}[kind]:
                fail(line, f"too many {name} outstanding")
        need = key if flags & HOVER else None
        current = not limits["hover"] or told == need

        if name == "PointerHover":
            over = tuple(r["over"]) if r["over"] else None
            if not limits["hover"]:
                fail(line, "hover was not granted")
            if over == told:
                fail(line, "hover repeats what the client was told")
            if r["reason"] not in ([0] if over else range(1, 9)):
                fail(line, "hover reason does not fit its state")
            if over:
                row = targets.get(over[0])
                if not row or row["generation"] != over[1] or not row["flags"] & HOVER:
                    fail(line, "hover names a target that is not there or did not ask")
                if held and over != held:
                    fail(line, "hover names another target during a press")
                if not held and waiting > 1:
                    fail(line, "over with two outstanding")
                owed = waiting > 0
            told = over
        elif name == "PointerPress":
            if held or not flags & PRESS or r["press_id"] <= press_id:
                fail(line, "a press that cannot start here")
            if not current:
                fail(line, "hover is not current before a press")
            if flags & HOVER and sent[1] - acked[1] > 2:
                fail(line, "a press with more than two hover records outstanding")
            if flags & DRAG and sent[2] > acked[2]:
                fail(line, "a drag starts before the last one was acknowledged")
            held, press_id, held_flags, final, ended = key, r["press_id"], flags, 0, False
        elif name == "PointerDrag":
            if not held or not held_flags & DRAG or r["press_id"] != press_id or final:
                fail(line, "a drag value outside a drag")
            else:
                for axis, flag in (("x", DRAG_X), ("y", DRAG_Y)):
                    if not 0 <= r[axis] <= (limits["axis"] if held_flags & flag else 0):
                        fail(line, f"{axis} is out of range")
            final, told_at_final = r["final"], told
            if not final:
                if waiting:
                    fail(line, "a drag value past an unacknowledged one")
                values = [t for t in values if t > r["time_ms"] - 1000] + [r["time_ms"]]
                if len(values) > limits["rate"] / 1000:
                    fail(line, "drag values above the rate")
        elif name == "PointerPressEnd":
            if not held or r["press_id"] != press_id:
                fail(line, "an end without its press")
            else:
                if bool(held_flags & DRAG) != bool(final):
                    fail(line, "a drag must end with one final value, and nothing else may")
                if r["reason"] not in (range(2, 9) if r["outcome"] == 3 else [0]):
                    fail(line, "end reason does not fit its outcome")
                if ended and (r["outcome"], r["reason"]) != (3, 2):
                    fail(line, "a press outlived a change to its target")
                if final and r["outcome"] == 1 and told_at_final != told:
                    fail(line, "the final drag value came before the hover that the release needed")
                if r["outcome"] == 1:
                    if limits["hover"] and told != (held if held_flags & HOVER else None):
                        fail(line, "hover is not current before a release inside")
                    due = None if held_flags & DRAG else held
            held, final = None, 0
        elif name == "PointerSteps":
            for steps, flag in zip(r["steps"], (STEPS_V, STEPS_H)):
                if abs(steps) > 16 or steps and not flags & flag:
                    fail(line, "steps out of range or on an undeclared axis")
            if held and key != held:
                fail(line, "steps for another target during a press")
            if held and held_flags & DRAG:
                fail(line, "steps during a drag")
            if not any(r["steps"]) or not current:
                fail(line, "empty steps, or hover is not current before them")
        elif r["kind"] in (1, 4):
            if flags & DRAG:
                fail(line, "a drag target got an action")
            if r["kind"] == 1 and flags & PRESS and not after_press:
                fail(line, "an action with no press on a target that asked for one")
            if not after_press and not current:
                fail(line, "hover is not current before an activation")
    if finished and stale:
        found.append("end: hover still names a target that changed")
    if finished and held:
        found.append("end: a press has no end")
    if due:
        found.append("end: a release inside has no action")
    return found


# ---- The golden cases as inputs. Text after "mark" is what the case lists. ----

HP, HS, PX = HOVER | PRESS, HOVER | STEPS_V, PRESS | DRAG_X
OVER_THREE = "move A; move B; down; move; move B; up; ack 1 1; outstanding 1 3; "
OVER_B_THEN_A = "move A; move B; down; up; ack 1 1; move A; down; up; move B; mark; "


def scenarios():
    h, p, hp, pd = dict(hover=1), dict(press=1), dict(hover=1, press=1), dict(press=1, drag=1)
    a, ab = {"A": HOVER}, {"A": HP, "B": HP}
    popout = {"P": (HOVER, {"popout": True})}
    return {
        "hover-enter-leave": (h, a, "move A; move", "over A; none 1"),
        "hover-sweep-unacknowledged": (h, dict.fromkeys("ABC", HOVER), "move A; move B; move C; ack 1 1", "over A; over C"),
        "hover-repaint-same-target": (h, a, "move A; mark; commit same", ""),
        "hover-surface-appears-under-still-pointer": (h, a, "move P; commit popout", "over P"),
        "click-without-press-grant": ({}, {"A": 0}, "move A; down; up", "act 1 A"),
        "press-held-past-ack-timeout": (p, {"A": PRESS}, "move A; down; wait 3000; up", "press A; end 1; act 1 A"),
        "press-no-room": (dict(press=1, places=1), {"A": PRESS}, "move A; down; up; mark; down; up", ""),
        "secondary-release": (p, {"A": PRESS}, "move A; secondary", "act 4 A"),
        "drag-one-axis": (pd, {"A": PX}, "move A 0; down; ack 2 1; wait 20; move A 128; ack 2 2; up",
                          "press A; drag 0; drag 128; drag 128 final; end 1"),
        "drag-clamped": (pd, {"A": PX}, "move A 0; down; ack_all; wait 20; mark; move A 900", "drag 256"),
        "drag-target-missing-one-frame": (pd, {"A": PX}, "move A 0; down; mark; commit empty", "drag 0 final; end 3:2"),
        "steps-both-axes": (p, {"A": STEPS}, "move A; wheel 2 1", "steps 2,1"),
        "steps-outside-open-popout": (p, {"A": STEPS_V}, "move A; commit plain-popout; wheel 1", ""),
        "popout-opens-during-press-elsewhere": (hp, {"A": HP}, "move A; down; mark; foreign_open; up", "none 3; end 3:3"),
        "outside-press-consumed-then-hover": (hp, {"A": HP}, "foreign_open; move A; down; up; foreign_close", "over A"),
        "lock-while-hovered": (h, a, "move A; ack_all; mark; lock; ack_all; unlock", "none 8; over A"),
        "lock-while-pressed": (hp, {"A": HP}, "move A; down; mark; lock; up", "none 8; end 3:8"),
        "output-lost-while-hovered": (h, a, "move A; mark; interrupt 7", "none 7"),
        "popout-opens-during-own-press": (hp, {"A": HP}, "move A; ack_all; down; mark; commit popout; up",
                                          "end 1; act 1 A; none 3"),
        "drag-final-while-unacknowledged": (pd, {"A": PX}, "move A 64; down; mark; up", "drag 64 final; end 1"),
        "drag-press-refused-while-unacknowledged": (pd, {"A": PX}, "move A 0; down; up; mark; down; up", ""),
        "drag-rate": (pd, {"A": PX}, "sweep", None),
        "secondary-on-drag-target": (pd, {"A": PX}, "move A; secondary", ""),
        "click-with-press": (hp, {"A": HP}, "move A; down; up", "over A; press A; end 1; act 1 A"),
        "press-release-outside": (hp, {"A": HP}, "move A; ack_all; mark; down; move; up", "press A; none 1; end 2"),
        "press-flushes-hover": (hp, ab, "move A; mark; move B; down", "over B; press B"),
        "press-on-target-without-hover": (hp, {"A": HP, "B": PRESS}, "move A; mark; move B; down; up",
                                          "none 1; press B; end 1; act 1 B"),
        "action-on-target-without-hover": (h, {"A": HOVER, "B": 0}, "move A; mark; move B; down; up", "none 1; act 1 B"),
        "lock-with-hover-outstanding": (h, a, "move A; mark; lock", "none 8"),
        "end-not-repeated": (h, a, "move A; move; mark; lock", ""),
        "ordinary-hover-waits-for-ack": (h, a, "move A; lock; ack 1 1; mark; unlock; ack 1 2", "over A"),
        "ack-covers-earlier": (h, a, "move A; ack 1 1; move; ack 1 2; move A; ack 1 3; move; lock; unlock; ack 1 4; "
                               "move A; mark; move; ack 1 6; outstanding 1 0", "none 1"),
        "ack-kinds-apart": (hp, {"A": HS}, "move A; wheel 1; ack 3 1; outstanding 3 0; outstanding 1 1; mark", ""),
        "steps-count-dropped-on-leave": (p, {"A": STEPS_V, "B": STEPS_V}, "move A; wheel 1; mark; wheel 2; move B; ack 3 1", ""),
        "steps-count-dropped-on-target-change": (p, {"A": STEPS_V}, "move A; wheel 1; mark; wheel 2; commit next; ack 3 1", ""),
        "steps-count-dropped-on-lock": (p, {"A": STEPS_V}, "move A; wheel 1; mark; wheel 2; lock; ack 3 1; unlock", ""),
        "late-ack-accepted": (h, a, "move A; move; ack 1 2; mark; ack 1 1; outstanding 1 0", ""),
        "repeated-ack-accepted": (h, a, "move A; mark; ack 1 1; ack 1 1; ack 1 1; outstanding 1 0", ""),
        "late-ack-after-lock": (h, a, "move A; lock; mark; ack 1 1; ack 1 2; outstanding 1 0", ""),
        "dismissal-and-cancel-leave-hover": (
            h, a | popout, "move P; ack_all; mark; dismiss; ack_all; up; hide; commit bar; move A; show; cancel_action",
            "none 3; act 2; act 3"),
        "steps-wait-when-hover-cannot-be-current": (hp, {"A": HP, "B": HP | STEPS_V},
                                                    OVER_B_THEN_A + "wheel 1; ack_all", "over B; steps 1,0"),
        "admitted-click-survives-leave-and-reenter": (hp, ab, "move A; mark; move B; down; move; move B; up",
                                                      "over B; press B; none 1; over B; end 1; act 1 B"),
        "admitted-click-eight-obligations": (
            hp, ab, "move A; mark; move B; down; move; move B; up; cancel_action; lock; outstanding 1 5",
            "over B; press B; none 1; over B; end 1; act 1 B; act 3 B; none 8"),
        "held-reentry-with-ack": (hp, {"B": HP}, "move B; ack_all; down; mark; move; ack_all; move B; up",
                                  "none 1; over B; end 1; act 1 B"),
        "release-outside-without-ack": (hp, {"B": HP}, "move B; mark; down; move; up", "press B; none 1; end 2"),
        "press-refused-at-three-outstanding": (
            hp, ab, OVER_THREE + "mark; down; up", ""),
        "press-refused-when-hover-cannot-be-current": (hp, ab, OVER_B_THEN_A + "outstanding 1 2; down; up", ""),
        "press-refused-without-pending-action-place": (dict(press=1, places=1), {"A": PRESS},
                                                       "move A; secondary; mark; down; up", ""),
        "dismissal-during-hold-keeps-the-place": (dict(press=1, places=1), {"A": PRESS},
                                                  "move A; down; mark; due; up", "end 1; act 1 A"),
        "client-never-acks": (hp, ab, "move A; foreign_open; move B; foreign_close; down; up", "over A; none 3"),
        "bit-not-selected": ({}, {"A": 0}, "move A; down; up", "act 1 A"),
        "bit-selected-all-denied": ({}, {"A": 0}, "move A; down; up; wheel 1; down; move; up", "act 1 A"),
        "hover-only": (h, a, "move A; down; up; wheel 1", "over A; act 1 A"),
        "press-only": (p, {"A": PRESS | STEPS_V}, "move A; down; up; wheel 1", "press A; end 1; act 1 A; steps 1,0"),
        "press-and-drag": (pd, {"A": PX}, "move A 5; down; up", "press A; drag 5; drag 5 final; end 1"),
        "drag-granted-alone": (dict(drag=1), {"A": 0}, "move A; down; up", "act 1 A"),
        "still-pointer-reported-after-ack": (h, a, "move A; ack 1 1; move; move A; mark; ack 1 2", "over A"),
        "still-pointer-reported-after-unlock-and-press-end": (
            hp, {"A": HP}, "move A; ack_all; lock; ack_all; mark; unlock; hide; ack_all; down; commit next; up; show; ack_all",
            "over A; over A"),
    }


def rulings():
    """Rulings of 2026-12-31 on points that the golden cases leave open."""
    h, p, hp, hpd = dict(hover=1), dict(press=1), dict(hover=1, press=1), dict(hover=1, press=1, drag=1)
    pd, both = dict(press=1, drag=1), {"A": PX | STEPS_V}
    all_three = OVER_THREE + "mark; "
    return {
        "b-replaced-under-still-pointer": (h, {"A": HOVER}, "move A; ack_all; mark; commit next; ack_all", "none 2; over A"),
        "b-replaced-while-unacknowledged": (h, {"A": HOVER}, "move A; mark; commit next; ack 1 1; outstanding 1 1; ack 1 2",
                                            "none 2; over A"),
        "b-moved-under-still-pointer": (h, {"A": HOVER}, "move A; ack_all; mark; commit moved; ack_all", "none 2; over A"),
        "c-steps-elsewhere-during-press": (p, {"A": PRESS, "B": STEPS_V}, "move A; down; mark; move B; wheel 1; up; wait 20",
                                           "end 2"),
        "c-steps-on-pressed-target": (p, {"A": PRESS | STEPS_V}, "move A; down; mark; wheel 1; up", "steps 1,0; end 1; act 1 A"),
        "d-flags-added-during-press": (hp, {"A": HP}, f"move A; down; mark; commit {HP | STEPS_V}; up", "end 3:2"),
        "d-drag-flag-removed-during-drag": (hpd, {"A": HOVER | PX}, f"move A 64; down; mark; commit {HP}; up",
                                            "drag 64 final; end 3:2"),
        "d-hover-flag-removed-during-press": (hp, {"A": HP}, f"move A; down; mark; commit {PRESS}; up", "none 2; end 3:2"),
        "d-hover-flag-removed": (hp, {"A": HP}, f"move A; mark; commit {PRESS}", "none 2"),
        "d-other-flag-changed-while-hovered": (hp, {"A": HP}, f"move A; mark; commit {HOVER}; ack_all", ""),
        "d-steps-dropped-on-flag-change": (p, {"A": STEPS_V}, f"move A; wheel 1; mark; wheel 2; commit {STEPS}; ack 3 1", ""),
        "e-release-restores-hover-before-final": (hpd, {"A": HOVER | PX}, "move A 10; ack_all; down; ack_all; mark; move; move A 20; up",
                                                  "none 1; over A; drag 20 final; end 1"),
        "f-press-without-hover-at-three": (hp, {"A": HP, "B": HP, "C": PRESS}, all_three + "move C; down; up",
                                           "none 1; press C; end 1; act 1 C"),
        "f-press-with-hover-at-three": (hp, {"A": HP, "B": HP}, all_three + "down; up", ""),
        "f-press-without-hover-needs-its-place": (hp | {"places": 1}, {"A": HP, "B": HP, "C": PRESS},
                                                  all_three + "move C; down; up", "none 1"),
        "g-steps-and-drag-on-one-target": (pd, both, "move A 10; wheel 1; ack_all; down; up",
                                           "steps 1,0; press A; drag 10; drag 10 final; end 1"),
        "g-outstanding-step-allows-drag": (pd, both, "move A 10; wheel 1; mark; down; outstanding 3 1; ack 3 1; outstanding 3 0; up",
                                           "press A; drag 10; drag 10 final; end 1"),
        "g-waiting-steps-discarded-at-drag": (pd, both, "move A 10; wheel 1; wheel 2; mark; down; up; ack_all; wait 20",
                                              "press A; drag 10; drag 10 final; end 1"),
        "g-wheel-dropped-during-drag": (pd, both, "move A 10; down; mark; wheel 3; up; ack_all; wait 20", "drag 10 final; end 1"),
        "g-fresh-steps-after-drag": (pd, both, "move A 10; wheel 1; down; wheel 3; up; mark; wheel 2; outstanding 3 1; ack 3 1",
                                     "steps 2,0"),
        "g-refused-drag-keeps-waiting-steps": (pd, both, "move A 10; down; up; wheel 1; wheel 2; mark; down; up; ack 3 1",
                                               "steps 2,0"),
        "action-cancel-repeats-its-event": (p, {"A": PRESS}, "move A; down; up; mark; cancel_action; down; up",
                                            "act 3 A; press A; end 1; act 1 A"),
    }


def unlisted():
    """Rulings of 2026-12-31 that the golden table does not list yet."""
    h, p, hp, hpd = dict(hover=1), dict(press=1), dict(hover=1, press=1), dict(hover=1, press=1, drag=1)
    own = {"A": HP, "P": (HP, {"popout": True})}
    dismissed = "move P; ack_all; dismiss; ack_all; "
    return {
        "h-held-target-left-under-own-popout": (hp, {"A": HP}, "move A; ack_all; down; commit popout; mark; move; up", "none 1; end 2"),
        "h-held-target-replaced-under-own-popout": (hp, {"A": HP}, "move A; ack_all; down; commit popout; mark; commit popout-next; up",
                                                    "none 2; end 3:2"),
        "h-release-under-own-popout-in-order": (hpd, {"A": HOVER | PX}, "move A 10; ack_all; down; ack_all; mark; commit popout; "
                                                "move; move A 20; up", "none 1; over A; drag 20 final; end 1; none 3"),
        "h-held-click-under-own-popout": (h, {"A": HOVER}, "move A; ack_all; down; commit popout; mark; up", "act 1 A; none 3"),
        "h-held-click-keeps-hover": (h, {"A": HOVER, "B": HOVER}, "move A; ack_all; down; mark; move B; ack_all; up", "none 1; over B"),
        "h-held-click-keeps-steps": (p, {"A": STEPS_V, "B": STEPS_V}, "move A; down; move B; wheel 1; move A; wheel 2; up",
                                     "steps 2,0; act 1 A"),
        "h-dismissed-popout-takes-no-press": (hp, own, dismissed + "up; mark; move P; down; up; move A; down; up; commit bar",
                                              "over A"),
        "h-barrier-waits-for-the-release": (hp, own, dismissed + "move A; commit bar; mark; ack_all; up", "over A"),
        "h-barrier-waits-for-the-withdrawal": (hp, own, dismissed + "move A; up; mark; ack_all; commit bar", "over A"),
        "h-barrier-survives-a-lock": (hp, own, dismissed + "move A; lock; commit bar; unlock; mark; ack_all; up", "over A"),
        # The second press was swallowed too, so its release is owed as well.
        "h-barrier-waits-for-a-second-release": (hp, own, dismissed + "up; move A; down; commit bar; mark; ack_all; up", "over A"),
        "h-lost-device-settles-its-release": (hp, own, dismissed + "commit bar; mark; device_lost; move A", "over A"),
        "h-lost-device-ends-a-press": (hp, {"A": HP}, "move A; down; mark; device_lost", "none 7; end 3:7"),
        # The client was told of A. The pointer is on B, whose over still waits for an ack.
        "h-reported-target-replaced-behind-a-waiting-over": (h, {"A": HOVER, "B": HOVER},
                                                             "move A; move B; mark; commit first-next; ack 1 1; outstanding 1 1; ack 1 2",
                                                             "none 2; over B"),
        "h-reported-target-withdrawn-behind-a-waiting-over": (h, {"A": HOVER, "B": HOVER},
                                                              "move A; move B; mark; commit without-first; ack 1 1; ack 1 2",
                                                              "none 2; over B"),
    }


def brief(r):
    name = r["send"]
    if name == "PointerHover":
        return f"over {r['over'][0]}" if r["over"] else f"none {r['reason']}"
    if name == "PointerPress":
        return f"press {r['target'][0]}"
    if name == "PointerPressEnd":
        return f"end {r['outcome']}" + (f":{r['reason']}" if r["reason"] else "")
    if name == "PointerDrag":
        return f"drag {r['x']}" + " final" * r["final"]
    if name == "PointerSteps":
        return "steps {},{}".format(*r["steps"])
    return f"act {r['kind']}" + (f" {r['target'][0]}" if r["target"] else "")


def run(limits, targets, script):
    s, shown, visible = Session(targets, **limits), [], True
    scenes = {"same": targets, "empty": {"Z": 0}, "bar": {n: f for n, f in targets.items() if n != "P"},
              "popout": targets | {"P": (HOVER, {"popout": True})}, "plain-popout": targets | {"P": (0, {"popout": True})},
              "moved": {n: (f, {"bounds": 2}) for n, f in targets.items() if not isinstance(f, tuple)},
              "popout-next": {n: (f, {"generation": 2}) for n, f in targets.items()} | {"P": (HOVER, {"popout": True})},
              "first-next": targets | {"A": (targets.get("A"), {"generation": 2})},
              "without-first": {n: f for n, f in targets.items() if n != "A"},
              "next": {n: (f, {"generation": 2}) for n, f in targets.items() if not isinstance(f, tuple)}}
    if script == "sweep":
        s.move("A", 0)
        s.down()
        for x in range(1000):
            s.ack_all()
            s.wait(1)
            s.move("A", x // 4)
        s.wait(2)
        s.up()
        return s, None
    for step in script.split("; "):
        op, *args = step.split()
        args = [int(v) if v.lstrip("-").isdigit() else v for v in args]
        before = len(s.out)
        if op == "mark":
            shown = []
        elif op in ("hide", "show"):
            visible = op == "show"
        elif op == "outstanding":
            assert s.outstanding(args[0]) == args[1], (script, step, s.outstanding(args[0]))
        elif op == "commit":
            s.commit(dict.fromkeys(targets, args[0]) if isinstance(args[0], int) else scenes[args[0]])
        else:
            getattr(s, op)(*(args or ([None] if op == "move" else [])))
        if visible:
            shown += [brief(r) for r in s.out[before:] if "send" in r]
    return s, "; ".join(shown)


# The golden table as frozen at 61e376da4 and again at 665dd714f: lines and SHA-256.
# Later rows only add to it, with one exception. The ruling that a target may take both
# steps and drag removed this refusal, so it is put back before hashing.
FROZEN = ((74, "e1b4a6371ac646eb0142539c9b0c80c2836e3172aafe1b700d298672b0d46fbb"),
          (93, "4980950128d6a4a1578421d0d4bb5f5b2449119792286b4332883dc47341ada8"))
REMOVED = 62, "refuse\tsteps-and-drag\t0 1 1\tPRESS DRAG_X STEPS_VERTICAL\tboth on one row\tcommit malformed\n"

# These golden cells describe the outcome in words or leave out records that
# precede it, so the kinds in the text cannot be compared one for one.
IN_WORDS = {"hover-repaint-same-target", "drag-one-axis", "drag-rate", "press-and-drag", "steps-wait-when-hover-cannot-be-current",
            "ack-covers-earlier", "bit-selected-all-denied", "still-pointer-reported-after-unlock-and-press-end",
            "client-never-acks"}


def named(cell):
    """The records a golden cell lists, in order."""
    cell = re.sub(r"\b(no|nothing for|with no) [^;,]*", "", cell)
    return [m[0] + (m[1] or "") for m in re.findall(r"(Pointer(?:Hover|PressEnd|Press|Drag|Steps)|Action)(\(kind \d)?", cell)]


def in_brief(cell):
    """The records of a ruling's cell, in the form that brief() gives. A press with no name is A's."""
    cell = re.sub(r"\bno [^;,]*", "", cell)
    forms = ((r"PointerHover\(over (?:new )?(\w)\)", "over {}"), (r"PointerHover\(none, reason (\d)\)", "none {}"),
             (r"PointerPress\b(?:\((\w)\))?", "press {}"), (r"PointerPressEnd\(outcome 3, reason (\d)\)", "end 3:{}"),
             (r"PointerPressEnd\(outcome (\d)\)", "end {}"), (r"PointerDrag\(x (\d+), final 1\)", "drag {} final"), (r"PointerDrag\(x (\d+)\)", "drag {}"),
             (r"PointerSteps\((\d), (\d)\)", "steps {},{}"), (r"Action\(kind (\d)", "act {}"))
    found = [(m.start(), text.format(*(g or "A" for g in m.groups()))) for form, text in forms for m in re.finditer(form, cell)]
    assert len(found) == len(named(cell)), cell
    return [text for _, text in sorted(found)]


def in_flags(cell):
    """Target flags from "HOVER PRESS on A B, PRESS on C". Without a name they are A's."""
    targets = {}
    for part in cell.split(", "):
        flags, _, names = part.partition(" on ")
        targets |= dict.fromkeys((names or "A").split(), sum(FLAGS[f] for f in flags.split()))
    return targets


def check_golden():
    lines = GOLDEN.read_text().splitlines(keepends=True)
    assert REMOVED[1] not in lines, "the withdrawn refusal is back"
    first = FROZEN[0][0] - 1
    added = [line.rstrip("\n").split("\t") for line in lines[first:]]
    rows = [line.rstrip("\n").split("\t") for line in lines[:first] if not line.startswith("#")]
    lines.insert(*REMOVED)
    for count, digest in FROZEN:
        assert hashlib.sha256("".join(lines[:count]).encode()).hexdigest() == digest, "a frozen row changed"
    cases = {r[1]: r for r in rows if r[0] != "refuse"}
    known = scenarios()
    assert cases.keys() == known.keys(), cases.keys() ^ known.keys()
    for name, (limits, targets, script, expected) in known.items():
        given = [limits.get(k, 0) for k in ("hover", "press", "drag")]
        if cases[name][2] != "none":
            assert cases[name][2].split() == [str(g) for g in given], name
        s, shown = run(limits, targets, script)
        assert shown == expected, (name, shown, expected)
        assert not problems(s.out), (name, problems(s.out))
        if name not in IN_WORDS:
            kinds = [r.split()[0] for r in expected.split("; ") if r]
            words = {"over": "PointerHover", "none": "PointerHover", "press": "PointerPress", "end": "PointerPressEnd",
                     "drag": "PointerDrag", "steps": "PointerSteps"}
            text = [t.split("(")[0] for t in named(cases[name][5])]
            assert [words.get(k, "Action") for k in kinds] == text, (name, expected, text)
    ruled = {r[1]: r for r in added if r[0] != "refuse"}
    assert ruled.keys() == rulings().keys(), ruled.keys() ^ rulings().keys()
    for name, (limits, targets, script, expected) in rulings().items():
        assert ruled[name][2].split() == [str(limits.get(k, 0)) for k in ("hover", "press", "drag")], name
        assert in_flags(ruled[name][3]) == targets, (name, in_flags(ruled[name][3]), targets)
        records = [re.sub(r"^(act \d) \w$", r"\1", r) for r in expected.split("; ") if r]
        assert in_brief(ruled[name][5]) == records, (name, in_brief(ruled[name][5]), records)
        s, shown = run(limits, targets, script)
        assert shown == expected, (name, shown, expected)
        assert not problems(s.out), (name, problems(s.out))
    for name, (limits, targets, script, expected) in unlisted().items():
        s, shown = run(limits, targets, script)
        assert shown == expected, (name, shown, expected)
        assert not problems(s.out), (name, problems(s.out))
    # drag-rate: at most 60 values in the second, then the final one at once.
    drags = [r for r in run(*known["drag-rate"][:3])[0].out if r.get("send") == "PointerDrag"]
    assert 55 <= len(drags[:-1]) <= 61 and drags[-1]["final"], len(drags)

    both = PX | STEPS_V  # flags, bit, hover, press, drag
    denied = {"g-without-press-grant": (both, 1, 0, 0, 1), "g-without-drag-grant": (both, 1, 0, 1, 0),
              "g-without-press": (both & ~PRESS, 1, 0, 1, 1), "g-without-bit": (both, 0, 0, 1, 1)}
    assert flags_ok(both, 1, 0, 1, 1) and not any(flags_ok(*c) for c in denied.values())
    for row in [r for r in added if r[1] in denied]:
        flags, bit, *given = denied.pop(row[1])
        assert row[0] == "refuse" and "malformed" in row[5] and in_flags(row[3]) == {"A": flags}, row
        assert not bit or row[2].split() == [str(g) for g in given], row
    assert not denied, denied.keys()

    malformed = {r[1]: r[4].split("(")[0] for r in added if r[0] == "refuse" and r[1][:2] != "g-"}
    assert malformed == {"none-reason-0": "PointerHover", "cancelled-0": "PointerPressEnd", "cancelled-1": "PointerPressEnd"}
    table = {(name, case): (data, good) for case, name, data, good in vectors()}
    for case, name in malformed.items():
        data, good = table[name, case]
        assert not good and decode(name, data) is None, case
        # Only the reason is wrong: with a permitted one the same bytes are accepted.
        offset = 114 if name == "PointerHover" else 42
        assert decode(name, data[:offset] + b"\x02\x00" + data[offset + 2 :]), case

    refused = {r[1] for r in rows if r[0] == "refuse"}
    commits = {  # flags, bit, hover, press, drag
        "flag-without-bit": (HOVER, 0, 1, 1, 1), "hover-flag-denied": (HOVER, 1, 0, 1, 0),
        "drag-without-press": (DRAG_X, 1, 0, 1, 1),
        "unknown-flag": (64, 1, 1, 1, 1), "press-flag-denied": (PRESS, 1, 1, 0, 0),
        "steps-flag-denied": (STEPS_V, 1, 1, 0, 0), "drag-flag-denied": (PX, 1, 1, 1, 0),
        "drag-row-without-press-grant": (PX, 1, 0, 0, 1),
    }
    limits = {"limits-rate-not-whole": (0, 1, 1, 256, 60500), "limits-drag-fields-with-drag-denied": (0, 0, 0, 1024, 0)}
    acks = {"ack-kind-out-of-range": (4, 1), "ack-wrong-grant": (1, 1, False), "ack-above-sent": (1, 9),
            "ack-sequence-zero": (1, 0)}
    assert refused == commits.keys() | limits.keys() | acks.keys()
    assert not any(flags_ok(*c) for c in commits.values()) and not any(limits_ok(*v) for v in limits.values())
    for args in acks.values():
        s = Session({"A": HOVER}, hover=1)
        s.move("A")
        try:
            s.ack(*args)
        except Fatal:
            continue
        raise AssertionError(args)


# ---- Random input, and rules broken on purpose. ----


def fuzz(seed, broken="", length=100):
    rng = random.Random(seed)
    limits = {k: int(rng.random() < 0.85) for k in ("hover", "press", "drag")} | {"places": rng.randint(1, 4)}
    choices = [f for f in range(64) if flags_ok(f, True, limits["hover"], limits["press"], limits["drag"])]
    # Mostly targets that ask for something, or little would happen.
    choices += [f for f in choices if f & HOVER and f & (PRESS | STEPS)] * 3
    bar = {n: rng.choice(choices) for n in "ABC"}
    s = Session(bar, **limits)
    s.broken = broken
    generation = 1
    for _ in range(length):
        if s.locked and rng.random() < 0.3:
            s.unlock()
        if s.foreign and rng.random() < 0.3:
            s.foreign_close()
        op = rng.choices(("move", "down", "up", "ack", "wheel", "wait", "secondary", "commit", "lock", "foreign",
                          "ack_action", "dismiss", "cancel_action"),
                         (30, 14, 14, 8, 8, 10, 4, 5, 2, 2, 8, 1, 2))[0]
        if op == "move":
            s.move(rng.choice([*"ABCP", None]), rng.randint(-50, 400), rng.randint(-50, 400))
        elif op == "ack":
            kind = rng.randint(1, 3)
            if s.sent[kind]:
                s.ack(kind, rng.randint(1, s.sent[kind]))
        elif op == "wheel":
            s.wheel(rng.randint(-20, 20), rng.randint(-20, 20))
        elif op == "wait":
            s.wait(rng.choice((1, 5, 20, 100)))
        elif op == "commit":
            generation += rng.randint(0, 1)
            if rng.random() < 0.4:
                bar[rng.choice("ABC")] = rng.choice(choices)
            scene = {n: (f, {"generation": generation}) for n, f in bar.items() if rng.random() < 0.9}
            if rng.random() < 0.3:
                scene["P"] = (rng.choice(choices), {"popout": True})
            s.commit(scene or {"Z": 0})
        elif op == "lock":
            s.lock()
        elif op == "dismiss":
            if s.pointer != "P" and not s.held and not s.locked and any(t["popout"] for t in s.targets.values()):
                s.dismiss()
        elif op == "foreign":
            s.foreign_open()
        else:
            getattr(s, op)()
    if s.locked:
        s.unlock()
    s.up()
    s.move(None)
    return s.out


BROKEN = """no-flush no-over-at-release ordinary-ignores-acks required-ignores-acks admit-at-three no-end no-final
outside-is-inside secondary-on-track drag-press-ignores-acks no-rate no-clamp lock-keeps-hover ack-goes-back
no-retry steps-survive admit-without-place none-without-reason cancel-without-reason replaced-directly
steps-elsewhere-during-press press-outlives-flags lost-hover-is-silent final-before-over
three-blocks-every-press cancel-has-new-event cancel-lowers-the-mark cancel-names-another-target steps-during-drag drag-keeps-steps step-blocks-drag refused-press-drops-steps
click-frees-hover dismissed-popout-takes-presses lock-ends-the-barrier replaced-behind-a-waiting-over""".split()
# These need a particular input, or show only as a missing or stale record.
NEEDS_INPUT = {"no-retry": "still-pointer-reported-after-ack", "steps-survive": "steps-count-dropped-on-leave",
               "outside-is-inside": "press-release-outside", "admit-without-place": "press-no-room",
               "ack-goes-back": "late-ack-accepted", "no-rate": "drag-rate",
               "three-blocks-every-press": "f-press-without-hover-at-three",
               "step-blocks-drag": "g-outstanding-step-allows-drag",
               "drag-keeps-steps": "g-waiting-steps-discarded-at-drag",
               "refused-press-drops-steps": "g-refused-drag-keeps-waiting-steps",
               "click-frees-hover": "h-held-click-keeps-hover",
               "dismissed-popout-takes-presses": "h-dismissed-popout-takes-no-press",
               "lock-ends-the-barrier": "h-barrier-survives-a-lock"}


def check_crossing():
    """A cancel and the ack of its action may pass each other."""
    s, _ = run(dict(press=1), {"A": PRESS}, "move A; down; up; cancel_action")
    ack = {"ack_action": s.out[-1]["event_id"]}
    assert not problems(s.out + [ack]) and not problems(s.out[:-1] + [ack, s.out[-1]])
    assert problems(s.out + [s.out[-1]]) and problems(s.out + [ack, ack])


def check_random(count=4000):
    for seed in range(count):
        found = problems(fuzz(seed), finished=True)
        assert not found, (seed, found[:3])
    for rule in BROKEN:
        if rule in NEEDS_INPUT:
            limits, targets, script, expected = (scenarios() | rulings() | unlisted())[NEEDS_INPUT[rule]]
            Session.broken = rule
            try:
                s, shown = run(limits, targets, script)
                caught = shown != expected or bool(problems(s.out))
            except AssertionError:  # an "outstanding" count in the script
                caught = True
            finally:
                Session.broken = ""
        else:
            caught = any(problems(fuzz(seed, rule), finished=True) for seed in range(count))
        assert caught, f"nothing noticed: {rule}"


def main(args):
    if args == ["vectors"]:
        print("# case\trecord\tkind\tbytes\tresult")
        for case, name, data, good in vectors():
            print(case, name, BODIES[name][0], data.hex(), "accept" if good else "refuse", sep="\t")
    elif args == ["scenarios"]:
        for name, (limits, targets, script, _) in (scenarios() | rulings() | unlisted()).items():
            print(json.dumps({"case": name, "input": script, "trace": run(limits, targets, script)[0].out}))
    elif len(args) == 2 and args[0] == "trace":
        found = problems([json.loads(line) for line in open(args[1]) if line.strip()])
        print("\n".join(found) or "ok")
        return bool(found)
    elif not args:
        check_layout()
        table = list(vectors())
        for case, name, data, good in table:
            assert (decode(name, data) is not None) == good, (name, case)
        check_golden()
        check_crossing()
        check_random()
        print(f"ok: 6 layouts, {len(table)} record vectors, {len(scenarios())} ordered cases, 14 refusals, "
              f"{len(rulings())} ruling cases with 7 refusals, "
              f"{len(unlisted())} cases not in the table yet, "
              f"4000 random runs, {len(BROKEN)} broken rules noticed")
    else:
        print(__doc__, file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
