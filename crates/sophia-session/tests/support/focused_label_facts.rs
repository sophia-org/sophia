//! Focused labels from real focus, visibility and class facts (t043).
//!
//! Focus is the policy reducer's committed scene, visibility the layout's
//! record of authority batches, and class an X property taken through the
//! authority's reduction and the broker's request handler. The broker
//! process, its 9P hop, the owner loop and the shell wire are not run.
use super::*;
use crate::focused_label_projection::{FocusedLabelSetting, FocusedLabelState};
use crate::live_session::metadata_broker::MetadataBrokerView;
use sophia_broker::{MetadataBroker, MetadataBrokerCommand};
use sophia_protocol::{
    AuthorityClientId, BrokerToplevelActionGrant, LayoutNodeKind, MetadataDisclosure,
    MetadataDisclosureRule, NamespaceId, NamespaceProfile, PolicyOutputProjection,
    PolicyProjectionOutcome, PolicyProjectionProposal, SurfaceConstraints,
    SurfacePlacementPreference, SurfacePresentationIntentKind, SurfacePresentationRole,
    broker_files::BrokerFileRequest,
};
use sophia_x_authority::{
    XAtomTable, XPropertyChange, XPropertyMode, XPropertyTable, XResourceId, reduce_window_metadata,
};

// The two windows `occupied_outputs` places, one focused on each output.
const EDITOR: SurfaceId = SurfaceId::new(91, 1);
const BROWSER: SurfaceId = SurfaceId::new(92, 1);
const DIALOG: SurfaceId = SurfaceId::new(93, 1);
// The editor's window id again, after its first window was destroyed.
const REOPENED: SurfaceId = SurfaceId::new(91, 2);
const NAMESPACE: NamespaceId = NamespaceId::from_raw(7);

#[derive(Default)]
struct Broker {
    atoms: XAtomTable,
    properties: XPropertyTable,
    generations: BTreeMap<SurfaceId, u64>,
    reducer: MetadataBroker,
    descriptors: sophia_engine::ChromeDescriptorTable,
    grants: BTreeMap<SurfaceId, BrokerToplevelActionGrant>,
    rules: BTreeMap<SurfaceId, MetadataDisclosureRule>,
}

impl MetadataBrokerView for Broker {
    fn connection_epoch(&self) -> u64 {
        1
    }
    fn descriptors(&self) -> &sophia_engine::ChromeDescriptorTable {
        &self.descriptors
    }
    fn rule(&self, surface: SurfaceId) -> Option<MetadataDisclosureRule> {
        self.rules.get(&surface).copied()
    }
    fn grants(&self) -> &BTreeMap<SurfaceId, BrokerToplevelActionGrant> {
        &self.grants
    }
}

impl Broker {
    /// The broker process's request handler with Session's class-only default.
    fn request(&mut self, request: BrokerFileRequest<'_>) {
        for command in self.reducer.file_request(request, true).unwrap() {
            match command {
                MetadataBrokerCommand::PublishRule(rule) => {
                    self.rules.insert(rule.surface, rule);
                }
                MetadataBrokerCommand::EmitDescriptor { descriptor, action } => {
                    self.grants.insert(descriptor.surface, action);
                    self.descriptors.apply_metadata(descriptor);
                }
                MetadataBrokerCommand::RetireSurface { surface } => {
                    self.descriptors.remove_surface(surface);
                    self.grants.remove(&surface);
                    self.rules.remove(&surface);
                }
            }
        }
    }

    fn admit(&mut self, surface: SurfaceId) {
        self.request(BrokerFileRequest::SurfaceAdmitted {
            surface,
            profile: NamespaceProfile::Confined,
        });
    }

    fn set_property(&mut self, surface: SurfaceId, name: &str, bytes: &[u8]) {
        let property = self.atoms.intern(name, false).unwrap().unwrap();
        let property_type = self.atoms.intern("STRING", false).unwrap().unwrap();
        self.properties
            .apply_change(
                NAMESPACE,
                XPropertyChange {
                    mode: XPropertyMode::Replace,
                    window: window(surface),
                    property,
                    property_type,
                    format: 8,
                    bytes: bytes.to_vec(),
                },
            )
            .unwrap();
        self.reduce(surface);
    }

