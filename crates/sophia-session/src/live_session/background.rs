//! Static backgrounds belong to Session. Selection changes only at a committed
//! profile or topology. A worker reads one selected image at a time.
mod ppm;

use super::{LiveOutputTopologyOwner, PersistentXtermSessionConfig};
use sophia_backend_live::{
    LiveBackgroundImage, LiveBackgroundTarget, LiveProductionNativeScanout,
    LiveProductionVisualRuntime,
};
use sophia_config::DesktopWallpaper;
use sophia_engine::{CompositorRgb8, HeadlessOutput};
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
    image: Image,
    pending: bool,
    revision: u64,
}

struct Reading {
    target: LiveBackgroundTarget,
    revision: u64,
    result: mpsc::Receiver<Loaded>,
}

pub(super) struct Backgrounds {
    budget: ImageBudget,
    files: ImageBudget,
    revision: u64,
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
            files: budget.within(PIXEL_LIMIT - SOLID_ROOM),
            budget,
            revision: 0,
            selection: None,
            outputs: BTreeMap::new(),
            retained: Vec::new(),
            reading: None,
        }
    }

    /// An explicit reload also refreshes a file replaced at the same path.
    pub(super) fn refresh(&mut self) {
        self.selection = None;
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
        let settings = &config
            .active_launch_profile
            .as_ref()
            .unwrap_or_else(|| config.session_profile.candidate())
            .wallpapers;
        if settings.is_empty() && self.outputs.is_empty() && self.reading.is_none() {
            return;
        }
        let selection = Selection {
            profile: config.desktop_profile.generation.raw(),
            owner: native.retirement_owner_identity(),
            transition: topology.transition,
            publication: topology.publication_generation,
        };
        if self.selection != Some(selection)
            || self
                .outputs
                .values()
                .any(|output| !runtime.background_target_current(&output.target))
        {
            let capabilities = if settings.iter().any(|setting| setting.connector.is_some()) {
                native.output_capabilities().unwrap_or_default()
            } else {
                Vec::new()
            };
            self.reconcile(runtime, selection, &topology.outputs, |output| {
                let primary = native.primary_head_index(output);
                let connector = capabilities.iter().find(|cap| {
                    cap.head()
                        .and_then(|id| native.head_index_for_output_head(output, id))
                        .is_some_and(|index| Some(index) == primary)
                });
                choose(
                    settings,
                    connector.map(|cap| (cap.connector_key(), cap.connector_name())),
                )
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
        let reload = self
            .selection
            .is_none_or(|old| old.profile != selection.profile);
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
                    let _ = runtime.replace_background(&target, revision, None);
                }
                continue;
            };
            // Retain the committed pixels over rollback. Reacquire the target
            // even for an identical output so an old worker cannot install.
            let (image, pending) = if let Some(old) = old.filter(|old| {
                !reload && old.target.output() == target.output() && old.setting == *setting
            }) {
                (
                    old.image,
                    old.pending
                        || self
                            .reading
                            .as_ref()
                            .is_some_and(|job| job.revision == old.revision),
                )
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
                let Ok(solid) = solid else {
                    let _ = runtime.replace_background(&target, revision, None);
                    failed(output.id, "fill-budget");
                    continue;
                };
                (solid, setting.image.is_some())
            };
            if runtime
                .replace_background(&target, revision, Some(image.clone()))
                .is_err()
            {
                failed(output.id, "placement");
                continue;
            }
            self.outputs.insert(
                output.id,
                Output {
                    target,
                    setting: setting.clone(),
                    image,
                    pending,
                    revision,
                },
            );
        }
        self.selection = Some(selection);
    }

    fn poll(
        &mut self,
        runtime: &mut LiveProductionVisualRuntime,
        wake: impl Fn() -> sophia_wake::Notifier,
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
        for (&id, output) in &mut self.outputs {
            if !std::mem::take(&mut output.pending) {
                continue;
            }
            let Some(path) = output.setting.image.clone() else {
                continue;
            };
            self.retained.retain(|(_, image)| image.strong_count() > 0);
            if self
                .retained
                .iter()
                .filter(|(other, _)| *other == id)
                .count()
                >= 2
            {
                failed(id, "retiring");
                continue;
            }
            let size = output.target.output().size;
            let Ok(reservation) = LiveBackgroundImage::reserve(&self.files, size) else {
                failed(id, "image-budget");
                continue;
            };
            let (send, result) = mpsc::sync_channel(1);
            let notifier = wake();
            let spawn = std::thread::Builder::new()
                .name("wallpaper".into())
                .spawn(move || {
                    let image = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        ppm::load(&path, size, reservation)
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
        if runtime
            .replace_background(&job.target, revision, Some(image.clone()))
            .is_err()
        {
            failed(id, "stale");
            return;
        }
        self.revision = revision;
        self.retained.push((id, Arc::downgrade(&image)));
        output.image = image;
    }
}

fn failed(output: OutputId, reason: &'static str) {
    crate::session_eprintln!(
        "sophia_wallpaper schema=1 output={} status=unavailable reason={reason}",
        output.raw()
    );
}

/// A mirror group uses its primary head. A GPU-qualified name wins over a
/// bare connector, then the default covers all otherwise unmatched outputs.
fn choose<'a>(
    settings: &'a [DesktopWallpaper],
    connector: Option<(&str, &str)>,
) -> Option<&'a DesktopWallpaper> {
    let named = |name| {
        settings
            .iter()
            .find(|item| item.connector.as_deref() == Some(name))
    };
    connector
        .and_then(|(key, name)| named(key).or_else(|| named(name)))
        .or_else(|| settings.iter().find(|item| item.connector.is_none()))
}
