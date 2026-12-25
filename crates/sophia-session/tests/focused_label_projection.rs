//! The focused-window label a granted bar may see (t043).

use sophia_broker::{MetadataBroker, MetadataBrokerCommand, MetadataBrokerEvent};
use sophia_engine::ChromeDescriptorTable;
use sophia_protocol::{
    DisplayLabel, MetadataDisclosure, NamespaceProfile, OutputId, PolicyOutputSnapshot, Rect,
    ReducedMetadataCandidate, SurfaceId,
};
use sophia_session::focused_label_projection::{
    DisclosedIdentity, FocusedLabelPublication, FocusedLabelSetting as Setting, FocusedLabelState,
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

fn update<'a>(
    bar: &'a mut FocusedLabelState,
    outputs: &[PolicyOutputSnapshot],
    broker: &Broker,
) -> Option<&'a FocusedLabelPublication> {
    bar.update(outputs, |surface| broker.identity(surface))
}

/// The labels of a publication that must exist.
fn labels(publication: Option<&FocusedLabelPublication>) -> Vec<Option<&str>> {
    publication
        .expect("a publication")
        .labels
        .iter()
        .map(|row| row.label.as_ref().map(|label| label.text.as_str()))
        .collect()
}

#[test]
fn focus_on_an_undescribed_window_clears_the_previous_label() {
    let mut broker = Broker::default();
    broker.admit(A, MetadataDisclosure::ClassOnly);
    broker.admit(B, MetadataDisclosure::ClassOnly);
    broker.describe(A, 1, text("Editor"));
    let mut bar = bar(Setting::default());

    let on_a = [output(1, 1, Some(A))];
    assert_eq!(labels(update(&mut bar, &on_a, &broker)), [Some("Editor")]);
    assert!(update(&mut bar, &on_a, &broker).is_none(), "unchanged");

    let on_b = [output(1, 1, Some(B))];
    assert_eq!(labels(update(&mut bar, &on_b, &broker)), [None]);
    assert!(update(&mut bar, &on_b, &broker).is_none(), "cleared once");

    broker.describe(B, 1, text("Browser"));
    let published = update(&mut bar, &on_b, &broker);
    assert_eq!(published.unwrap().generation, 3);
    assert_eq!(published.unwrap().connection_epoch, 7);
    assert_eq!(labels(published), [Some("Browser")]);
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
            [expected],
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
        [None]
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
        [Some("Calc")]
    );

    // Even if text were left behind, a rule of `None` shows nothing.
    let left_behind = text("Salary.ods");
    let mut bar = bar(Setting::Title);
    let published = bar.update(&outputs, |_| {
        Some(DisclosedIdentity {
            ceiling: MetadataDisclosure::None,
            label: Some(&left_behind),
            class: Some(&left_behind),
        })
    });
    assert_eq!(labels(published), [None]);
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
        [Some("Salary.ods")]
    );

    broker.rule(A, MetadataDisclosure::ClassOnly);
    assert_eq!(labels(update(&mut bar, &outputs, &broker)), [None]);
    broker.describe(A, 2, text("Calc"));
    assert_eq!(labels(update(&mut bar, &outputs, &broker)), [Some("Calc")]);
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
        [Some("Editor"), Some("Browser")]
    );

    // Focus leaves one output; the other keeps its own label.
    let one_empty = [output(1, 1, None), output(2, 1, Some(B))];
    assert_eq!(
        labels(update(&mut bar, &one_empty, &broker)),
        [None, Some("Browser")]
    );

    // The same output id at a new generation is a new output.
    let replaced = [output(1, 1, None), output(2, 2, Some(B))];
    let published = update(&mut bar, &replaced, &broker).unwrap();
    assert_eq!(published.labels[1].output_generation, 2);

    let removed = [output(1, 1, None)];
    assert_eq!(labels(update(&mut bar, &removed, &broker)), [None]);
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
        [Some("Editor")]
    );
    broker.close(A);
    assert_eq!(labels(update(&mut bar, &outputs, &broker)), [None]);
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
    assert_eq!(labels(update(&mut bar, &outputs, &broker)), [None]);
}
