------------------------ MODULE OperatorRemoteControl ------------------------
EXTENDS Naturals, FiniteSets

(***************************************************************************
 * Remote operator and agent control (t364), as authority rules only.       *
 *                                                                          *
 * The console is the physical seat and its heads. While it is locked every *
 * head is covered, including one that arrives later. Remote-only is a      *
 * separate state on top of a locked console: one live, granted human       *
 * connection may drive the desktop while the heads stay covered. It is     *
 * entered only by an accepted verdict for the current attempt, and that    *
 * attempt names the connection and the control epoch it was begun under.   *
 * The authenticator may answer any attempt it was ever given, at any time. *
 *                                                                          *
 * Every change of authority clears every grant and the agent consent, and  *
 * nothing restores them: a lock, the local takeover (a local unlock, which *
 * also ends remote-only), a remote relock, and the loss or revocation of   *
 * the remote-only holder. While the console is locked and nobody holds     *
 * remote-only, the only thing a connection may do is ask for a fresh human *
 * verdict. An accepted verdict grants its own connection and no other.     *
 * The owner, at an unlocked console or as the remote-only holder, may      *
 * switch agents on and grant an agent connection; that authority ends with *
 * the owner's. An agent can never hold remote-only.                        *
 *                                                                          *
 * Every queued effect is stamped with its connection and epoch and is      *
 * checked again at commit, so nothing accepted under ended authority is    *
 * applied later.                                                           *
 *                                                                          *
 * Local authentication, the cover proof and the input epochs are           *
 * SessionLock's; here a lock or local unlock is one step. A human's        *
 * preauthorization is its admission: withdrawing it is the loss of the     *
 * connection. The Boolean constants are the rules; each negative-control   *
 * configuration drops one, and its invariant must then fail. stale,        *
 * staleConsent, dead, badUnlock and badApply are history variables that no *
 * rule reads.                                                              *
 *************************************************************************)

CONSTANTS MaxEpoch, MaxConn, MaxSerial, MaxEffect, MaxHead,
          VerdictChecksBinding, VerdictChecksHuman, LossRelocks,
          HolderEndClearsGrants, TakeoverClosesRemote, TakeoverClearsGrants,
          GrantNeedsOwner, CommitChecksCurrent, RevokeAdvancesEpoch,
          AgentNeedsEnable, NewHeadCovered

ASSUME /\ MaxEpoch \in Nat \ {0}
       /\ MaxConn \in Nat \ {0}
       /\ MaxSerial \in Nat \ {0}
       /\ MaxEffect \in Nat \ {0}
       /\ MaxHead \in Nat \ {0}
       /\ VerdictChecksBinding \in BOOLEAN
       /\ VerdictChecksHuman \in BOOLEAN
       /\ LossRelocks \in BOOLEAN
       /\ HolderEndClearsGrants \in BOOLEAN
       /\ TakeoverClosesRemote \in BOOLEAN
       /\ TakeoverClearsGrants \in BOOLEAN
       /\ GrantNeedsOwner \in BOOLEAN
       /\ CommitChecksCurrent \in BOOLEAN
       /\ RevokeAdvancesEpoch \in BOOLEAN
       /\ AgentNeedsEnable \in BOOLEAN
       /\ NewHeadCovered \in BOOLEAN

Conns == 1..MaxConn
Kinds == {"human", "agent"}
Effects == [id : 1..MaxEffect, conn : Conns, epoch : 0..MaxEpoch]

VARIABLES console, epoch, heads, covered, live, lastConn, kind, granted,
          agentsEnabled, remoteConn, attempt, lastSerial, bind, pending,
          queue, lastEffect, stale, staleConsent, dead, badUnlock, badApply

vars == <<console, epoch, heads, covered, live, lastConn, kind, granted,
          agentsEnabled, remoteConn, attempt, lastSerial, bind, pending,
          queue, lastEffect, stale, staleConsent, dead, badUnlock, badApply>>

headVars == <<heads, covered>>
connVars == <<live, lastConn, kind>>
authVars == <<attempt, lastSerial, bind, pending, badUnlock>>
effectVars == <<queue, lastEffect, badApply>>

