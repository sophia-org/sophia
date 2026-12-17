--------------------- MODULE ShellComponentAdmission ---------------------
EXTENDS Naturals, FiniteSets

\* A validated profile starts one attempt per occupied slot. Each submits
\* one candidate before the first interleaving. One slot can reconnect
\* while the predecessor still has a native reader. Candidate numbers can
\* repeat across grants. Completion also ends this model's last reader.
CONSTANTS CheckRoles, CheckEpoch, KeepRetired
VARIABLES role, live, pending, charged, focus, replaced
vars == <<role, live, pending, charged, focus, replaced>>

Slots == 1..3
Selected == {s \in Slots : role[s] # "empty"}
Valid == /\ \A s,t \in Selected : s # t => role[s] # role[t]
         /\ "descriptor" \in {role[s] : s \in Selected} => Cardinality(Selected) = 1
Initial == {<<s,s>> : s \in Selected}
Fresh(s) == <<s,4>>

Init ==
    /\ role \in [Slots -> {"empty", "descriptor", "bar", "launcher", "dock"}]
    /\ live = IF CheckRoles /\ ~Valid THEN {} ELSE Initial
    /\ pending = live
    /\ charged = live
    /\ focus = {}
    /\ replaced = FALSE

Revoke(k) ==
    /\ live' = live \ {k}
    /\ focus' = focus \ {k}
    /\ charged' = IF KeepRetired /\ k \in pending THEN charged ELSE charged \ {k}
    /\ UNCHANGED <<role, pending, replaced>>

Replace(s) ==
    /\ Valid /\ ~replaced /\ <<s,s>> \notin live
    /\ replaced' = TRUE
    /\ live' = live \cup {Fresh(s)}
    /\ pending' = pending \cup {Fresh(s)}
    /\ charged' = charged \cup {Fresh(s)}
    /\ UNCHANGED <<role, focus>>

Complete(k) ==
    LET current == IF CheckEpoch THEN k \in live
                   ELSE \E other \in live : other[1] = k[1]
    IN /\ pending' = pending \ {k}
       /\ charged' = IF k \in live THEN charged ELSE charged \ {k}
       /\ focus' = IF current /\ role[k[1]] = "launcher" THEN {k} ELSE focus
       /\ UNCHANGED <<role, live, replaced>>

Next == \/ \E k \in live : Revoke(k)
        \/ \E s \in Selected : Replace(s)
        \/ \E k \in pending : Complete(k)
Spec == Init /\ [][Next]_vars

ConflictsRefuseAll == ~Valid => live = {}
FocusIsCurrent == focus \subseteq (live \ pending) /\ Cardinality(focus) <= 1
ExactCustody == charged = (live \cup pending)
=============================================================================
