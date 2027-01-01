//! Static backgrounds belong to Session. Selection changes only at a committed
//! profile or topology. A worker reads one selected image at a time.
mod loader;
mod personal;

use super::{DesktopProfileReloadOutcome, LiveOutputTopologyOwner, PersistentXtermSessionConfig};
use sophia_backend_live::{
    LiveBackgroundImage, LiveBackgroundTarget, LiveProductionNativeScanout,
    LiveProductionVisualRuntime,
};
use sophia_config::DesktopWallpaper;
use sophia_engine::{BackgroundPixels, CompositorRgb8, HeadlessOutput};
use sophia_protocol::OutputId;
use sophia_runtime::image_budget::ImageBudget;
use std::{
    collections::BTreeMap,
    sync::{Arc, Weak, mpsc},
};

// Leave space for fills even while old frames hold full-size images.
const PIXEL_LIMIT: u64 = 44 * 1024 * 1024;
const SOLID_ROOM: u64 = 4096;
type Image = Arc<LiveBackgroundImage>;
type Loaded = Result<Image, &'static str>;

#[derive(Clone, Copy, Eq, PartialEq)]
struct Selection {
    profile: u64,
    owner: u64,
    transition: u64,
    publication: u64,
}

struct Output {
    target: LiveBackgroundTarget,
    setting: DesktopWallpaper,
    fill: Image,
    installed: Option<Image>,
    pending: bool,
    revision: u64,
}

impl Output {
    fn visible(&self) -> &Image {
        self.installed.as_ref().unwrap_or(&self.fill)
    }
}

struct Reading {
    target: LiveBackgroundTarget,
    revision: u64,
    result: mpsc::Receiver<Loaded>,
}

pub(super) struct Backgrounds {
    personal: personal::Personal,
    configured: Option<sophia_config::ConfigGeneration>,
    budget: ImageBudget,
    files: ImageBudget,
    revision: u64,
    changed: bool,
    selection: Option<Selection>,
    outputs: BTreeMap<OutputId, Output>,
    // Renderer copies may survive a replacement and even an output's removal.
    retained: Vec<(OutputId, Weak<LiveBackgroundImage>)>,
    reading: Option<Reading>,
}

impl Backgrounds {
    pub(super) fn new() -> Self {
        let budget = ImageBudget::new(PIXEL_LIMIT);
        Self {
            personal: personal::Personal::default(),
            configured: None,
            files: budget.within(PIXEL_LIMIT - SOLID_ROOM),
            budget,
            revision: 0,
            changed: false,
            selection: None,
            outputs: BTreeMap::new(),
            retained: Vec::new(),
            reading: None,
        }
    }

    /// An explicit reload also refreshes a file replaced at the same path.
    pub(super) fn reload(&mut self, outcome: DesktopProfileReloadOutcome) {
        if matches!(
            outcome,
            DesktopProfileReloadOutcome::Unchanged
                | DesktopProfileReloadOutcome::Applied
                | DesktopProfileReloadOutcome::RestartRequired
        ) {
            self.selection = None;
            self.personal.refresh();
        }
    }

    /// Called before first paint and after stable owner turns. Do no device
    /// discovery, file work or repaint on an unchanged, idle desktop.
    pub(super) fn service(
        &mut self,
        config: &PersistentXtermSessionConfig,
        topology: &LiveOutputTopologyOwner,
        native: &LiveProductionNativeScanout,
        runtime: &mut LiveProductionVisualRuntime,
        wake: &super::OwnerWake,
    ) {
        let profile = config
            .active_launch_profile
            .as_ref()
            .unwrap_or_else(|| config.session_profile.candidate());
        if self.configured != Some(config.desktop_profile.generation) {
            self.configured = Some(config.desktop_profile.generation);
            self.personal.configure(
                profile.user_wallpaper,
                config.desktop_profile_source.as_deref(),
            );
        }
        let personal_changed = self.personal.poll(|| wake.notifier());
        let settings = &profile.wallpapers;
        if settings.is_empty()
            && self.personal.rules.is_empty()
            && self.outputs.is_empty()
            && self.reading.is_none()
        {
            self.selection = None;
            return;
        }
        let selection = Selection {
            profile: config.desktop_profile.generation.raw(),
            owner: native.retirement_owner_identity(),
            transition: topology.transition,
            publication: topology.publication_generation,
        };
        if personal_changed
            || self.selection != Some(selection)
            || self
                .outputs
                .values()
                .any(|output| !runtime.background_target_current(&output.target))
        {
            let personal = self.personal.rules.clone();
            self.reconcile(runtime, selection, &topology.outputs, |output| {
                let key = native.primary_connector_key(output);
                select(&personal, settings, key)
            });
        }
        self.poll(runtime, || wake.notifier());
    }

