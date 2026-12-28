------------------------- MODULE PointerClickLease -------------------------
EXTENDS Naturals, Sequences, FiniteSets

(***************************************************************************)
(* t516: which route lease a button press belongs to while Session and X   *)
(* disagree about the click before it. Session sends button events, X      *)
(* answers with notices, and a client may ask for a grab of its own. A     *)
(* frozen grab is X not reading its queue: the queue may wait for any      *)
(* time, and a client's request overtakes it. One seat, and clients that   *)
(* share a namespace, so X has one grab for all of them.                   *)
(*                                                                         *)
(* A press on another client than that of the finished click gets no new    *)
(* lease. If X's grab for the click is over by then, the press can lose    *)
(* its lease. That is the known limit: the model stops there (limit).      *)
(*                                                                         *)
(* The constants bring back one rule each that must not be used:           *)
(* ReuseSettled: a press is sent under the lease of a finished click.      *)
(* InitiatingOnly: the end is noticed only with the initiating button.     *)
(* NoTakeover: a running automatic grab keeps the lease that opened it.    *)
(* ExactReplace: a grab request must name Session's newest lease.          *)
(* ExactInstall: X's grab may not change while Session answers.            *)
(* OtherClient: a press follows a finished click of another client.        *)
(***************************************************************************)
CONSTANTS Buttons, Clients, MaxPresses,
          ReuseSettled, InitiatingOnly, NoTakeover, ExactReplace, ExactInstall,
          OtherClient

ASSUME MaxPresses \in Nat \ {0} /\ Clients \subseteq Nat \ {0}

None == 0
NoLease == [id |-> None, kind |-> "none", active |-> FALSE,
            settled |-> FALSE, button |-> None, since |-> None,
            client |-> None]
NoGrab == [kind |-> "none", lease |-> None, button |-> None, client |-> None]
NoRequest == [state |-> "none", replaces |-> None, lease |-> None,
              client |-> None]

VARIABLES down,      \* buttons held on the device
          presses,   \* bound
          nextId,    \* lease identities, never reused
          session,   \* Session's lease of the seat
          toX,       \* button events X has not read
          grab,      \* X's pointer grab
          held,      \* buttons X knows to be held
          toSession, \* notices Session has not read
          request,   \* the client's grab request
          refused,   \* a grab was refused although Session held its click
          limit      \* the known limit was reached

vars == <<down, presses, nextId, session, toX, grab, held, toSession,
          request, refused, limit>>

Init ==
    /\ down = {} /\ presses = 0 /\ nextId = 1 /\ session = NoLease
    /\ toX = <<>> /\ grab = NoGrab /\ held = {} /\ toSession = <<>>
    /\ request = NoRequest /\ refused = FALSE /\ limit = FALSE

(* Input waits in Session until a prepared explicit lease is active. *)
Routes == ~(session.kind = "explicit" /\ ~session.active)

FinishedClick == session.kind = "auto" /\ session.settled

Begins(client) ==
    \/ session.id = None
    \/ /\ FinishedClick /\ ~ReuseSettled
       /\ session.client = client \/ OtherClient

LeaseOf(button) ==
    IF session.kind = "auto" /\ session.button = button THEN session.id ELSE None

(* strange: the press is on another client than that of the finished click. *)
Send(pressed, button, lease, client, strange) ==
    toX' = Append(toX, [pressed |-> pressed, button |-> button, lease |-> lease,
                        client |-> client, strange |-> strange])

Press(button, client) ==
    /\ Routes /\ button \notin down /\ presses < MaxPresses
    /\ down' = down \cup {button} /\ presses' = presses + 1
    /\ IF Begins(client)
          THEN /\ session' = [id |-> nextId, kind |-> "auto", active |-> FALSE,
                              settled |-> FALSE, button |-> button,
                              since |-> IF session.id = None THEN nextId
                                        ELSE session.since,
                              client |-> client]
               /\ nextId' = nextId + 1
               /\ Send(TRUE, button, nextId, client, FALSE)
          ELSE /\ UNCHANGED <<session, nextId>>
               /\ Send(TRUE, button, LeaseOf(button), client,
                       FinishedClick /\ session.client # client)
    /\ UNCHANGED <<grab, held, toSession, request, refused, limit>>

Release(button) ==
    /\ Routes /\ button \in down /\ down' = down \ {button}
    /\ Send(FALSE, button, LeaseOf(button), None, FALSE)
    /\ session' = IF LeaseOf(button) = None THEN session
                  ELSE [session EXCEPT !.settled = TRUE]
    /\ UNCHANGED <<presses, nextId, grab, held, toSession, request, refused,
                   limit>>

(* A notice carries the client that X delivers to: the grab's, if it has one. *)
Notice(kind, lease, client) ==
    toSession' = IF lease = None THEN toSession
                 ELSE Append(toSession, [kind |-> kind, lease |-> lease,
                                         client |-> client])

(* A press opens an automatic grab or activates a passive one. *)
XPress ==
    /\ Len(toX) > 0 /\ Head(toX).pressed
    /\ LET event == Head(toX) IN
       /\ held' = held \cup {event.button}
       /\ IF grab.kind = "none"
             THEN /\ \E kind \in {"auto", "passive"} :
                       grab' = [kind |-> kind, lease |-> event.lease,
                                button |-> event.button, client |-> event.client]
                  /\ Notice("confirmed", event.lease, event.client)
                  /\ limit' = event.strange
          ELSE IF /\ grab.kind = "auto" /\ event.lease # None
                  /\ event.lease # grab.lease /\ ~NoTakeover
             THEN /\ grab' = [grab EXCEPT !.lease = event.lease]
                  /\ Notice("confirmed", event.lease, grab.client)
                  /\ UNCHANGED limit
          ELSE UNCHANGED <<grab, toSession, limit>>
    /\ toX' = Tail(toX)
    /\ UNCHANGED <<down, presses, nextId, session, request, refused>>

XRelease ==
    /\ Len(toX) > 0 /\ ~Head(toX).pressed
    /\ LET event == Head(toX)
           left == held \ {event.button}
           ends == \/ grab.kind = "auto" /\ left = {}
                   \/ grab.kind = "passive" /\ grab.button = event.button
           ended == IF ends /\ grab.kind = "auto" /\ ~InitiatingOnly
                    THEN grab.lease ELSE event.lease IN
       /\ held' = left
       /\ grab' = IF ends THEN NoGrab ELSE grab
       /\ IF grab'.kind = "none"
             THEN \E client \in IF grab.kind = "none" THEN Clients ELSE {grab.client} :
                      Notice("released", ended, client)
          ELSE UNCHANGED toSession
    /\ toX' = Tail(toX)
    /\ UNCHANGED <<down, presses, nextId, session, request, refused, limit>>

ReadNotice ==
    /\ Len(toSession) > 0 /\ toSession' = Tail(toSession)
    /\ LET notice == Head(toSession) IN
       session' = IF notice.lease # session.id \/ notice.client # session.client
                     THEN session
                  ELSE IF notice.kind = "confirmed"
                     THEN [session EXCEPT !.active = TRUE]
                  ELSE IF session.kind = "auto" THEN NoLease ELSE session
    /\ UNCHANGED <<down, presses, nextId, toX, grab, held, request, refused,
                   limit>>

(* The client turns its automatic grab into one of its own. *)
AskGrab ==
    /\ request.state = "none" /\ grab.kind = "auto" /\ grab.lease # None
    /\ request' = [state |-> "asked", replaces |-> grab.lease, lease |-> None,
                   client |-> grab.client]
    /\ UNCHANGED <<down, presses, nextId, session, toX, grab, held, toSession,
                   refused, limit>>

SameRun == /\ session.kind = "auto" /\ session.client = request.client
           /\ session.since <= request.replaces /\ request.replaces <= session.id

AnswerGrab ==
    /\ request.state = "asked"
    /\ IF SameRun /\ (ExactReplace => request.replaces = session.id)
          THEN /\ session' = [id |-> nextId, kind |-> "explicit", active |-> FALSE,
                              settled |-> FALSE, button |-> None, since |-> nextId,
                              client |-> request.client]
               /\ request' = [request EXCEPT !.state = "prepared", !.lease = nextId]
               /\ nextId' = nextId + 1 /\ UNCHANGED refused
          ELSE /\ request' = NoRequest /\ refused' = (refused \/ SameRun)
               /\ UNCHANGED <<session, nextId>>
    /\ UNCHANGED <<down, presses, toX, grab, held, toSession, limit>>