Init ==
    /\ console = "Unlocked"
    /\ epoch = 0
    /\ heads = {1}
    /\ covered = {}
    /\ live = {}
    /\ lastConn = 0
    /\ kind = [c \in Conns |-> "human"]
    /\ granted = {}
    /\ agentsEnabled = FALSE
    /\ remoteConn = 0
    /\ attempt = 0
    /\ lastSerial = 0
    /\ bind = [s \in 1..MaxSerial |-> <<0, 0>>]
    /\ pending = {}
    /\ queue = {}
    /\ lastEffect = 0
    /\ stale = {}
    /\ staleConsent = FALSE
    /\ dead = {}
    /\ badUnlock = FALSE
    /\ badApply = FALSE

IdsOf(effects) == {e.id : e \in effects}

FullyLocked == console = "Locked" /\ remoteConn = 0
OwnerPresent == ~FullyLocked

\* What the design allows a connection to do right now.
MayDrive(c) ==
    /\ ~FullyLocked
    /\ c \in granted
    /\ kind[c] = "agent" => agentsEnabled

\* What the implementation under test checks.
Permitted(c) ==
    /\ ~FullyLocked
    /\ c \in granted
    /\ AgentNeedsEnable => (kind[c] = "agent" => agentsEnabled)

\* Every change of authority advances the control epoch, which ends every
\* effect queued under the old one.
Bump ==
    /\ epoch < MaxEpoch
    /\ epoch' = epoch + 1
    /\ dead' = dead \cup IdsOf(queue)

\* History: what was granted or consented to before a change of authority.
\* Only a new explicit grant or enable takes a name off it.
MarkStale ==
    /\ stale' = stale \cup granted
    /\ staleConsent' = (staleConsent \/ agentsEnabled)

KeepStale == UNCHANGED <<stale, staleConsent>>

Lock ==
    /\ console = "Unlocked"
    /\ console' = "Locked"
    /\ covered' = heads
    /\ granted' = {}
    /\ agentsEnabled' = FALSE
    /\ MarkStale
    /\ Bump
    /\ UNCHANGED <<heads, connVars, remoteConn, authVars, effectVars>>

\* Local authentication at the console. During remote-only this is the
\* takeover: remote-only and everything it granted end before the covers go.
LocalUnlock ==
    /\ console = "Locked"
    /\ console' = "Unlocked"
    /\ covered' = {}
    /\ remoteConn' = IF TakeoverClosesRemote THEN 0 ELSE remoteConn
    /\ granted' = IF TakeoverClearsGrants THEN {} ELSE granted
    /\ agentsEnabled' = (~TakeoverClearsGrants /\ agentsEnabled)
    /\ MarkStale
    /\ Bump
    /\ UNCHANGED <<heads, connVars, authVars, effectVars>>

AddHead(h) ==
    /\ h \notin heads
    /\ heads' = heads \cup {h}
    /\ covered' = IF console = "Locked" /\ NewHeadCovered
                  THEN covered \cup {h} ELSE covered
    /\ KeepStale
    /\ UNCHANGED <<console, epoch, connVars, granted, agentsEnabled,
                   remoteConn, authVars, effectVars, dead>>

RemoveHead(h) ==
    /\ h \in heads
    /\ heads' = heads \ {h}
    /\ covered' = covered \ {h}
    /\ KeepStale
    /\ UNCHANGED <<console, epoch, connVars, granted, agentsEnabled,
                   remoteConn, authVars, effectVars, dead>>

\* Connection names are never reused.
Connect(k) ==
    /\ lastConn < MaxConn
    /\ lastConn' = lastConn + 1
    /\ live' = live \cup {lastConn'}
    /\ kind' = [kind EXCEPT ![lastConn'] = k]
    /\ KeepStale
    /\ UNCHANGED <<console, epoch, headVars, granted, agentsEnabled,
                   remoteConn, authVars, effectVars, dead>>

\* The end of the remote-only holder's authority: back to fully locked, with
\* every grant and the agent consent gone.
EndRemote ==
    /\ remoteConn' = 0
    /\ granted' = IF HolderEndClearsGrants THEN {} ELSE granted \ {remoteConn}
    /\ agentsEnabled' = (~HolderEndClearsGrants /\ agentsEnabled)
    /\ MarkStale
    /\ Bump