    fn reconcile<'a>(
        &mut self,
        runtime: &mut LiveProductionVisualRuntime,
        selection: Selection,
        outputs: &[HeadlessOutput],
        choice: impl Fn(OutputId) -> Option<&'a DesktopWallpaper>,
    ) {
        let refresh_files = self.selection.is_none();
        let mut previous = std::mem::take(&mut self.outputs);
        for output in outputs {
            let Some(target) = runtime.background_target(output.id) else {
                continue;
            };
            let Some(revision) = self.revision.checked_add(1) else {
                break;
            };
            self.revision = revision;
            let old = previous.remove(&output.id);
            let Some(setting) = choice(output.id) else {
                if old.is_some() {
                    self.changed |= runtime
                        .replace_background(&target, revision, None)
                        .unwrap_or(false);
                }
                continue;
            };
            // Keep committed pixels through rollback and unrelated profile
            // changes. A result in flight cannot be moved to a new target.
            let next = if let Some(mut old) =
                old.filter(|old| old.target.output() == target.output() && old.setting == *setting)
            {
                // A different output may have released enough room for an
                // image previously refused by the shared budget.
                old.pending |= ((refresh_files || old.installed.is_none())
                    && setting.image.is_some())
                    || self
                        .reading
                        .as_ref()
                        .is_some_and(|job| job.revision == old.revision);
                old.target = target;
                old.revision = revision;
                old
            } else {
                let color = setting.color;
                let solid = LiveBackgroundImage::solid(
                    &self.budget,
                    CompositorRgb8 {
                        red: color.red,
                        green: color.green,
                        blue: color.blue,
                    },
                );
                let Ok(fill) = solid else {
                    self.changed |= runtime
                        .replace_background(&target, revision, None)
                        .unwrap_or(false);
                    failed(output.id, "fill-budget");
                    continue;
                };
                Output {
                    target,
                    setting: setting.clone(),
                    fill,
                    installed: None,
                    pending: setting.image.is_some(),
                    revision,
                }
            };
            match runtime.replace_background(&next.target, revision, Some(next.visible().clone())) {
                Ok(changed) => self.changed |= changed,
                Err(_) => {
                    failed(output.id, "placement");
                    continue;
                }
            }
            self.outputs.insert(output.id, next);
        }
        self.selection = Some(selection);
    }

    fn poll(
        &mut self,
        runtime: &mut LiveProductionVisualRuntime,
        wake: impl Fn() -> sophia_wake::Notifier,
    ) {
        self.advance(runtime, &wake);
        // The native service pass has already run this turn. Wake it once
        // after a real change instead of waiting for unrelated input.
        if std::mem::take(&mut self.changed) {
            wake().notify();
        }
    }

    fn advance(
        &mut self,
        runtime: &mut LiveProductionVisualRuntime,
        wake: &impl Fn() -> sophia_wake::Notifier,
    ) {
        if let Some(job) = self.reading.as_ref() {
            let result = match job.result.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Disconnected) => Err("reader-stopped"),
                Err(mpsc::TryRecvError::Empty) => return,
            };
            let job = self.reading.take().expect("pending background read");
            self.install(runtime, job, result);
        }
        if !self.outputs.values().any(|out| out.pending) {
            return;
        }
        self.retained.retain(|(_, image)| image.strong_count() > 0);
        let active: u64 = self
            .outputs
            .values()
            .filter_map(|out| out.installed.as_ref())
            .map(|image| image.bytes().len() as u64)
            .sum();
        for (&id, output) in &mut self.outputs {
            if !output.pending {
                continue;
            }
            if self
                .retained
                .iter()
                .filter(|(other, _)| *other == id)
                .count()
                >= 2
            {
                // The last reader wakes us after refunding the pixels.
                continue;
            }
            let size = output.target.output().size;
            let bytes = u64::try_from(size.width)
                .ok()
                .zip(u64::try_from(size.height).ok())
                .and_then(|(w, h)| w.checked_mul(h)?.checked_mul(4))
                .unwrap_or(u64::MAX);
            let held = output
                .installed
                .as_ref()
                .map_or(0, |image| image.bytes().len() as u64);
            if bytes > PIXEL_LIMIT - SOLID_ROOM - (active - held) {
                output.pending = false;
                failed(id, "image-budget");
                continue;
            }
            if bytes > PIXEL_LIMIT - SOLID_ROOM - active {
                // A single large image can fit, but two copies cannot.
                // Make its precharged fill visible so the old frame can retire.
                let Some(revision) = self.revision.checked_add(1) else {
                    return;
                };
                if let Ok(changed) =
                    runtime.replace_background(&output.target, revision, Some(output.fill.clone()))
                {
                    self.changed |= changed;
                    self.revision = revision;
                    output.installed = None;
                }
                return;
            }
            let Ok(reservation) = LiveBackgroundImage::reserve(&self.files, size) else {
                // The live set fits. A retired copy still holds the debit.
                continue;
            };
            output.pending = false;
            let Some(path) = output.setting.image.clone() else {
                continue;
            };
            let reservation = reservation.with_release_wake(wake());
            let mode = output.setting.mode;
            let rgb = output.setting.color;
            let (send, result) = mpsc::sync_channel(1);
            let notifier = wake();
            let spawn = std::thread::Builder::new()
                .name("wallpaper".into())
                .spawn(move || {
                    let image = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        loader::load(&path, reservation, mode, [rgb.red, rgb.green, rgb.blue])
                    }))
                    .unwrap_or(Err("reader-stopped"));
                    if send.send(image).is_ok() {
                        notifier.notify();
                    }
                });
            if spawn.is_err() {
                failed(id, "reader-start");
                continue;
            }
            self.reading = Some(Reading {
                target: output.target.clone(),
                revision: output.revision,
                result,
            });
            break;
        }
    }

    fn install(&mut self, runtime: &mut LiveProductionVisualRuntime, job: Reading, loaded: Loaded) {
        let id = job.target.output().id;
        let Some(output) = self.outputs.get_mut(&id) else {
            return;
        };
        if output.revision != job.revision || !runtime.background_target_current(&job.target) {
            return;
        }
        let image = match loaded {
            Ok(image) => image,
            Err(reason) => {
                failed(id, reason);
                return;
            }
        };
        let Some(revision) = self.revision.checked_add(1) else {
            return;
        };
        match runtime.replace_background(&job.target, revision, Some(image.clone())) {
            Ok(changed) => self.changed |= changed,
            Err(_) => {
                failed(id, "stale");
                return;
            }
        }
        self.revision = revision;
        self.retained.push((id, Arc::downgrade(&image)));
        output.installed = Some(image);
    }
}

fn failed(output: OutputId, reason: &'static str) {
    crate::session_eprintln!(
        "sophia_wallpaper schema=1 output={} status=unavailable reason={reason}",
        output.raw()
    );
}

/// A personal rule wins on this output alone, even over a more specific
/// package rule. Other outputs continue to use their packaged settings.
fn select<'a>(
    personal: &'a [DesktopWallpaper],
    packaged: &'a [DesktopWallpaper],
    key: Option<&str>,
) -> Option<&'a DesktopWallpaper> {
    choose(personal, key).or_else(|| choose(packaged, key))
}

/// A mirror group uses its primary head. A GPU-qualified name wins over a
/// bare connector, then the default covers all otherwise unmatched outputs.
fn choose<'a>(
    settings: &'a [DesktopWallpaper],
    connector: Option<&str>,
) -> Option<&'a DesktopWallpaper> {
    let named = |name| {
        settings
            .iter()
            .find(|item| item.connector.as_deref() == Some(name))
    };
    connector
        .and_then(|key| {
            named(key).or_else(|| key.rsplit_once('/').and_then(|(_, name)| named(name)))
        })
        .or_else(|| settings.iter().find(|item| item.connector.is_none()))
}

#[path = "../../tests/support/background.rs"]
mod tests;