(* Installing and activating is one step for Session and X. *)
InstallGrab ==
    /\ request.state = "prepared" /\ request' = NoRequest
    /\ IF \/ ExactInstall /\ grab.lease # request.replaces
          \/ grab.kind # "none" /\ grab.client # request.client
          THEN session' = NoLease /\ UNCHANGED grab
          ELSE /\ grab' = [kind |-> "explicit", lease |-> request.lease,
                           button |-> None, client |-> request.client]
               /\ session' = [session EXCEPT !.active = TRUE]
    /\ UNCHANGED <<down, presses, nextId, toX, held, toSession, refused, limit>>

Next == /\ ~limit
        /\ \/ \E button \in Buttons :
                 Release(button) \/ \E client \in Clients : Press(button, client)
           \/ XPress \/ XRelease \/ ReadNotice
           \/ AskGrab \/ AnswerGrab \/ InstallGrab
Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ down \subseteq Buttons /\ held \subseteq Buttons
    /\ session.kind \in {"none", "auto", "explicit"}
    /\ grab.kind \in {"none", "auto", "passive", "explicit"}
    /\ session.since <= session.id /\ session.id < nextId
    /\ request.state \in {"none", "asked", "prepared"}

Quiet == ~limit /\ toX = <<>> /\ toSession = <<>> /\ request.state = "none"

(* A held button that X has a grab for is held in Session under that lease. *)
HeldButtonHasItsLease ==
    Quiet /\ grab.kind # "none" =>
        session.id = grab.lease /\ session.active

NoLeaseLeftBehind == Quiet /\ grab.kind = "none" => session.id = None

GrabOfTheClickIsNotRefused == ~refused
=============================================================================
