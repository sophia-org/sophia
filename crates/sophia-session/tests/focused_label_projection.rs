//! The focused-window label a granted bar may see (t043).

#[path = "../src/focused_label_projection.rs"]
mod projection;

use projection::{
    DisclosedIdentity, FocusedLabelError, FocusedLabelPublication, FocusedLabelSetting as Setting,
    FocusedLabelState,
};
use sophia_broker::{MetadataBroker, MetadataBrokerCommand, MetadataBrokerEvent};
use sophia_engine::ChromeDescriptorTable;
use sophia_protocol::{
    DisplayLabel, MetadataDisclosure, NamespaceProfile, OutputId, POLICY_MAX_OUTPUTS,
    PolicyOutputSnapshot, Rect, ReducedMetadataCandidate, SurfaceId,
};
use std::collections::BTreeMap;

const A: SurfaceId = SurfaceId::new(1, 1);
const B: SurfaceId = SurfaceId::new(2, 1);

/// The real broker reducer and Engine table, plus the separate class that the
/// broker wire cannot carry yet.
#[derive(Default)]
struct Broker {
    reducer: MetadataBroker,
    table: ChromeDescriptorTable,
    rules: BTreeMap<SurfaceId, MetadataDisclosure>,
    classes: BTreeMap<SurfaceId, DisplayLabel>,
}

impl Broker {
    fn apply(&mut self, commands: Vec<MetadataBrokerCommand>) {
        for command in commands {
            match command {
                MetadataBrokerCommand::PublishRule(rule) => {
                    self.rules.insert(rule.surface, rule.disclosure);
                }
                MetadataBrokerCommand::EmitDescriptor { descriptor, .. } => {
                    self.table.apply_metadata(descriptor);
                }
                MetadataBrokerCommand::RetireSurface { surface } => {
                    self.table.remove_surface(surface);
                    self.rules.remove(&surface);
                    self.classes.remove(&surface);
                }
            }
        }
    }

    fn admit(&mut self, surface: SurfaceId, rule: MetadataDisclosure) {
        let commands = self
            .reducer
            .update(MetadataBrokerEvent::SurfaceAdmitted {
                surface,
                profile: NamespaceProfile::Confined,
            })
            .unwrap();
        self.apply(commands);
        self.rule(surface, rule);
    }

    fn rule(&mut self, surface: SurfaceId, rule: MetadataDisclosure) {
        let commands = self.reducer.set_disclosure(surface, rule).unwrap();
        self.apply(commands);
    }

    fn describe(&mut self, surface: SurfaceId, generation: u64, label: DisplayLabel) {
        let commands = self
            .reducer
            .update(MetadataBrokerEvent::CandidateReduced(
                ReducedMetadataCandidate {
                    surface,
                    label: Some(label),
                    disclosure: self.rules[&surface],
                    generation,
                },
            ))
            .unwrap();
        self.apply(commands);
    }

    fn close(&mut self, surface: SurfaceId) {
        let commands = self
            .reducer
            .update(MetadataBrokerEvent::SurfaceRemoved { surface })
            .unwrap();
        self.apply(commands);
    }

    fn identity(&self, surface: SurfaceId) -> Option<DisclosedIdentity<'_>> {
        Some(DisclosedIdentity {
            ceiling: *self.rules.get(&surface)?,
            label: self.table.get(surface)?.label.as_ref(),
            class: self.classes.get(&surface),
        })
    }
}

fn text(text: &str) -> DisplayLabel {
    DisplayLabel {
        text: text.into(),
        redacted: false,
    }
}

fn output(id: u64, generation: u64, focus: Option<SurfaceId>) -> PolicyOutputSnapshot {
    let bounds = Rect {
        x: 0,
        y: 0,
        width: 100,
        height: 100,
    };
    PolicyOutputSnapshot {
        output: OutputId::from_raw(id),
        generation,
        focus,
        bounds,
        work_area: bounds,
        policy_key: None,
    }
}

