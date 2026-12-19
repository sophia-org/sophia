------------------------- MODULE PortalNotifications -----------------------
EXTENDS Naturals

\* One sender, two generations, and two presentations. A buffered read,
\* an issued click and its receipt can each outlive their authority.
CONSTANTS FenceRead, SameFrame, SameTicket, FenceResult, Spend
VARIABLES ticket, live, buffer, delivered, frame, issued, receipt, results, errors
vars == <<ticket, live, buffer, delivered, frame, issued, receipt, results, errors>>
None == <<0, 0>>

Init ==
    /\ ticket = 1 /\ live = TRUE /\ buffer = 0 /\ delivered = 0
    /\ frame = None /\ issued = None /\ receipt = 0
    /\ results = 0 /\ errors = {}

Replace ==
    /\ live /\ ticket = 1 /\ results = 0 /\ ticket' = 2
    /\ UNCHANGED <<live, buffer, delivered, frame, issued, receipt, results, errors>>

\* A lost sender, presenter or security interval cannot come back.
Retire ==
    /\ live /\ live' = FALSE
    /\ UNCHANGED <<ticket, buffer, delivered, frame, issued, receipt, results, errors>>

Read ==
    /\ live /\ results = 0 /\ buffer = 0 /\ buffer' = ticket
    /\ UNCHANGED <<ticket, live, delivered, frame, issued, receipt, results, errors>>

Send ==
    /\ buffer # 0 /\ buffer' = 0
    /\ LET valid == live /\ buffer = ticket /\ results = 0
       IN /\ delivered' = IF valid \/ ~FenceRead THEN buffer ELSE delivered
          /\ errors' = IF ~valid /\ ~FenceRead THEN errors \cup {"read"} ELSE errors
    /\ UNCHANGED <<ticket, live, frame, issued, receipt, results>>

\* The same ticket can be drawn again on a different candidate.
Present ==
    /\ live /\ delivered # 0 /\ frame[2] < 2
    /\ frame' = <<delivered, frame[2]+1>>
    /\ UNCHANGED <<ticket, live, buffer, delivered, issued, receipt, results, errors>>

Click ==
    /\ live /\ results = 0 /\ frame[1] = ticket /\ issued = None
    /\ issued' = frame
    /\ UNCHANGED <<ticket, live, buffer, delivered, frame, receipt, results, errors>>

\* An exact, timely Consumed can arrive after a new flip.
Ack ==
    /\ issued # None /\ receipt = 0 /\ (SameFrame => issued = frame)
    /\ receipt' = issued[1]
    /\ errors' = IF issued = frame THEN errors ELSE errors \cup {"frame"}
    /\ UNCHANGED <<ticket, live, buffer, delivered, frame, issued, results>>

Settle ==
    /\ receipt # 0 /\ results < 2 /\ (Spend => results = 0)
    /\ (FenceResult => live) /\ (SameTicket => receipt = ticket)
    /\ results' = results+1
    /\ errors' = errors \cup (IF receipt # ticket THEN {"replace"} ELSE {})
                        \cup (IF ~live THEN {"retired"} ELSE {})
    /\ UNCHANGED <<ticket, live, buffer, delivered, frame, issued, receipt>>

Next == Replace \/ Retire \/ Read \/ Send \/ Present \/ Click \/ Ack \/ Settle
Spec == Init /\ [][Next]_vars
CurrentRead == "read" \notin errors
PresentedAck == "frame" \notin errors
SamePublication == "replace" \notin errors
LiveResult == "retired" \notin errors
OneResult == results <= 1
=============================================================================