Lose(c) ==
    /\ c \in live
    /\ live' = live \ {c}
    /\ IF c = remoteConn /\ LossRelocks
       THEN EndRemote
       ELSE /\ granted' = granted \ {c}
            /\ dead' = dead \cup IdsOf({e \in queue : e.conn = c})
            /\ KeepStale
            /\ UNCHANGED <<remoteConn, epoch, agentsEnabled>>
    /\ UNCHANGED <<console, headVars, lastConn, kind, authVars, effectVars>>

\* An explicit grant by the owner. The remote-only holder may grant an agent
\* and nobody else; with the console fully locked there is no owner.
Grant(c) ==
    /\ c \in live \ granted
    /\ GrantNeedsOwner =>
           \/ console = "Unlocked"
           \/ remoteConn # 0 /\ kind[c] = "agent"
    /\ AgentNeedsEnable => (kind[c] = "agent" => agentsEnabled)
    /\ granted' = granted \cup {c}
    /\ stale' = stale \ {c}
    /\ UNCHANGED <<console, epoch, headVars, connVars, agentsEnabled,
                   remoteConn, authVars, effectVars, staleConsent, dead>>

\* Revoking the remote-only holder relocks. Otherwise the epoch advance keeps
\* a later grant to the same connection from reviving what it had queued.
Revoke(c) ==
    /\ c \in granted
    /\ IF c = remoteConn
       THEN EndRemote
       ELSE /\ granted' = granted \ {c}
            /\ KeepStale
            /\ UNCHANGED <<remoteConn, agentsEnabled>>
            /\ IF RevokeAdvancesEpoch
               THEN Bump
               ELSE /\ dead' = dead \cup IdsOf({e \in queue : e.conn = c})
                    /\ UNCHANGED epoch
    /\ UNCHANGED <<console, headVars, connVars, authVars, effectVars>>

EnableAgents ==
    /\ ~agentsEnabled
    /\ GrantNeedsOwner => OwnerPresent
    /\ agentsEnabled' = TRUE
    /\ staleConsent' = FALSE
    /\ UNCHANGED <<console, epoch, headVars, connVars, granted, remoteConn,
                   authVars, effectVars, stale, dead>>

DisableAgents ==
    /\ agentsEnabled
    /\ agentsEnabled' = FALSE
    /\ granted' = {c \in granted : kind[c] = "human"}
    /\ KeepStale
    /\ Bump
    /\ UNCHANGED <<console, headVars, connVars, remoteConn, authVars,
                   effectVars>>

\* The remote user relocks.
RemoteLock ==
    /\ remoteConn # 0
    /\ EndRemote
    /\ UNCHANGED <<console, headVars, connVars, authVars, effectVars>>

\* Any live connection may ask. A new attempt supersedes the one in flight;
\* the old one stays answerable by the authenticator.
BeginAttempt(c) ==
    /\ FullyLocked
    /\ c \in live
    /\ lastSerial < MaxSerial
    /\ lastSerial' = lastSerial + 1
    /\ attempt' = lastSerial'
    /\ bind' = [bind EXCEPT ![lastSerial'] = <<c, epoch>>]
    /\ pending' = pending \cup {lastSerial'}
    /\ KeepStale
    /\ UNCHANGED <<console, epoch, headVars, connVars, granted,
                   agentsEnabled, remoteConn, badUnlock, effectVars, dead>>

\* The accepted verdict is the holder's own fresh grant.
Accept(s) ==
    LET c == bind[s][1]
        bound == /\ s = attempt
                 /\ bind[s][2] = epoch
                 /\ c \in live
    IN /\ s \in pending
       /\ FullyLocked
       /\ VerdictChecksBinding => bound
       /\ VerdictChecksHuman => kind[c] = "human"
       /\ remoteConn' = c
       /\ granted' = granted \cup {c}
       /\ stale' = stale \ {c}
       /\ attempt' = 0
       /\ pending' = pending \ {s}
       /\ badUnlock' = (badUnlock \/ ~bound)
       /\ UNCHANGED <<console, epoch, headVars, connVars, agentsEnabled,
                      lastSerial, bind, effectVars, staleConsent, dead>>

\* A rejected, unavailable or ignored verdict.
Discard(s) ==
    /\ s \in pending
    /\ pending' = pending \ {s}
    /\ attempt' = IF s = attempt THEN 0 ELSE attempt
    /\ KeepStale
    /\ UNCHANGED <<console, epoch, headVars, connVars, granted,
                   agentsEnabled, remoteConn, lastSerial, bind, badUnlock,
                   effectVars, dead>>

