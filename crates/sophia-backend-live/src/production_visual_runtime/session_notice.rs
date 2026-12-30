//! Trusted Session text is the last compositor layer. Only retired native
//! frames can acknowledge it. Losing coverage closes the owner's watch.
use super::*;
use std::os::unix::net::UnixStream;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

const LINE: i32 = 24;
const PAD: i32 = 8;
const INK: CompositorRgb8 = CompositorRgb8 {
    red: 255,
    green: 255,
    blue: 255,
};
const FILL: CompositorRgb8 = CompositorRgb8 {
    red: 126,
    green: 25,
    blue: 37,
};

#[derive(Clone)]
pub struct LiveSessionNotice {
    generation: u64,
    lines: Arc<[String]>,
    lock: Option<SessionLockEpoch>,
}

impl LiveSessionNotice {
    pub const MAX_LINES: usize = 24;

    /// The bundled mono font advances 0.6 em. Allow extra room for rounding.
    pub fn new(lines: Vec<String>) -> Option<Self> {
        if !(1..=Self::MAX_LINES).contains(&lines.len())
            || lines.iter().any(|s| {
                s.is_empty()
                    || s.len() > MAX_CHROME_LABEL_LEN
                    || !s.bytes().all(|b| (32..=126).contains(&b))
            })
        {
            return None;
        }
        Some(Self {
            generation: 0,
            lines: lines.into(),
            lock: None,
        })
    }

    /// One trusted Session line on a fill-only lock. It cannot be installed
    /// on the desktop or carried across an unlock.
    pub fn lock_activity(epoch: SessionLockEpoch, line: String) -> Option<Self> {
        let mut notice = Self::new(vec![line])?;
        notice.lock = Some(epoch);
        Some(notice)
    }

    /// How much of a screen's top so many lines cover.
    pub const fn height(lines: usize) -> i32 {
        lines as i32 * LINE + 2 * PAD
    }

    /// The line drawn at this point of a screen that shows so many.
    pub fn line_at(viewport: Rect, lines: usize, x: f64, y: f64) -> Option<usize> {
        let (left, top) = (f64::from(viewport.x), f64::from(viewport.y + PAD));
        let inside = x >= left && x < left + f64::from(viewport.width) && y >= top;
        inside
            .then(|| ((y - top) / f64::from(LINE)) as usize)
            .filter(|line| *line < lines)
    }

    fn node(&self, output: OutputId, row: u16) -> CompositorNodeId {
        match self.lock {
            Some(epoch) => CompositorNodeId::SessionLockNotice {
                output,
                epoch: epoch.raw(),
                row,
            },
            None => CompositorNodeId::SessionNotice { output, row },
        }
    }

    pub(super) fn belongs_to(&self, lock: Option<&SessionLockCover>) -> bool {
        match lock {
            Some(cover) => self.lock == Some(cover.epoch) && cover.images.is_empty(),
            None => self.lock.is_none(),
        }
    }

    fn fits(&self, viewport: Rect) -> bool {
        viewport.height >= Self::height(self.lines.len())
            && self
                .lines
                .iter()
                .all(|s| viewport.width >= s.len() as i32 * 10 + 2 * PAD)
    }

    pub(super) fn append(&self, list: &mut CompositorDisplayList, viewport: Rect) {
        if !self.fits(viewport)
            || list.commands.len() + 1 + self.lines.len() > MAX_COMPOSITOR_DISPLAY_COMMANDS
        {
            // Never clip a decision or stall desktop composition. No receipt.
            return;
        }
        let node = |row| self.node(list.output, row);
        list.commands
            .push(CompositorDisplayCommand::Rect(CompositorRect {
                node: node(0),
                generation: self.generation,
                opacity: 255,
                color: FILL,
                geometry: Rect {
                    height: Self::height(self.lines.len()),
                    ..viewport
                },
            }));
        for (i, line) in self.lines.iter().enumerate() {
            list.commands
                .push(CompositorDisplayCommand::Text(CompositorText {
                    node: node(i as u16 + 1),
                    generation: self.generation,
                    color: INK,
                    font_size_millis: 16_000,
                    text: line.clone(),
                    geometry: Rect {
                        x: viewport.x + PAD,
                        y: viewport.y + PAD + LINE * i as i32,
                        width: viewport.width - 2 * PAD,
                        height: LINE,
                    },
                }));
        }
    }