fn bar(setting: Setting) -> FocusedLabelState {
    FocusedLabelState::new(7, Some(setting))
}

/// Updates through a publisher that accepts, and returns what it was given.
fn update(
    bar: &mut FocusedLabelState,
    outputs: &[PolicyOutputSnapshot],
    broker: &Broker,
) -> Option<FocusedLabelPublication> {
    let mut accepted = None;
    let published = bar
        .update(
            outputs,
            |surface| broker.identity(surface),
            |publication| {
                accepted = Some(publication.clone());
                Ok::<_, ()>(())
            },
        )
        .unwrap();
    assert_eq!(published, accepted.is_some());
    accepted
}

/// Updates through a full journal, and returns what it refused.
fn refused(
    bar: &mut FocusedLabelState,
    outputs: &[PolicyOutputSnapshot],
    broker: &Broker,
) -> FocusedLabelPublication {
    let mut offered = None;
    let result = bar.update(
        outputs,
        |surface| broker.identity(surface),
        |publication| {
            offered = Some(publication.clone());
            Err("saturated")
        },
    );
    assert_eq!(result, Err(FocusedLabelError::Publish("saturated")));
    offered.expect("a publication was offered")
}

/// The labels of a publication that must exist.
fn labels(publication: Option<FocusedLabelPublication>) -> Vec<Option<String>> {
    publication
        .expect("a publication")
        .labels
        .into_iter()
        .map(|row| row.label.map(|label| label.text))
        .collect()
}

fn rows<const N: usize>(rows: [Option<&str>; N]) -> Vec<Option<String>> {
    rows.map(|label| label.map(str::to_owned)).to_vec()
}

#[test]
fn focus_on_an_undescribed_window_clears_the_previous_label() {
    let mut broker = Broker::default();
    broker.admit(A, MetadataDisclosure::ClassOnly);
    broker.admit(B, MetadataDisclosure::ClassOnly);
    broker.describe(A, 1, text("Editor"));
    let mut bar = bar(Setting::default());

    let on_a = [output(1, 1, Some(A))];
    assert_eq!(
        labels(update(&mut bar, &on_a, &broker)),
        rows([Some("Editor")])
    );
    assert!(update(&mut bar, &on_a, &broker).is_none(), "unchanged");

    let on_b = [output(1, 1, Some(B))];
    assert_eq!(labels(update(&mut bar, &on_b, &broker)), rows([None]));
    assert!(update(&mut bar, &on_b, &broker).is_none(), "cleared once");

    broker.describe(B, 1, text("Browser"));
    let published = update(&mut bar, &on_b, &broker).unwrap();
    assert_eq!((published.connection_epoch, published.generation), (7, 3));
    assert_eq!(labels(Some(published)), rows([Some("Browser")]));
    assert!(update(&mut bar, &on_b, &broker).is_none(), "published once");
}

#[test]
fn each_component_sees_its_own_setting_for_the_same_focus() {
    let mut broker = Broker::default();
    broker.admit(A, MetadataDisclosure::Full);
    broker.describe(A, 1, text("Salary.ods"));
    broker.classes.insert(A, text("Calc"));
    let outputs = [output(1, 1, Some(A))];

    for (setting, expected) in [
        (Setting::default(), Some("Calc")),
        (Setting::Title, Some("Salary.ods")),
        (Setting::None, None),
    ] {
        assert_eq!(
            labels(update(&mut bar(setting), &outputs, &broker)),
            rows([expected]),
            "{setting:?}"
        );
    }
}

/// Today's broker sends one label and does not say which kind it is.
#[test]
fn a_class_setting_never_shows_a_label_that_may_be_a_title() {
    let mut broker = Broker::default();
    broker.admit(A, MetadataDisclosure::Full);
    broker.describe(A, 1, text("Salary.ods"));
    let outputs = [output(1, 1, Some(A))];
    assert_eq!(
        labels(update(&mut bar(Setting::Class), &outputs, &broker)),
        rows([None])
    );
}

