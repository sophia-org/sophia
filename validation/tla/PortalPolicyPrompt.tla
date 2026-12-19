------------------------- MODULE PortalPolicyPrompt -------------------------
EXTENDS Naturals

\* Two questions, one possible provider replacement and one lock/unlock.
\* A buffered reply may still await its final transport write.
CONSTANTS MatchAnswer, GuardWrite, PinInterval, SeparateSlot
VARIABLES generation, number, interval, heldAt, phase, seen, buffered, other, errors
vars == <<generation, number, interval, heldAt, phase, seen, buffered, other, errors>>
Question == <<generation, number>>
Current == phase = "waiting" /\ heldAt = interval

Init == /\ generation = 1 /\ number = 0 /\ interval = 1 /\ heldAt = 0
        /\ phase = "idle" /\ seen = {} /\ buffered = <<0,0>>
        /\ other = FALSE /\ errors = {}

Ask ==
    /\ phase = "idle" /\ number < 2
    /\ number' = number+1 /\ heldAt' = interval /\ phase' = "waiting"
    /\ UNCHANGED <<generation, interval, seen, buffered, other, errors>>

Read ==
    /\ Current /\ buffered = <<0,0>> /\ buffered' = Question
    /\ UNCHANGED <<generation, number, interval, heldAt, phase, seen, other, errors>>

Send ==
    /\ buffered # <<0,0>> /\ buffered' = <<0,0>>
    /\ LET live == Current /\ buffered = Question
           deliver == ~GuardWrite \/ live
       IN /\ seen' = IF deliver THEN seen \cup {buffered} ELSE seen
          /\ errors' = IF deliver /\ ~live THEN errors \cup {"read"} ELSE errors
    /\ UNCHANGED <<generation, number, interval, heldAt, phase, other>>

Approve(q) ==
    /\ Current /\ q \in seen /\ Question \in seen
    /\ MatchAnswer => q = Question
    /\ phase' = "released"
    /\ errors' = IF q = Question THEN errors ELSE errors \cup {"answer"}
    /\ UNCHANGED <<generation, number, interval, heldAt, seen, buffered, other>>

\* Cancellation, denial, owner loss or expiry before approval.
Refuse ==
    /\ phase = "waiting" /\ phase' = "idle"
    /\ UNCHANGED <<generation, number, interval, heldAt, seen, buffered, other, errors>>

\* A completed decision releases the original work to the worker. Only the
\* worker can grant it. A renewed interval must not revive the old work.
Admit ==
    /\ phase = "released" /\ phase' = "idle"
    /\ errors' = IF ~PinInterval /\ interval # heldAt THEN errors \cup {"interval"} ELSE errors
    /\ UNCHANGED <<generation, number, interval, heldAt, seen, buffered, other>>

Replace ==
    /\ generation = 1 /\ generation' = 2
    /\ phase' = IF phase = "waiting" THEN "idle" ELSE phase
    /\ UNCHANGED <<number, interval, heldAt, seen, buffered, other, errors>>

LockUnlock ==
    /\ interval = 1 /\ interval' = 2
    /\ UNCHANGED <<generation, number, heldAt, phase, seen, buffered, other, errors>>

OtherWork ==
    /\ ~other /\ (SeparateSlot \/ phase # "waiting") /\ other' = TRUE
    /\ UNCHANGED <<generation, number, interval, heldAt, phase, seen, buffered, errors>>

Next == Ask \/ Read \/ Send \/ Refuse \/ Admit \/ Replace \/ LockUnlock \/ OtherWork
        \/ (\E q \in seen : Approve(q))
Spec == Init /\ [][Next]_vars
ExactAnswer == "answer" \notin errors
CurrentRead == "read" \notin errors
SameInterval == "interval" \notin errors
IndependentProgress == ~other => ENABLED OtherWork
=============================================================================