    /// Reduces every retained property, as the authority does on each change.
    fn reduce(&mut self, surface: SurfaceId) {
        let rule = self.rules[&surface];
        let generation = self.generations.entry(surface).or_default();
        *generation += 1;
        let generation = *generation;
        let label = reduce_window_metadata(
            &self.properties,
            &self.atoms,
            NAMESPACE,
            window(surface),
            surface,
            Some(rule),
        )
        .and_then(|candidate| candidate.label);
        self.request(BrokerFileRequest::CandidateReduced {
            surface,
            disclosure: rule.disclosure,
            label: label.as_ref().map(|label| label.text.as_str()),
            redacted: label.as_ref().is_some_and(|label| label.redacted),
            generation,
        });
    }

    /// The descriptor text itself, before any visibility rule.
    fn described(&self, surface: SurfaceId) -> Option<&str> {
        let label = self.descriptors.get(surface)?.label.as_ref()?;
        Some(&label.text)
    }
}

fn window(surface: SurfaceId) -> XResourceId {
    XResourceId::new(0x22_0000 + u64::from(surface.index()), 1)
}

/// The broker once both windows have been admitted and described.
fn described() -> Broker {
    let mut broker = Broker::default();
    for (surface, class) in [
        (EDITOR, "editor\0Editor\0"),
        (BROWSER, "browser\0Browser\0"),
    ] {
        broker.admit(surface);
        broker.set_property(surface, "WM_CLASS", class.as_bytes());
    }
    broker
}

fn bar() -> FocusedLabelState {
    FocusedLabelState::new(7, Some(FocusedLabelSetting::Class))
}

/// Output, its generation and its label.
type Row = (u64, u64, Option<String>);

fn row(output: u64, generation: u64, label: Option<&str>) -> Row {
    (output, generation, label.map(str::to_owned))
}

/// What one owner turn publishes, or nothing when the bar is up to date.
fn publish(
    bar: &mut FocusedLabelState,
    wm: &LiveWmSession,
    layout: &PersistentLiveLayout,
    broker: &Broker,
) -> Option<Vec<Row>> {
    let mut rows = None;
    let published = bar
        .update(
            &scene(wm).outputs,
            |surface| broker.focused_identity(layout, surface),
            |publication| {
                rows = Some(
                    publication
                        .labels
                        .iter()
                        .map(|label| {
                            let text = label.label.as_ref().map(|label| label.text.clone());
                            (label.output.raw(), label.output_generation, text)
                        })
                        .collect(),
                );
                Ok::<_, ()>(())
            },
        )
        .unwrap();
    assert_eq!(published, rows.is_some());
    rows
}

fn scene(wm: &LiveWmSession) -> &sophia_protocol::PolicySceneSnapshot {
    wm.public.as_ref().unwrap().reducer.scene()
}

/// The facts an authority batch carries for a map, or for an UnmapWindow
/// request, which reports the window unmapped and withdraws it at once.
fn observe(
    layout: &mut PersistentLiveLayout,
    surface: SurfaceId,
    kind: LayoutNodeKind,
    owner: Option<SurfaceId>,
    mapped: bool,
) {
    let client = AuthorityClientId::from_raw(u64::from(surface.index() - 90));
    let geometry = Rect {
        x: 0,
        y: 0,
        width: 100,
        height: 100,
    };
    let constraints = SurfaceConstraints {
        min_size: None,
        max_size: None,
    };
    let mut batch = wm_update_coordinator_batch(TransactionId::from_raw(40));
    batch.client = Some(client);
    batch
        .surface_routes
        .push(sophia_protocol::AuthoritySurfaceRouteObservation {
            surface,
            client,
            admission: None,
        });
    batch
        .surface_presentations
        .push(sophia_protocol::AuthoritySurfacePresentationObservation {
            surface,
            role: SurfacePresentationRole::PolicyManaged,
            kind,
            placement_preference: SurfacePlacementPreference::Default,
            owner,
            stack_rank: 5,
            mapped,
            geometry,
            constraints,
            generation: 1,
        });
    if !mapped {
        batch
            .presentation_intents
            .push(sophia_protocol::SurfacePresentationIntent {
                surface,
                kind: SurfacePresentationIntentKind::Withdraw,
                role: SurfacePresentationRole::PolicyManaged,
                surface_kind: kind,
                placement_preference: SurfacePlacementPreference::Default,
                presentation_owner: owner,
                stack_rank: 5,
                geometry,
                constraints,
                generation: 1,
            });
    }
    assert!(!layout.observe_authority_batch(&batch).client_route_invalid);
}