#[test]
fn a_title_setting_stays_under_the_brokers_ceiling() {
    let mut broker = Broker::default();
    let outputs = [output(1, 1, Some(A))];
    broker.admit(A, MetadataDisclosure::ClassOnly);
    broker.describe(A, 1, text("Calc"));
    assert_eq!(
        labels(update(&mut bar(Setting::Title), &outputs, &broker)),
        rows([Some("Calc")])
    );

    // Even if text were left behind, a rule of `None` shows nothing.
    let left_behind = text("Salary.ods");
    let identity = |_| {
        Some(DisclosedIdentity {
            ceiling: MetadataDisclosure::None,
            label: Some(&left_behind),
            class: Some(&left_behind),
        })
    };
    let published = bar(Setting::Title).update(&outputs, identity, |publication| {
        assert_eq!(publication.labels[0].label, None);
        Ok::<_, ()>(())
    });
    assert_eq!(published, Ok(true));
}

#[test]
fn a_lowered_rule_clears_the_title_until_a_class_arrives() {
    let mut broker = Broker::default();
    broker.admit(A, MetadataDisclosure::Full);
    broker.describe(A, 1, text("Salary.ods"));
    let outputs = [output(1, 1, Some(A))];
    let mut bar = bar(Setting::Title);
    assert_eq!(
        labels(update(&mut bar, &outputs, &broker)),
        rows([Some("Salary.ods")])
    );

    broker.rule(A, MetadataDisclosure::ClassOnly);
    assert_eq!(labels(update(&mut bar, &outputs, &broker)), rows([None]));
    broker.describe(A, 2, text("Calc"));
    assert_eq!(
        labels(update(&mut bar, &outputs, &broker)),
        rows([Some("Calc")])
    );
}

#[test]
fn outputs_keep_separate_labels_as_focus_and_topology_change() {
    let mut broker = Broker::default();
    for (surface, label) in [(A, "Editor"), (B, "Browser")] {
        broker.admit(surface, MetadataDisclosure::ClassOnly);
        broker.describe(surface, 1, text(label));
    }
    let mut bar = bar(Setting::Class);
    let both = [output(1, 1, Some(A)), output(2, 1, Some(B))];
    assert_eq!(
        labels(update(&mut bar, &both, &broker)),
        rows([Some("Editor"), Some("Browser")])
    );

    // Focus leaves one output; the other keeps its own label.
    let one_empty = [output(1, 1, None), output(2, 1, Some(B))];
    assert_eq!(
        labels(update(&mut bar, &one_empty, &broker)),
        rows([None, Some("Browser")])
    );

    // The same output id at a new generation is a new output.
    let replaced = [output(1, 1, None), output(2, 2, Some(B))];
    let published = update(&mut bar, &replaced, &broker).unwrap();
    assert_eq!(published.labels[1].output_generation, 2);

    let removed = [output(1, 1, None)];
    assert_eq!(labels(update(&mut bar, &removed, &broker)), rows([None]));
}

#[test]
fn a_closed_window_clears_even_if_focus_still_names_it() {
    let mut broker = Broker::default();
    broker.admit(A, MetadataDisclosure::ClassOnly);
    broker.describe(A, 1, text("Editor"));
    let outputs = [output(1, 1, Some(A))];
    let mut bar = bar(Setting::Class);
    assert_eq!(
        labels(update(&mut bar, &outputs, &broker)),
        rows([Some("Editor")])
    );
    broker.close(A);
    assert_eq!(labels(update(&mut bar, &outputs, &broker)), rows([None]));
}

#[test]
fn a_component_without_a_grant_is_sent_nothing() {
    let mut broker = Broker::default();
    broker.admit(A, MetadataDisclosure::Full);
    broker.describe(A, 1, text("Salary.ods"));
    let mut denied = FocusedLabelState::new(7, None);
    assert!(update(&mut denied, &[output(1, 1, Some(A))], &broker).is_none());
}