    fn shown(&self, target: HeadRenderTarget, frame: &OutputFrameDamageSnapshot) -> bool {
        let list = &frame.compositor_display_list;
        let output = target.output;
        if list.output != output
            || frame.output.id != output
            || frame.output.size != target.native_size
            || target.transform != OutputTransform::Normal
        {
            return false;
        }
        let start = list.commands.len().saturating_sub(1 + self.lines.len());
        let [CompositorDisplayCommand::Rect(fill), rows @ ..] = &list.commands[start..] else {
            return false;
        };
        let node = |row| self.node(output, row);
        let bounds = fill.geometry;
        let right = |r: Rect| i64::from(r.x) + i64::from(r.width);
        let bottom = |r: Rect| i64::from(r.y) + i64::from(r.height);
        let mut top = i64::from(bounds.y);
        fill.node == node(0)
            && fill.generation == self.generation
            && fill.color == FILL
            && fill.opacity == 255
            && bounds.x >= 0
            && bounds.y >= 0
            && right(bounds) <= i64::from(target.native_size.width)
            && bottom(bounds) <= i64::from(target.native_size.height)
            && rows.len() == self.lines.len()
            && rows
                .iter()
                .zip(self.lines.iter())
                .enumerate()
                .all(|(i, (cmd, line))| {
                    let CompositorDisplayCommand::Text(text) = cmd else {
                        return false;
                    };
                    let r = text.geometry;
                    let previous = std::mem::replace(&mut top, bottom(r));
                    let em = i64::from(text.font_size_millis);
                    text.node == node(i as u16 + 1)
                        && text.generation == self.generation
                        && text.color == INK
                        && text.text == *line
                        && em >= 12_000
                        && r.x >= bounds.x
                        && right(r) <= right(bounds)
                        && i64::from(r.y) >= previous
                        && bottom(r) <= bottom(bounds)
                        && i64::from(r.height) * 1000 >= em * 6 / 5
                        && i64::from(r.width) * 1000 >= em * 3 * line.len() as i64 / 5
                })
    }
}

pub(super) struct Installed {
    pub(super) notice: LiveSessionNotice,
    owner: crate::NativeFrameOwner,
    targets: Vec<HeadRenderTarget>,
    coverage: Option<Arc<()>>,
    watch: Option<UnixStream>,
}

/// Identifies one uninterrupted installation while an owner decision is pending.
/// Reinstalling even the same notice cannot restore the original coverage.
#[must_use]
pub struct SessionNoticeCoverage(std::sync::Weak<()>);

impl SessionNoticeCoverage {
    pub fn lost(&self) -> bool {
        self.0.strong_count() == 0
    }
}

impl Installed {
    fn monitored(&self) -> bool {
        self.coverage.is_some() || self.watch.is_some()
    }
}

impl Drop for Installed {
    fn drop(&mut self) {
        // Closing is not enough: a forked child holds a copy until it execs.
        if let Some(watch) = &self.watch {
            let _ = watch.shutdown(std::net::Shutdown::Both);
        }
    }
}

/// Borrowing both owners prevents carrying a receipt across a frame transition.
pub struct PresentedSessionNotice<'a>(&'a mut Installed);

impl PresentedSessionNotice<'_> {
    /// Number of scanout targets covered by this presentation receipt.
    pub fn head_count(&self) -> usize {
        self.0.targets.len()
    }

    #[cfg(feature = "test-support")]
    #[doc(hidden)]
    pub fn presented_lines(&self) -> &[String] {
        &self.0.notice.lines
    }

    pub fn confirms(&self, expected: &LiveSessionNotice) -> bool {
        // Only a clone of the owner's request shares this allocation.
        Arc::ptr_eq(&self.0.notice.lines, &expected.lines)
    }

    /// Bind a locked activity receipt to the same scanout owner and cover
    /// as the Session admission. Coverage has checked every retired target.
    pub fn locked_on(&self, owner: u64, cover: LiveSessionLockCoverage) -> bool {
        self.0.owner.raw() == owner
            && self.0.notice.lock == Some(cover.epoch)
            && self.0.targets.len() == cover.heads
            && self.0.targets.chunk_by(|a, b| a.output == b.output).count() == cover.outputs
    }

    pub fn track(self) -> SessionNoticeCoverage {
        SessionNoticeCoverage(Arc::downgrade(self.0.coverage.get_or_insert_default()))
    }

    pub fn continues(&self, coverage: &SessionNoticeCoverage) -> bool {
        self.0
            .coverage
            .as_ref()
            .is_some_and(|current| std::sync::Weak::ptr_eq(&coverage.0, &Arc::downgrade(current)))
    }

    pub fn watch(self) -> std::io::Result<UnixStream> {
        if self.0.watch.is_some() {
            return Err(std::io::Error::other("notice already watched"));
        }
        let (owner, peer) = UnixStream::pair()?;
        self.0.watch = Some(owner);
        Ok(peer)
    }
}