/// Commits one output's projection as the policy's answer to a new request.
fn commit(wm: &mut LiveWmSession, projection: PolicyOutputProjection) {
    let output = projection.output;
    let reducer = &mut wm.public.as_mut().unwrap().reducer;
    let request = reducer.issue_request(vec![output]).unwrap();
    assert_eq!(
        reducer.apply_proposal(&PolicyProjectionProposal {
            indicator_steps: vec![],
            transaction: TransactionId::from_raw(70),
            connection_epoch: request.connection_epoch,
            request_id: request.request_id,
            base_generation: request.scene_generation,
            active_output: output,
            outputs: vec![projection],
            presentation: None,
            launch_contexts: vec![],
            output_launch_contexts: vec![],
            translation_groups: vec![],
            tab_groups: vec![],
            indicators: vec![],
            output_statuses: vec![],
        }),
        PolicyProjectionOutcome::Committed
    );
}

#[test]
fn a_hidden_focused_window_loses_its_label_while_policy_is_stalled() {
    // An unanswered cycle, and a policy Session has given up restarting.
    for degraded in [false, true] {
        let (mut fixture, mut layout, [left, right]) = output_loss_policy::occupied_outputs();
        let wm = &mut fixture.wm;
        let (worker, commands, _events) =
            policy_transport_worker::worker_capture::capturing_worker();
        wm.public.as_mut().unwrap().worker = Some(worker);
        if degraded {
            wm.degraded = true;
        } else {
            assert_eq!(
                wm.enqueue_relayout(&layout, left).unwrap(),
                LiveWmRequestAdmission::Admitted
            );
            assert!(wm.poll_request(&mut layout, left, true).unwrap().is_none());
            assert!(
                commands.try_recv().is_ok(),
                "a cycle is waiting for its answer"
            );
        }
        let (left, right) = (left.id.raw(), right.id.raw());
        let broker = described();
        let mut bar = bar();
        assert_eq!(
            publish(&mut bar, wm, &layout, &broker),
            Some(vec![
                row(left, 1, Some("Editor")),
                row(right, 1, Some("Browser"))
            ])
        );

        let before = scene(wm).clone();
        assert_eq!(before.outputs[0].focus, Some(EDITOR));
        observe(&mut layout, EDITOR, LayoutNodeKind::Toplevel, None, false);
        let output = sophia_engine::HeadlessOutput::deterministic();
        assert!(
            wm.poll_request(&mut layout, output, true)
                .unwrap()
                .is_none()
        );
        assert_eq!(scene(wm), &before, "policy still names the hidden window");
        assert_eq!(broker.described(EDITOR), Some("Editor"));
        assert_eq!(
            publish(&mut bar, wm, &layout, &broker),
            Some(vec![row(left, 1, None), row(right, 1, Some("Browser"))]),
            "degraded={degraded}"
        );
        assert_eq!(publish(&mut bar, wm, &layout, &broker), None);

        // Shown again, the same facts are enough: nothing was forgotten.
        observe(&mut layout, EDITOR, LayoutNodeKind::Toplevel, None, true);
        assert_eq!(
            publish(&mut bar, wm, &layout, &broker),
            Some(vec![
                row(left, 1, Some("Editor")),
                row(right, 1, Some("Browser"))
            ])
        );
    }
}

#[test]
fn focus_committed_before_the_class_is_blank_until_it_arrives() {
    let (fixture, layout, _) = output_loss_policy::occupied_outputs();
    let wm = &fixture.wm;
    let mut broker = Broker::default();
    let mut bar = bar();
    let blank = Some(vec![row(1, 1, None), row(2, 1, None)]);
    assert_eq!(publish(&mut bar, wm, &layout, &broker), blank);
    broker.admit(EDITOR);
    assert_eq!(publish(&mut bar, wm, &layout, &broker), None);
    broker.set_property(EDITOR, "WM_CLASS", b"editor\0Editor\0");
    assert_eq!(
        publish(&mut bar, wm, &layout, &broker),
        Some(vec![row(1, 1, Some("Editor")), row(2, 1, None)])
    );
}