#[test]
fn a_truncated_label_keeps_its_mark_and_unsafe_text_is_absent() {
    let mut broker = Broker::default();
    broker.admit(A, MetadataDisclosure::Full);
    let outputs = [output(1, 1, Some(A))];
    let mut bar = bar(Setting::Title);
    let shortened = DisplayLabel {
        text: "Long titl".into(),
        redacted: true,
    };
    broker.describe(A, 1, shortened.clone());
    let published = update(&mut bar, &outputs, &broker).unwrap();
    assert_eq!(published.labels[0].label, Some(shortened));

    // Engine's table accepts a bidi override; the shell text rule does not.
    broker.describe(A, 2, text("gpj.\u{202e}exe"));
    assert!(broker.table.get(A).unwrap().label.is_some());
    assert_eq!(labels(update(&mut bar, &outputs, &broker)), rows([None]));
}

#[test]
fn a_refused_clear_is_offered_again_until_it_is_accepted() {
    let mut broker = Broker::default();
    broker.admit(A, MetadataDisclosure::ClassOnly);
    broker.describe(A, 1, text("Editor"));
    let mut bar = bar(Setting::Class);
    assert!(update(&mut bar, &[output(1, 1, Some(A))], &broker).is_some());

    let cleared = [output(1, 1, None)];
    let first = refused(&mut bar, &cleared, &broker);
    assert_eq!(first.labels[0].label, None);
    assert_eq!(refused(&mut bar, &cleared, &broker), first);
    assert_eq!(update(&mut bar, &cleared, &broker), Some(first));
    assert!(update(&mut bar, &cleared, &broker).is_none(), "sent once");
}

#[test]
fn newer_focus_replaces_a_refused_update() {
    let mut broker = Broker::default();
    for (surface, label) in [(A, "Editor"), (B, "Browser")] {
        broker.admit(surface, MetadataDisclosure::ClassOnly);
        broker.describe(surface, 1, text(label));
    }
    let on_a = [output(1, 1, Some(A))];
    let on_b = [output(1, 1, Some(B))];
    let mut bar = bar(Setting::Class);
    assert!(update(&mut bar, &on_a, &broker).is_some());

    // The refused clear is never sent once another window has focus.
    let clear = refused(&mut bar, &[output(1, 1, None)], &broker);
    let published = update(&mut bar, &on_b, &broker).unwrap();
    assert_eq!(published.generation, clear.generation);
    assert_eq!(labels(Some(published)), rows([Some("Browser")]));

    // Focus back where the reader already is leaves nothing to send.
    refused(&mut bar, &[output(1, 1, None)], &broker);
    assert!(update(&mut bar, &on_b, &broker).is_none());
}

#[test]
fn a_reconnected_bar_gets_a_complete_publication() {
    let mut broker = Broker::default();
    broker.admit(A, MetadataDisclosure::ClassOnly);
    broker.describe(A, 1, text("Editor"));
    let outputs = [output(1, 1, Some(A))];
    assert!(update(&mut bar(Setting::Class), &outputs, &broker).is_some());

    let mut next = FocusedLabelState::new(8, Some(Setting::Class));
    let published = update(&mut next, &outputs, &broker).unwrap();
    assert_eq!((published.connection_epoch, published.generation), (8, 1));
    assert_eq!(labels(Some(published)), rows([Some("Editor")]));
}

#[test]
fn more_outputs_than_a_scene_admits_are_refused() {
    let broker = Broker::default();
    let outputs: Vec<_> = (1..=POLICY_MAX_OUTPUTS as u64 + 1)
        .map(|id| output(id, 1, None))
        .collect();
    let mut bar = bar(Setting::Class);
    let result = bar.update(&outputs, |_| None, |_| Ok::<_, ()>(()));
    assert_eq!(result, Err(FocusedLabelError::TooManyOutputs));
    let admitted = update(&mut bar, &outputs[1..], &broker).unwrap();
    assert_eq!(admitted.labels.len(), POLICY_MAX_OUTPUTS);
}