Submit(c) ==
    /\ c \in live
    /\ Permitted(c)
    /\ lastEffect < MaxEffect
    /\ lastEffect' = lastEffect + 1
    /\ queue' = queue \cup {[id |-> lastEffect', conn |-> c, epoch |-> epoch]}
    /\ KeepStale
    /\ UNCHANGED <<console, epoch, headVars, connVars, granted,
                   agentsEnabled, remoteConn, authVars, badApply, dead>>

Apply(e) ==
    /\ e \in queue
    /\ CommitChecksCurrent => (e.epoch = epoch /\ Permitted(e.conn))
    /\ queue' = queue \ {e}
    /\ badApply' = (badApply \/ e.id \in dead \/ ~MayDrive(e.conn))
    /\ KeepStale
    /\ UNCHANGED <<console, epoch, headVars, connVars, granted,
                   agentsEnabled, remoteConn, authVars, lastEffect, dead>>

Cancel(e) ==
    /\ e \in queue
    /\ queue' = queue \ {e}
    /\ KeepStale
    /\ UNCHANGED <<console, epoch, headVars, connVars, granted,
                   agentsEnabled, remoteConn, authVars, lastEffect, badApply,
                   dead>>

Next ==
    \/ Lock
    \/ LocalUnlock
    \/ EnableAgents
    \/ DisableAgents
    \/ RemoteLock
    \/ \E h \in 1..MaxHead : AddHead(h) \/ RemoveHead(h)
    \/ \E k \in Kinds : Connect(k)
    \/ \E c \in Conns : Lose(c) \/ Grant(c) \/ Revoke(c) \/ BeginAttempt(c)
                        \/ Submit(c)
    \/ \E s \in 1..MaxSerial : Accept(s) \/ Discard(s)
    \/ \E e \in queue : Apply(e) \/ Cancel(e)

TypeInvariant ==
    /\ console \in {"Unlocked", "Locked"}
    /\ epoch \in 0..MaxEpoch
    /\ heads \subseteq 1..MaxHead
    /\ covered \subseteq heads
    /\ live \subseteq 1..lastConn
    /\ lastConn \in 0..MaxConn
    /\ kind \in [Conns -> Kinds]
    /\ granted \subseteq Conns
    /\ agentsEnabled \in BOOLEAN
    /\ remoteConn \in 0..MaxConn
    /\ attempt \in 0..lastSerial
    /\ lastSerial \in 0..MaxSerial
    /\ bind \in [1..MaxSerial -> (0..MaxConn) \X (0..MaxEpoch)]
    /\ pending \subseteq 1..lastSerial
    /\ queue \subseteq Effects
    /\ lastEffect \in 0..MaxEffect
    /\ stale \subseteq Conns
    /\ staleConsent \in BOOLEAN
    /\ dead \subseteq 1..lastEffect
    /\ badUnlock \in BOOLEAN
    /\ badApply \in BOOLEAN

\* A locked console shows nothing on any head, whenever the head arrived.
ConsoleCoveredWhileLocked == console = "Locked" => covered = heads

\* Remote-only exists only over a locked console; a takeover ends it.
RemoteOnlyWhileConsoleLocked == remoteConn # 0 => console = "Locked"

\* Remote-only was entered by the current attempt, for the connection and
\* epoch that attempt was begun under.
NoStaleRemoteUnlock == ~badUnlock

\* A grant never outlives its connection, and the holder is one of them.
RemoteHolderIsLive ==
    /\ granted \subseteq live
    /\ remoteConn # 0 => remoteConn \in granted

AgentNeverUnlocks == remoteConn # 0 => kind[remoteConn] = "human"

AgentsOnlyWhenEnabled ==
    \A c \in granted : kind[c] = "agent" => agentsEnabled

\* A fully locked console leaves no grant and no agent consent standing.
NoGrantWhileFullyLocked == FullyLocked => granted = {} /\ ~agentsEnabled

\* No grant or consent from before a change of authority is in force after
\* it; whatever is in force was given again, explicitly.
NoStaleGrant ==
    /\ granted \cap stale = {}
    /\ ~(agentsEnabled /\ staleConsent)

\* Nothing is applied after its authority ended, or for a connection that
\* may not drive the desktop at the commit.
NoStaleEffect == ~badApply

=============================================================================