#[test]
fn only_the_class_is_shown_and_a_cleared_class_is_not_kept() {
    let (fixture, layout, _) = output_loss_policy::occupied_outputs();
    let wm = &fixture.wm;
    let mut broker = described();
    let mut bar = bar();
    assert!(publish(&mut bar, wm, &layout, &broker).is_some());
    broker.set_property(EDITOR, "WM_NAME", b"Salary.ods");
    assert_eq!(publish(&mut bar, wm, &layout, &broker), None);
    let cleared = Some(vec![row(1, 1, None), row(2, 1, Some("Browser"))]);
    broker.set_property(EDITOR, "WM_CLASS", b"");
    assert_eq!(publish(&mut bar, wm, &layout, &broker), cleared);

    // Under a raised rule the one label may be the title, so none is shown.
    broker.set_property(EDITOR, "WM_CLASS", b"editor\0Editor\0");
    assert!(publish(&mut bar, wm, &layout, &broker).is_some());
    broker.request(BrokerFileRequest::SetDisclosure {
        surface: EDITOR,
        disclosure: MetadataDisclosure::Full,
    });
    broker.reduce(EDITOR);
    assert_eq!(broker.described(EDITOR), Some("Salary.ods"));
    assert_eq!(publish(&mut bar, wm, &layout, &broker), cleared);
}

#[test]
fn a_title_setting_shows_only_the_class_under_the_class_only_rule() {
    let (fixture, layout, _) = output_loss_policy::occupied_outputs();
    let wm = &fixture.wm;
    let mut broker = Broker::default();
    let mut bar = FocusedLabelState::new(7, Some(FocusedLabelSetting::Title));
    broker.admit(EDITOR);
    broker.set_property(EDITOR, "WM_NAME", b"Salary.ods");
    assert_eq!(
        broker.rule(EDITOR).unwrap().disclosure,
        MetadataDisclosure::ClassOnly
    );
    // A title alone is not offered in place of the missing class.
    assert_eq!(
        publish(&mut bar, wm, &layout, &broker),
        Some(vec![row(1, 1, None), row(2, 1, None)])
    );
    broker.set_property(EDITOR, "WM_CLASS", b"editor\0Editor\0");
    assert_eq!(
        publish(&mut bar, wm, &layout, &broker),
        Some(vec![row(1, 1, Some("Editor")), row(2, 1, None)])
    );
    broker.set_property(EDITOR, "WM_NAME", b"Reviews.ods");
    assert_eq!(publish(&mut bar, wm, &layout, &broker), None);
}

#[test]
fn a_reused_window_id_does_not_inherit_or_lend_a_label() {
    let (mut fixture, mut layout, [left, _]) = output_loss_policy::occupied_outputs();
    let wm = &mut fixture.wm;
    let mut broker = described();
    let mut bar = bar();
    assert_eq!(
        publish(&mut bar, wm, &layout, &broker),
        Some(vec![row(1, 1, Some("Editor")), row(2, 1, Some("Browser"))])
    );
    let mut projection = wm
        .public
        .as_ref()
        .unwrap()
        .reducer
        .committed()
        .into_iter()
        .find(|projection| projection.output == left.id)
        .unwrap();

    // The window goes, with its properties, and its id is used again.
    assert_eq!(window(EDITOR), window(REOPENED));
    broker.properties.remove_window(NAMESPACE, window(EDITOR));
    broker.request(BrokerFileRequest::SurfaceRemoved { surface: EDITOR });
    let mut batch = wm_update_coordinator_batch(TransactionId::from_raw(41));
    batch.client = Some(AuthorityClientId::from_raw(1));
    batch.removed_surfaces.push(EDITOR);
    assert!(!layout.observe_authority_batch(&batch).client_route_invalid);
    observe(&mut layout, REOPENED, LayoutNodeKind::Toplevel, None, true);
    broker.admit(REOPENED);
    broker.reduce(REOPENED);
    let reopened = broker.focused_identity(&layout, REOPENED).unwrap();
    assert_eq!(reopened.ceiling, MetadataDisclosure::ClassOnly);
    assert_eq!(reopened.label, None, "the old class is not inherited");

    // Policy still names the old window, which must not show the new class.
    broker.set_property(REOPENED, "WM_CLASS", b"viewer\0Viewer\0");
    assert_eq!(broker.described(REOPENED), Some("Viewer"));
    assert_eq!(scene(wm).outputs[0].focus, Some(EDITOR));
    assert_eq!(
        publish(&mut bar, wm, &layout, &broker),
        Some(vec![row(1, 1, None), row(2, 1, Some("Browser"))])
    );

    let chrome = wm.candidate_chrome_style();
    let public = wm.public.as_mut().unwrap();
    let observed = public.snapshot(&layout, chrome).unwrap();
    public.reducer.observe_scene(observed).unwrap();
    assert_eq!(projection.placements.len(), 1);
    projection.placements[0].surface = REOPENED;
    projection.focus = Some(REOPENED);
    commit(wm, projection);
    assert_eq!(scene(wm).outputs[0].focus, Some(REOPENED));
    assert_eq!(
        publish(&mut bar, wm, &layout, &broker),
        Some(vec![row(1, 1, Some("Viewer")), row(2, 1, Some("Browser"))])
    );
}

