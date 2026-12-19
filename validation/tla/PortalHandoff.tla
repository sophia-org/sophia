--------------------------- MODULE PortalHandoff ---------------------------
EXTENDS Naturals

\* One provisioned grant. A staged local file is still invisible.
\* A change of generation, expiry, disconnect or a lock cycle is permanent.
CONSTANTS OnePacket, NoReplace, Revalidate, GuardReceipt, Spend
VARIABLES op, phase, packet, live, occupied, effects, errors
vars == <<op, phase, packet, live, occupied, effects, errors>>
Init ==
    /\ op \in {"open", "save", "uri"} /\ phase = "offered"
    /\ packet = "empty" /\ live = TRUE /\ occupied = FALSE
    /\ effects = 0 /\ errors = {}

Receive ==
    /\ op # "uri" /\ phase \in {"offered", "staged"} /\ live
    /\ packet \in {"empty", "bound"}
    /\ packet' \in IF packet = "empty" THEN {"bound", "wrong"} ELSE {"extra"}
    /\ UNCHANGED <<op, phase, live, occupied, effects, errors>>

Correct == IF op = "save" THEN packet = "bound" ELSE packet = "empty"
Acceptable == Correct \/ (~OnePacket /\ op = "save" /\ packet = "extra")

Select ==
    /\ phase = "offered" /\ live /\ Acceptable
    /\ phase' = "staged"
    /\ UNCHANGED <<op, packet, live, occupied, effects, errors>>

Collide ==
    /\ op = "save" /\ ~occupied /\ effects = 0 /\ occupied' = TRUE
    /\ UNCHANGED <<op, phase, packet, live, effects, errors>>

Retire ==
    /\ live /\ live' = FALSE
    /\ UNCHANGED <<op, phase, packet, occupied, effects, errors>>

Commit ==
    /\ phase = "staged" /\ effects < 2 /\ Acceptable
    /\ Revalidate => live
    /\ NoReplace => ~occupied
    /\ effects' = effects+1 /\ phase' = "receipt"
    /\ errors' = errors \cup (IF occupied THEN {"replace"} ELSE {})
                        \cup (IF ~live THEN {"late"} ELSE {})
                        \cup (IF ~Correct THEN {"custody"} ELSE {})
    /\ UNCHANGED <<op, packet, live, occupied>>

Send ==
    /\ phase = "receipt" /\ (GuardReceipt => live)
    /\ phase' = "done"
    /\ errors' = IF live THEN errors ELSE errors \cup {"receipt"}
    /\ UNCHANGED <<op, packet, live, occupied, effects>>

Replay ==
    /\ ~Spend /\ phase = "done" /\ effects = 1 /\ phase' = "offered"
    /\ packet' = "empty"
    /\ UNCHANGED <<op, live, occupied, effects, errors>>

Next == Receive \/ Select \/ Collide \/ Retire \/ Commit \/ Send \/ Replay
Spec == Init /\ [][Next]_vars
ExactCustody == "custody" \notin errors
Preserved == "replace" \notin errors
LiveCommit == "late" \notin errors
LiveReceipt == "receipt" \notin errors
Once == effects <= 1
=============================================================================
