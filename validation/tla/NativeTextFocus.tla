--------------------------- MODULE NativeTextFocus ---------------------------
EXTENDS Naturals

\* Two leases with two revisions each. Start after the Focus receipt.
\* A method can retain an obsolete question. One unsent read survives a cut.
CONSTANTS MatchQuestion, GuardSend, KeepDeadline, OwnPress
VARIABLES lease, rev, phase, age, left, asked, wire, held, errors
vars == <<lease, rev, phase, age, left, asked, wire, held, errors>>
Current == <<lease, rev>>
Live == phase # "ended"
Init == /\ lease = 1 /\ rev = 1 /\ phase = "idle"
        /\ age = 0 /\ left = 0 /\ asked = {} /\ wire = 0 /\ held = 0 /\ errors = {}

Press ==
    /\ phase = "idle" /\ rev <= 2 /\ held = 0
    /\ held' = lease /\ phase' = "method" /\ age' = 0 /\ left' = 2
    /\ asked' = asked \cup {Current}
    /\ UNCHANGED <<lease, rev, wire, errors>>

QueueRead ==
    /\ phase \in {"method", "editor"} /\ wire = 0 /\ wire' = lease
    /\ UNCHANGED <<lease, rev, phase, age, left, asked, held, errors>>

Deliver ==
    /\ wire # 0 /\ wire' = 0
    /\ GuardSend => (Live /\ wire = lease)
    /\ errors' = IF Live /\ wire = lease THEN errors ELSE errors \cup {"disclosure"}
    /\ UNCHANGED <<lease, rev, phase, age, left, asked, held>>

DropRead ==
    /\ wire # 0 /\ (~Live \/ wire # lease) /\ wire' = 0
    /\ UNCHANGED <<lease, rev, phase, age, left, asked, held, errors>>

Answer(q) ==
    /\ phase = "method" /\ q \in asked
    /\ MatchQuestion => q = Current
    /\ phase' = "editor" /\ left' = IF KeepDeadline THEN left ELSE 2
    /\ errors' = IF q = Current THEN errors ELSE errors \cup {"answer"}
    /\ UNCHANGED <<lease, rev, age, asked, wire, held>>

Ack ==
    /\ phase = "editor" /\ rev' = rev+1 /\ phase' = "idle"
    /\ age' = 0 /\ left' = 0
    /\ UNCHANGED <<lease, asked, wire, held, errors>>

Release ==
    /\ held # 0 /\ held' = 0
    /\ Live /\ (OwnPress => held = lease)
    /\ errors' = IF held = lease THEN errors ELSE errors \cup {"release"}
    /\ UNCHANGED <<lease, rev, phase, age, left, asked, wire>>

Absorb ==
    /\ held # 0 /\ (~Live \/ held # lease) /\ held' = 0
    /\ UNCHANGED <<lease, rev, phase, age, left, asked, wire, errors>>

Tick ==
    /\ phase \in {"method", "editor"} /\ age' = age + 1 /\ left' = left - 1
    /\ phase' = IF left = 1 THEN "ended" ELSE phase
    /\ UNCHANGED <<lease, rev, asked, wire, held, errors>>

Cut ==
    /\ Live /\ phase' = "ended"
    /\ UNCHANGED <<lease, rev, age, left, asked, wire, held, errors>>

Replace ==
    /\ ~Live /\ lease = 1 /\ lease' = 2 /\ rev' = 1
    /\ phase' = "idle" /\ age' = 0 /\ left' = 0
    /\ UNCHANGED <<asked, wire, held, errors>>

Next == Press \/ Release \/ Absorb \/ QueueRead \/ Deliver \/ DropRead \/ Tick \/ Cut \/ Replace
        \/ Ack \/ (\E q \in asked : Answer(q))
Spec == Init /\ [][Next]_vars
ExactAnswer == "answer" \notin errors
CurrentDisclosure == "disclosure" \notin errors
BoundedWait == Live => age < 2
ReleaseOwnership == "release" \notin errors
=============================================================================