#[test]
fn a_focused_dialog_without_a_class_does_not_borrow_its_owners() {
    let (mut fixture, mut layout, [left, _]) = output_loss_policy::occupied_outputs();
    let wm = &mut fixture.wm;
    let mut broker = described();
    let mut bar = bar();
    assert!(publish(&mut bar, wm, &layout, &broker).is_some());

    observe(
        &mut layout,
        DIALOG,
        LayoutNodeKind::Dialog,
        Some(EDITOR),
        true,
    );
    broker.admit(DIALOG);
    broker.set_property(DIALOG, "WM_NAME", b"Save as");
    let chrome = wm.candidate_chrome_style();
    let public = wm.public.as_mut().unwrap();
    let observed = public.snapshot(&layout, chrome).unwrap();
    public.reducer.observe_scene(observed).unwrap();
    let mut projection = public
        .reducer
        .committed()
        .into_iter()
        .find(|projection| projection.output == left.id)
        .unwrap();
    let mut dialog = projection.placements[0].clone();
    assert_eq!(dialog.surface, EDITOR);
    dialog.surface = DIALOG;
    dialog.geometry.x += 120;
    projection.placements.push(dialog);
    projection.focus = Some(DIALOG);
    commit(wm, projection);
    assert_eq!(scene(wm).outputs[0].focus, Some(DIALOG));
    assert_eq!(
        publish(&mut bar, wm, &layout, &broker),
        Some(vec![row(1, 1, None), row(2, 1, Some("Browser"))])
    );
}

#[test]
fn a_destroyed_window_loses_its_label_before_policy_notices() {
    let (fixture, layout, _) = output_loss_policy::occupied_outputs();
    let wm = &fixture.wm;
    let mut broker = described();
    let mut bar = bar();
    assert!(publish(&mut bar, wm, &layout, &broker).is_some());
    // Only the broker has been told: neither the layout nor policy hides it.
    broker.request(BrokerFileRequest::SurfaceRemoved { surface: EDITOR });
    assert_eq!(scene(wm).outputs[0].focus, Some(EDITOR));
    assert_eq!(
        publish(&mut bar, wm, &layout, &broker),
        Some(vec![row(1, 1, None), row(2, 1, Some("Browser"))])
    );
}

#[test]
fn a_policy_reconnect_changes_nothing_and_a_returned_output_starts_blank() {
    let (mut fixture, layout, [left, right]) = output_loss_policy::occupied_outputs();
    let wm = &mut fixture.wm;
    let broker = described();
    let mut bar = bar();
    assert!(publish(&mut bar, wm, &layout, &broker).is_some());

    let reducer = &mut wm.public.as_mut().unwrap().reducer;
    let _ = reducer.disconnect(1);
    reducer.connect(2).unwrap();
    assert_eq!(publish(&mut bar, wm, &layout, &broker), None);

    let mut replace = |outputs: &[sophia_engine::HeadlessOutput]| {
        wm.update_output_work_areas_at(&layout, outputs, &wm_output_bounds(outputs), left)
            .unwrap();
        publish(&mut bar, wm, &layout, &broker)
    };
    assert_eq!(replace(&[left]), Some(vec![row(1, 1, Some("Editor"))]));
    assert_eq!(
        replace(&[left, right]),
        Some(vec![row(1, 1, Some("Editor")), row(2, 2, None)])
    );
}
