//! Which accepted image of an application's window is used next, and which
//! goes back unused. Both are decided here, in one order, on the thread that
//! owns Engine. Nothing here waits for the renderer or the display.
use sophia_protocol::{Rect, SurfaceId};
use sophia_runtime::{EngineInstance, WindowImageId, WindowImageRef};
use std::collections::{BTreeMap, VecDeque};

pub struct WindowImageQueue {
    engine: EngineInstance,
    windows: BTreeMap<SurfaceId, Window>,
}

#[derive(Default)]
struct Window {
    waiting: VecDeque<WindowImageRef>,
    current: Option<Current>,
    /// The last frame taken in.
    last: u64,
    grant_ended: bool,
}

struct Current {
    image: WindowImageRef,
    full_damage: bool,
    shown: bool,
}

#[derive(Debug)]
pub struct UsedWindowImage {
    pub image: WindowImageRef,
    /// What changed since the image shown before. None: the whole window.
    pub damage: Option<Rect>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShownWindowImage {
    pub image: WindowImageId,
    pub full_damage: bool,
}

/// What came first, the use or the withdrawal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowImageWithdrawal {
    /// The image waited and is gone. Its reference has ended.
    Withdrawn,
    /// It was used, and may have been shown.
    Used,
    /// This Engine has no such image. Nothing was withdrawn.
    Unknown,
}

impl WindowImageQueue {
    pub fn new(engine: EngineInstance) -> Self {
        Self {
            engine,
            windows: BTreeMap::new(),
        }
    }

    pub fn engine(&self) -> EngineInstance {
        self.engine
    }

    pub fn open(&mut self, window: SurfaceId) {
        self.windows.entry(window).or_default();
    }

    /// Takes an image in behind those that wait. It comes back if it is for
    /// another Engine, if its window is not open or lost its image grant, or
    /// if its frame is not later than the last one.
    pub fn accept(&mut self, image: WindowImageRef) -> Result<(), WindowImageRef> {
        let id = image.id();
        match self.windows.get_mut(&id.window) {
            Some(window)
                if id.engine == self.engine && !window.grant_ended && id.frame > window.last =>
            {
                window.last = id.frame;
                window.waiting.push_back(image);
                Ok(())
            }
            _ => Err(image),
        }
    }

    /// Uses the oldest waiting image, which cannot be withdrawn after that.
    /// `may_be_shown` is asked of the window now, not when the image came.
    /// None if it may not, if none waits, or if the one used before was not
    /// shown yet.
    pub fn use_next(&mut self, window: SurfaceId, may_be_shown: bool) -> Option<UsedWindowImage> {
        let window = self.windows.get_mut(&window)?;
        if !may_be_shown
            || window
                .current
                .as_ref()
                .is_some_and(|current| !current.shown)
        {
            return None;
        }
        let image = window.waiting.pop_front()?;
        // Damage counts from the image on screen. When it is told from another
        // one, that one was withdrawn or shown by an earlier Engine.
        let follows = window.current.as_ref().is_some_and(|current| {
            image.damage().since == Some(current.image.id().frame)
                && image.layout().size == current.image.layout().size
        });
        window.current = Some(Current {
            image: image.clone(),
            full_damage: !follows,
            shown: false,
        });
        let damage = follows.then_some(image.damage().rect);
        Some(UsedWindowImage { image, damage })
    }

    /// The image that the window's frames contain until the next use.
    pub fn current(&self, window: SurfaceId) -> Option<&WindowImageRef> {
        self.windows
            .get(&window)?
            .current
            .as_ref()
            .map(|current| &current.image)
    }

    pub fn withdraw(&mut self, image: WindowImageId) -> WindowImageWithdrawal {
        let Some(window) = self.windows.get_mut(&image.window) else {
            return WindowImageWithdrawal::Unknown;
        };
        if let Some(at) = window.waiting.iter().position(|held| held.id() == image) {
            window.waiting.remove(at);
            return WindowImageWithdrawal::Withdrawn;
        }
        match &window.current {
            Some(current) if current.image.id() == image => WindowImageWithdrawal::Used,
            _ => WindowImageWithdrawal::Unknown,
        }
    }

    /// A frame with this image is on screen. Some once for each used image.
    pub fn shown(&mut self, image: WindowImageId) -> Option<ShownWindowImage> {
        let current = self.windows.get_mut(&image.window)?.current.as_mut()?;
        if current.shown || current.image.id() != image {
            return None;
        }
        current.shown = true;
        Some(ShownWindowImage {
            image,
            full_damage: current.full_damage,
        })
    }

    /// The window's image grant or channel ended. Its waiting images go, in
    /// order, and it takes no more. One that was used stays.
    pub fn end_grant(&mut self, window: SurfaceId) -> Vec<WindowImageId> {
        let Some(window) = self.windows.get_mut(&window) else {
            return Vec::new();
        };
        window.grant_ended = true;
        window.waiting.drain(..).map(|image| image.id()).collect()
    }

    /// The window closed or its application was revoked. Frames that still
    /// read an image keep their own clones of it.
    pub fn close(&mut self, window: SurfaceId) {
        self.windows.remove(&window);
    }
}