impl LiveProductionVisualRuntime {
    pub fn set_session_notice(
        &mut self,
        notice: Option<LiveSessionNotice>,
        scene: &LiveProductionCpuScene,
        native: &mut LiveProductionNativeScanout,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.set_session_notice_on(notice, scene, native)
    }

    pub(super) fn set_session_notice_on<T: NativeCompositionTarget>(
        &mut self,
        notice: Option<LiveSessionNotice>,
        scene: &LiveProductionCpuScene,
        native: &mut T,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.session_notice = None;
        if let Some(mut notice) = notice {
            if !notice.belongs_to(self.session_lock.as_ref())
                || (notice.lock.is_some() && self.session_lock_coverage_on(native).is_none())
                || self.native_suspended
                || !native.frame_service_available()
            {
                return Err("session display unavailable".into());
            }
            let mut targets = Vec::new();
            let mut heads = BTreeSet::new();
            for (output, viewport) in self.outputs.logical_viewports() {
                let group = native.head_targets(output);
                if !notice.fits(viewport)
                    || group.is_empty()
                    || group.iter().any(|t| {
                        t.output != output
                            || t.transform != OutputTransform::Normal
                            || !heads.insert(t.head)
                    })
                {
                    return Err("session notice needs complete readable outputs".into());
                }
                targets.extend(group);
            }
            if targets.is_empty() {
                return Err("session notice requires an output".into());
            }
            // Even a reinstall of the same request needs new frames. A
            // previous scanout may still be visible while repaint queues.
            static NEXT: AtomicU64 = AtomicU64::new(1);
            notice.generation = NEXT
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
                .map_err(|_| "session notice generation exhausted")?;
            self.session_notice = Some(Installed {
                notice,
                owner: native.frame_owner(),
                targets,
                coverage: None,
                watch: None,
            });
        }
        if let Err(error) = self.queue_retained_projection(scene, native) {
            self.session_notice = None;
            return Err(error);
        }
        Ok(())
    }

    pub fn presented_session_notice<'a>(
        &'a mut self,
        native: &'a LiveProductionNativeScanout,
    ) -> Option<PresentedSessionNotice<'a>> {
        self.presented_session_notice_on(native)
    }

    pub(super) fn presented_session_notice_on<'a, T: NativeCompositionTarget>(
        &'a mut self,
        native: &'a T,
    ) -> Option<PresentedSessionNotice<'a>> {
        if !self.notice_covered(native) {
            if self.session_notice.as_ref()?.monitored() {
                self.session_notice = None;
            }
            return None;
        }
        self.session_notice.as_mut().map(PresentedSessionNotice)
    }

    pub(super) fn recheck_session_notice<T: NativeCompositionTarget>(&mut self, native: &T) {
        if self
            .session_notice
            .as_ref()
            .is_some_and(Installed::monitored)
            && !self.notice_covered(native)
        {
            self.session_notice = None;
        }
    }

    fn notice_covered<T: NativeCompositionTarget>(&self, native: &T) -> bool {
        let Some(installed) = &self.session_notice else {
            return false;
        };
        if !installed.notice.belongs_to(self.session_lock.as_ref())
            || (installed.notice.lock.is_some() && self.session_lock_coverage_on(native).is_none())
            || self.native_suspended
            || !native.frame_service_available()
            || native.frame_owner() != installed.owner
        {
            return false;
        }
        let mut expected = installed.targets.iter();
        for (output, _) in self.outputs.logical_viewports() {
            if native.output_recovering(output)
                || !native.composed_on_every_head(output)
                || !native.every_presented_head(output, |target, frame| {
                    expected.next() == Some(&target) && installed.notice.shown(target, frame)
                })
            {
                return false;
            }
        }
        expected.next().is_none()
    }
}
