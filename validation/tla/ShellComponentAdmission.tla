--------------------- MODULE ShellComponentAdmission ---------------------
EXTENDS Naturals, FiniteSets

\* A validated profile starts one attempt per occupied slot. Each submits
\* one candidate before the first interleaving. One slot can reconnect
\* while the predecessor still has a native reader. Candidate numbers can
\* repeat across grants. Completion also ends this model's last reader.
CONSTANTS CheckRoles, CheckEpoch, KeepRetired, KeepDismissal
VARIABLES role, live, pending, charged, focus, replaced, pressed, swallowed
vars == <<role, live, pending, charged, focus, replaced, pressed, swallowed>>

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
    /\ pressed = {}
    /\ swallowed = FALSE

Revoke(k) ==
    /\ live' = live \ {k}
    /\ focus' = focus \ {k}
    /\ charged' = IF KeepRetired /\ k \in pending THEN charged ELSE charged \ {k}
    /\ UNCHANGED <<role, pending, replaced, pressed, swallowed>>

Replace(s) ==
    /\ Valid /\ ~replaced /\ <<s,s>> \notin live
    /\ replaced' = TRUE
    /\ live' = live \cup {Fresh(s)}
    /\ pending' = pending \cup {Fresh(s)}
    /\ charged' = charged \cup {Fresh(s)}
    /\ swallowed' = (swallowed /\ (KeepDismissal \/ <<s,s>> \notin pressed))
    /\ UNCHANGED <<role, focus, pressed>>

Complete(k) ==
    LET current == IF CheckEpoch THEN k \in live
                   ELSE \E other \in live : other[1] = k[1]
    IN /\ pending' = pending \ {k}
       /\ charged' = IF k \in live THEN charged ELSE charged \ {k}
       /\ focus' = IF current /\ role[k[1]] = "launcher" THEN {k} ELSE focus
       /\ UNCHANGED <<role, live, replaced, pressed, swallowed>>

\* One physical button. Dismissal closes the focused opening. The
\* release still belongs to the original press, even after replacement.
Dismiss ==
    /\ focus # {} /\ pressed = {}
    /\ pressed' = focus /\ swallowed' = TRUE /\ focus' = {}
    /\ UNCHANGED <<role, live, pending, charged, replaced>>

Release ==
    /\ pressed # {}
    /\ pressed' = {} /\ swallowed' = FALSE
    /\ UNCHANGED <<role, live, pending, charged, focus, replaced>>

Next == \/ \E k \in live : Revoke(k)
        \/ \E s \in Selected : Replace(s)
        \/ \E k \in pending : Complete(k)
        \/ Dismiss
        \/ Release
Spec == Init /\ [][Next]_vars

ConflictsRefuseAll == ~Valid => live = {}
FocusIsCurrent == focus \subseteq (live \ pending) /\ Cardinality(focus) <= 1
ExactCustody == charged = (live \cup pending)
DismissalOwnsRelease == pressed # {} => swallowed /\ pressed \cap focus = {}
=============================================================================
