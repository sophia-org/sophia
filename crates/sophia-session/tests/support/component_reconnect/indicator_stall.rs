//! t406: a full journal defers a changed indicator set. The bar has 2 s to make
//! room, through real component passes and the owner's own wait.
use super::*;

const STALL: Duration = Duration::from_secs(2);
/// How late the closing pass may be, for scheduling on a busy host.
const MARGIN: Duration = Duration::from_millis(250);

fn commit(wm: &mut LiveWmSession, transaction: u64, label: &str) {
    let reducer = &mut wm.public.as_mut().unwrap().reducer;
    let request = reducer.issue_request(vec![output().id]).unwrap();
    let mut indicators = Harness::publication().indicators;
    indicators[0].label = label.into();
    assert_eq!(
        reducer.apply_proposal(&PolicyProjectionProposal {
            indicator_steps: Vec::new(),
            transaction: TransactionId::from_raw(transaction),
            connection_epoch: request.connection_epoch,
            request_id: request.request_id,
            base_generation: request.scene_generation,
            active_output: output().id,
            outputs: vec![PolicyOutputProjection {
                output: output().id,
                placements: vec![],
                focus: None,
            }],
            presentation: None,
            launch_contexts: vec![],
            output_launch_contexts: vec![],
            translation_groups: vec![],
            tab_groups: vec![],
            indicators,
            output_statuses: vec![],
        }),
        PolicyProjectionOutcome::Committed
    );
}

impl DirectBar {
    fn set_active(&mut self, output: OutputId) {
        self.h
            .wm
            .as_mut()
            .unwrap()
            .public
            .as_mut()
            .unwrap()
            .active_output = output;
    }

    /// One owner pass: the wire visit that may close, then the bar's service.
    fn pass(&mut self) {
        self.h.owner.poll(1024).unwrap();
        if self.connected() {
            self.h.service();
        }
    }

    fn connected(&self) -> bool {
        self.h.owner.phase(self.key).unwrap() == ComponentConnectionPhase::Connected
    }

    fn deadline(&self) -> Duration {
        self.h.owner.authentication_wait(Instant::now())
    }

    /// Fills the journal behind a peer that acknowledges nothing until it is
    /// polled, and leaves nothing owed.
    fn fill(&mut self) {
        // The acknowledgement of the first set must not arrive after the fill.
        let limit = Instant::now() + Duration::from_secs(5);
        while self.peer.journal_progress().ack_pending {
            assert!(
                Instant::now() < limit,
                "the first set stayed unacknowledged"
            );
            self.peer.poll_io().unwrap();
            self.pass();
            std::thread::yield_now();
        }
        let shown = self.shown.clone();
        self.h
            .owner
            .with_service(self.key, |_, t| {
                let full = (0..400).any(|index| {
                    match t.publish_indicators(TransactionId::from_raw(1000 + index), &shown) {
                        Ok(()) => false,
                        Err(ShellTransportError::ActivationQueueSaturated) => true,
                        Err(error) => panic!("publish: {error}"),
                    }
                });
                assert!(full, "the journal never filled");
                t.withdraw_indicators();
            })
            .unwrap();
        self.pass();
        assert!(self.connected());
        assert_eq!(self.deadline(), Duration::MAX, "nothing is owed yet");
    }
}

#[test]
fn a_changed_set_waits_for_room_and_the_newest_one_is_published_once() {
    let (_root, wm) = wm_with_indicator();
    let mut bar = DirectBar::new(wm);
    bar.fill();
    for (transaction, label) in [(71, "first change"), (72, "second change")] {
        commit(bar.h.wm.as_mut().unwrap(), transaction, label);
        bar.pass();
        assert!(bar.connected(), "{label} closed the bar");
    }

    // The peer reads and acknowledges, and a later pass publishes.
    let limit = Instant::now() + Duration::from_secs(5);
    let next = loop {
        assert!(Instant::now() < limit, "the changed set never arrived");
        let read = bar.peer.poll_indicators().unwrap();
        if let Some((_, read)) = read
            && read.generation != bar.shown.generation
        {
            break read;
        }
        bar.pass();
        std::thread::yield_now();
    };
    assert_eq!(next.generation, bar.shown.generation + 1);
    assert_eq!(next.indicators[0].label, "second change");
    bar.pass();
    assert_eq!(bar.deadline(), Duration::MAX);
}

/// The owner sleeps for exactly the wait it asked for. The next pass closes the
/// bar, and the closed wire asks for no further wake.
#[test]
fn a_bar_that_never_makes_room_is_closed_by_the_one_pass_at_its_deadline() {
    let (_root, wm) = wm_with_indicator();
    let mut bar = DirectBar::new(wm);
    bar.fill();
    commit(bar.h.wm.as_mut().unwrap(), 71, "change");
    let refused = Instant::now();
    bar.pass();
    assert!(bar.connected());
    // Another try inside the 2 s does not extend them.
    bar.pass();
    assert!(bar.connected());

    let wait = bar.deadline();
    assert!(wait <= STALL && wait > STALL - MARGIN, "wait {wait:?}");
    std::thread::sleep(wait);
    bar.pass();
    let closed = refused.elapsed();
    assert!(!bar.connected());
    assert!(
        (STALL..STALL + MARGIN).contains(&closed),
        "closed after {closed:?}"
    );
    assert_eq!(bar.deadline(), Duration::MAX);
}

/// Focus moves away and back while the journal is full, so the bar already
/// shows the current set and owes Session nothing.
#[test]
fn a_change_that_is_undone_while_owed_leaves_the_bar_open() {
    let (_root, wm) = wm_with_indicator();
    let mut bar = DirectBar::new(wm);
    bar.fill();
    bar.set_active(OutputId::from_raw(2));
    bar.pass();
    assert!(bar.connected());
    assert!(bar.deadline() <= STALL, "the changed set is owed");

    bar.set_active(output().id);
    bar.pass();
    std::thread::sleep(STALL + MARGIN);
    bar.pass();
    assert!(bar.connected());
    assert_eq!(bar.deadline(), Duration::MAX);
}
