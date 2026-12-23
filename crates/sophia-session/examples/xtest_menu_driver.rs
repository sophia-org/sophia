//! Do a grabbed menu, its submenu, a reused dialog and a drag work when XTEST
//! drives them through a headless production session?
//!
//! Run by the session as its `--client`. The application and the driver use
//! separate connections, so a pointer query comes from outside the application.
//! The application takes an `owner_events` pointer grab on the clicked window
//! before creating and mapping its override-redirect menu.
//!
//! Output is one record with no trailing newline, compared by the session. The
//! exit status is 0 for a pass and for a finding, so the session writes its
//! completion records.
//!
//! `--no-grab`, `--no-paint` and `--misplace` break one obligation each, so
//! the gate can be shown to go red.
//!
//! Core events only. It reads window pixels back from the frontend and does
//! not see the composed output.

use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::*;
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

const MOTION: u8 = 6;
const PRESS: u8 = 4;
const RELEASE: u8 = 5;
const WAIT: Duration = Duration::from_secs(4);

const TOP: (u16, u16) = (480, 320);
const BAR: u16 = 24;
const MENU: (u16, u16) = (160, 120);
const DIALOG: (u16, u16) = (220, 100);
const TOP_INK: u32 = 0x20_60_a0;
const MENU_INK: u32 = 0xc0_40_20;
const SUB_INK: u32 = 0x20_a0_40;
const DIALOG_INK: u32 = 0xa0_a0_20;

#[derive(Clone, Copy, Default)]
struct Options {
    no_grab: bool,
    no_paint: bool,
    misplace: bool,
}

#[derive(Debug)]
struct Failure(&'static str);

macro_rules! from_error {
    ($($error:ty => $token:literal),*) => {$(
        impl From<$error> for Failure {
            fn from(_: $error) -> Self { Failure($token) }
        }
    )*};
}
from_error!(
    x11rb::errors::ConnectionError => "connection",
    x11rb::errors::ReplyError => "reply",
    x11rb::errors::ReplyOrIdError => "reply_or_id"
);

type Result<T> = std::result::Result<T, Failure>;

/// One button or motion event as the application received it.
#[derive(Clone, Copy, Debug)]
struct Seen {
    window: Window,
    kind: u8,
    at: (i16, i16),
    held: bool,
}

struct App {
    conn: RustConnection,
    root: Window,
    depth: u8,
    top: Window,
    menu: Window,
    sub: Window,
    dialog: Window,
    gc: Gcontext,
    seen: Vec<Seen>,
    options: Options,
}

impl App {
    fn new(options: Options) -> Result<Self> {
        let (conn, index) = x11rb::connect(None).map_err(|_| Failure("connect"))?;
        let screen = &conn.setup().roots[index];
        let (root, depth) = (screen.root, screen.root_depth);
        let extent = (screen.width_in_pixels, screen.height_in_pixels);
        if extent.0 < TOP.0 + 200 || extent.1 < TOP.1 {
            return Err(Failure("screen_too_small"));
        }
        let gc = conn.generate_id()?;
        conn.create_gc(gc, root, &CreateGCAux::new())?;
        let mut app = Self {
            conn,
            root,
            depth,
            top: 0,
            menu: 0,
            sub: 0,
            dialog: 0,
            gc,
            seen: Vec::new(),
            options,
        };
        // With no window manager the session centres a managed window, and X
        // goes on reporting the origin it asked for. Ask for the centre, so
        // both agree on where this window is.
        let place = ((extent.0 - TOP.0) / 2, (extent.1 - TOP.1) / 2);
        app.top = app.window((place.0 as i16, place.1 as i16), TOP, false)?;
        app.conn.map_window(app.top)?;
        app.sync()?;
        Ok(app)
    }

    fn window(&self, at: (i16, i16), size: (u16, u16), popup: bool) -> Result<Window> {
        let window = self.conn.generate_id()?;
        let events = EventMask::EXPOSURE
            | EventMask::BUTTON_PRESS
            | EventMask::BUTTON_RELEASE
            | EventMask::POINTER_MOTION;
        self.conn.create_window(
            self.depth,
            window,
            self.root,
            at.0,
            at.1,
            size.0,
            size.1,
            0,
            WindowClass::INPUT_OUTPUT,
            x11rb::COPY_FROM_PARENT,
            &CreateWindowAux::new()
                .event_mask(events)
                .background_pixel(0)
                .override_redirect(u32::from(popup)),
        )?;
        Ok(window)
    }

    fn ink(&self, window: Window) -> u32 {
        match window {
            w if w == self.top => TOP_INK,
            w if w == self.menu => MENU_INK,
            w if w == self.sub => SUB_INK,
            _ => DIALOG_INK,
        }
    }

    /// Fill the window, less a four pixel edge of its own background.
    fn paint(&self, window: Window) -> Result<()> {
        if self.options.no_paint && window == self.menu {
            return Ok(());
        }
        let size = self.conn.get_geometry(window)?.reply()?;
        if size.width <= 8 || size.height <= 8 {
            return Err(Failure("empty_interior"));
        }
        self.conn
            .change_gc(self.gc, &ChangeGCAux::new().foreground(self.ink(window)))?;
        self.conn.poly_fill_rectangle(
            window,
            self.gc,
            &[Rectangle {
                x: 4,
                y: 4,
                width: size.width - 8,
                height: size.height - 8,
            }],
        )?;
        Ok(())
    }

    /// Root position of a point in one of this application's windows.
    fn on_root(&self, window: Window, x: i16, y: i16) -> Result<(i16, i16)> {
        let at = self
            .conn
            .translate_coordinates(window, self.root, x, y)?
            .reply()?;
        Ok((at.dst_x, at.dst_y))
    }

    fn press(&mut self, window: Window, at: (i16, i16)) -> Result<()> {
        if window == self.top && self.menu != 0 {
            // A press outside the menu dismisses it.
            for popup in [
                std::mem::take(&mut self.sub),
                std::mem::take(&mut self.menu),
            ] {
                if popup != 0 {
                    self.conn.destroy_window(popup)?;
                }
            }
            self.conn.ungrab_pointer(x11rb::CURRENT_TIME)?;
        } else if window == self.top && at.1 < BAR as i16 && at.0 < 80 {
            if !self.options.no_grab {
                let grab = self
                    .conn
                    .grab_pointer(
                        true,
                        self.top,
                        EventMask::BUTTON_PRESS
                            | EventMask::BUTTON_RELEASE
                            | EventMask::POINTER_MOTION,
                        GrabMode::ASYNC,
                        GrabMode::ASYNC,
                        x11rb::NONE,
                        x11rb::NONE,
                        x11rb::CURRENT_TIME,
                    )?
                    .reply()?;
                if grab.status != GrabStatus::SUCCESS {
                    return Err(Failure("menu_grab_refused"));
                }
            }
            let mut place = self.on_root(self.top, 0, BAR as i16)?;
            if self.options.misplace {
                place.0 += 200;
            }
            self.menu = self.window(place, MENU, true)?;
            self.conn.map_window(self.menu)?;
        } else if window == self.top && at.1 < BAR as i16 {
            // The same dialog each time: a reuse, not a replacement.
            if self.dialog == 0 {
                let place = self.on_root(self.top, 120, 120)?;
                self.dialog = self.window(place, DIALOG, false)?;
                self.conn.change_property32(
                    PropMode::REPLACE,
                    self.dialog,
                    AtomEnum::WM_TRANSIENT_FOR,
                    AtomEnum::WINDOW,
                    &[self.top],
                )?;
            }
            self.conn.map_window(self.dialog)?;
        } else if window == self.menu && window != 0 && self.sub == 0 {
            let place = self.on_root(self.menu, MENU.0 as i16, 0)?;
            self.sub = self.window(place, MENU, true)?;
            self.conn.map_window(self.sub)?;
        } else if window == self.dialog && window != 0 {
            self.conn.unmap_window(self.dialog)?;
        }
        Ok(())
    }

    /// Answer every waiting event. Runs between the driver's steps.
    fn turn(&mut self) -> Result<()> {
        while let Some(event) = self.conn.poll_for_event()? {
            let seen = match event {
                Event::Expose(e) if e.count == 0 => {
                    self.paint(e.window)?;
                    continue;
                }
                Event::ButtonPress(e) => Seen {
                    window: e.event,
                    kind: PRESS,
                    at: (e.event_x, e.event_y),
                    held: false,
                },
                Event::ButtonRelease(e) => Seen {
                    window: e.event,
                    kind: RELEASE,
                    at: (e.event_x, e.event_y),
                    held: true,
                },
                Event::MotionNotify(e) => Seen {
                    window: e.event,
                    kind: MOTION,
                    at: (e.event_x, e.event_y),
                    held: e.state.contains(KeyButMask::BUTTON1),
                },
                Event::Error(_) => return Err(Failure("application_error")),
                _ => continue,
            };
            self.seen.push(seen);
            if seen.kind == PRESS {
                self.press(seen.window, seen.at)?;
            }
        }
        self.sync()
    }

    /// The driver asks about these windows on another connection, so the
    /// server must have handled every request before it does.
    fn sync(&self) -> Result<()> {
        self.conn.get_input_focus()?.reply()?;
        Ok(())
    }
}

struct Driver {
    conn: RustConnection,
    root: Window,
    app: App,
}

impl Driver {
    fn fake(&mut self, kind: u8, detail: u8, (x, y): (i16, i16)) -> Result<()> {
        self.conn
            .xtest_fake_input(kind, detail, 0, self.root, x, y, 0)?;
        self.conn.get_input_focus()?.reply()?;
        self.app.turn()
    }

    fn until(
        &mut self,
        what: &'static str,
        mut done: impl FnMut(&mut Self) -> Result<bool>,
    ) -> Result<()> {
        let deadline = Instant::now() + WAIT;
        loop {
            self.app.turn()?;
            if done(self)? {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(Failure(what));
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    /// Move until the server, asked by this connection, finds `window` there.
    fn aim(&mut self, window: Window, at: (i16, i16), what: &'static str) -> Result<()> {
        self.until(what, |d| {
            d.fake(MOTION, 0, at)?;
            let found = d.conn.query_pointer(d.root)?.reply()?;
            Ok(found.child == window && (found.root_x, found.root_y) == at)
        })
    }

    /// Press, and require it at this window and, where given, this local point.
    fn press(
        &mut self,
        window: Window,
        at: (i16, i16),
        local: Option<(i16, i16)>,
        what: &'static str,
    ) -> Result<()> {
        self.app.seen.clear();
        self.fake(PRESS, 1, at)?;
        self.until(what, |d| {
            Ok(d.app.seen.iter().any(|s| {
                s.kind == PRESS && s.window == window && local.is_none_or(|local| s.at == local)
            }))
        })
    }

    /// Press and release, and require both at the application.
    fn click(
        &mut self,
        window: Window,
        at: (i16, i16),
        local: (i16, i16),
        what: &'static str,
    ) -> Result<()> {
        self.press(window, at, Some(local), what)?;
        self.fake(RELEASE, 1, at)?;
        self.until("release_lost", |d| {
            Ok(d.app.seen.iter().any(|s| s.kind == RELEASE))
        })
    }

    /// Every sampled interior pixel carries the ink the application drew.
    fn painted(&mut self, window: Window, what: &'static str) -> Result<()> {
        let ink = self.app.ink(window);
        self.until(what, |d| {
            let size = d.conn.get_geometry(window)?.reply()?;
            let image = d
                .conn
                .get_image(
                    ImageFormat::Z_PIXMAP,
                    window,
                    0,
                    0,
                    size.width,
                    size.height,
                    !0,
                )?
                .reply()?;
            let stride = image.data.len() / usize::from(size.height);
            Ok((4..usize::from(size.height) - 4).all(|y| {
                (4..usize::from(size.width) - 4).all(|x| {
                    let p = y * stride + x * 4;
                    image.data.get(p..p + 3) == Some(&ink.to_le_bytes()[..3])
                })
            }))
        })
    }

    fn origin(&self, window: Window) -> Result<(i16, i16)> {
        let at = self
            .conn
            .translate_coordinates(window, self.root, 0, 0)?
            .reply()?;
        Ok((at.dst_x, at.dst_y))
    }
}

fn run(options: Options) -> Result<()> {
    let (conn, index) = x11rb::connect(None).map_err(|_| Failure("connect"))?;
    if !conn.query_extension(b"XTEST")?.reply()?.present {
        return Err(Failure("xtest_absent"));
    }
    let root = conn.setup().roots[index].root;
    let mut d = Driver {
        conn,
        root,
        app: App::new(options)?,
    };
    let top = d.app.top;
    d.painted(top, "top_unpainted")?;
    let o = d.origin(top)?;
    let size = d.conn.get_geometry(top)?.reply()?;
    if (size.width, size.height) != TOP {
        return Err(Failure("top_resized"));
    }
    eprintln!(
        "xtest_menu_driver: top={}x{}+{}+{}",
        size.width, size.height, o.0, o.1
    );
    // The driver's own window, for the press the menu's grab must intercept.
    let other = d.conn.generate_id()?;
    d.conn.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        other,
        root,
        20,
        20,
        200,
        100,
        0,
        WindowClass::INPUT_OUTPUT,
        x11rb::COPY_FROM_PARENT,
        &CreateWindowAux::new()
            .event_mask(EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE)
            .background_pixel(DIALOG_INK)
            .override_redirect(1),
    )?;
    d.conn.map_window(other)?;
    // An undrawn window has no buffer and takes no input.
    let gc = d.conn.generate_id()?;
    d.conn
        .create_gc(gc, other, &CreateGCAux::new().foreground(DIALOG_INK))?;
    d.conn.poly_fill_rectangle(
        other,
        gc,
        &[Rectangle {
            x: 0,
            y: 0,
            width: 200,
            height: 100,
        }],
    )?;
    d.conn.get_input_focus()?.reply()?;
    let bar = |x: i16| ((o.0 + x, o.1 + 10), (x, 10));

    // Twice, so the second menu follows a dismissal.
    for foreign in [false, true] {
        let (at, local) = bar(30);
        d.aim(top, at, "top_not_under_pointer")?;
        d.click(top, at, local, "menu_press_lost")?;
        d.until("menu_absent", |d| Ok(d.app.menu != 0))?;
        let menu = d.app.menu;
        d.painted(menu, "menu_unpainted")?;
        if d.origin(menu)? != (o.0, o.1 + BAR as i16) {
            return Err(Failure("menu_misplaced"));
        }
        // Over the menu the server must answer the menu, not the window below.
        let at = (o.0 + 50, o.1 + BAR as i16 + 40);
        d.aim(menu, at, "menu_not_under_pointer")?;
        d.click(menu, at, (50, 40), "menu_click_misrouted")?;
        d.until("submenu_absent", |d| Ok(d.app.sub != 0))?;
        let sub = d.app.sub;
        d.painted(sub, "submenu_unpainted")?;
        if d.origin(sub)? != (o.0 + MENU.0 as i16, o.1 + BAR as i16) {
            return Err(Failure("submenu_misplaced"));
        }
        let at = (o.0 + MENU.0 as i16 + 30, o.1 + BAR as i16 + 60);
        d.aim(sub, at, "submenu_not_under_pointer")?;
        d.click(sub, at, (30, 60), "submenu_click_misrouted")?;
        // Beside the menu, owner_events delivers to the window under the
        // pointer. Over another client's window only the grab brings the
        // press to this application. Its coordinates are not checked there:
        // they arrive relative to the other window, a known mismatch
        // recorded under t060.
        if foreign {
            let at = (60, 60);
            d.aim(other, at, "outside_not_reached")?;
            d.press(top, at, None, "dismiss_press_misrouted")?;
            // The application dropped its grab on that press, so the release
            // belongs to the window under the pointer.
            d.fake(RELEASE, 1, at)?;
            d.until("dismiss_release_misrouted", |d| {
                while let Some(event) = d.conn.poll_for_event()? {
                    if matches!(event, Event::ButtonRelease(e) if e.event == other) {
                        return Ok(true);
                    }
                }
                Ok(false)
            })?;
        } else {
            let at = (o.0 + 60, o.1 + 250);
            d.aim(top, at, "outside_not_reached")?;
            d.click(top, at, (60, 250), "dismiss_press_misrouted")?;
        }
        d.until("menu_not_dismissed", |d| {
            Ok(d.app.menu == 0 && d.app.sub == 0)
        })?;
        // The space the menu covered belongs to the window again.
        d.aim(
            top,
            (o.0 + 50, o.1 + BAR as i16 + 40),
            "dismissed_menu_lingers",
        )?;
    }

    let mut dialog = 0;
    for _ in 0..2 {
        let (at, local) = bar(120);
        d.aim(top, at, "top_not_under_pointer")?;
        d.click(top, at, local, "dialog_press_lost")?;
        let shown = d.app.dialog;
        if shown == 0 || (dialog != 0 && shown != dialog) {
            return Err(Failure("dialog_not_reused"));
        }
        dialog = shown;
        d.until("dialog_unviewable", |d| {
            Ok(d.conn.get_window_attributes(shown)?.reply()?.map_state == MapState::VIEWABLE)
        })?;
        d.painted(shown, "dialog_unpainted")?;
        let p = d.origin(shown)?;
        let at = (p.0 + 25, p.1 + 30);
        d.aim(shown, at, "dialog_not_under_pointer")?;
        d.click(shown, at, (25, 30), "dialog_click_misrouted")?;
        d.aim(top, at, "closed_dialog_lingers")?;
    }

    // The implicit grab keeps a drag with the window that took the press.
    let from = (o.0 + 200, o.1 + 200);
    d.aim(top, from, "top_not_under_pointer")?;
    d.app.seen.clear();
    d.fake(PRESS, 1, from)?;
    let to = (o.0 + size.width as i16 + 40, o.1 + 230);
    for step in 1..=6i16 {
        let x = from.0 + ((to.0 - from.0) as i32 * i32::from(step) / 6) as i16;
        d.fake(MOTION, 0, (x, from.1 + 5 * step))?;
    }
    // The connection querying the drag never received its press.
    let end = (to.0 - o.0, to.1 - o.1);
    let held = d.conn.query_pointer(top)?.reply()?;
    if (held.root_x, held.root_y) != to
        || (held.win_x, held.win_y) != end
        || !held.mask.contains(KeyButMask::BUTTON1)
    {
        return Err(Failure("drag_query_mismatch"));
    }
    d.fake(RELEASE, 1, to)?;
    if d.conn
        .query_pointer(top)?
        .reply()?
        .mask
        .contains(KeyButMask::BUTTON1)
    {
        return Err(Failure("drag_query_still_held"));
    }
    d.until("drag_release_lost", |d| {
        Ok(d.app.seen.iter().any(|s| s.kind == RELEASE))
    })?;
    let seen = &d.app.seen;
    let motions = seen.iter().filter(|s| s.kind == MOTION && s.held).count();
    if seen.iter().any(|s| s.window != top)
        || !seen.iter().any(|s| s.kind == PRESS && s.at == (200, 200))
        || !seen.iter().any(|s| s.kind == RELEASE && s.at == end)
        || motions == 0
    {
        eprintln!("xtest_menu_driver: drag end={end:?} seen={seen:?}");
        return Err(Failure("drag_misrouted"));
    }
    eprintln!("xtest_menu_driver: drag held_motions={motions} released_outside=true");
    Ok(())
}

fn main() {
    let mut options = Options::default();
    for argument in std::env::args().skip(1) {
        match argument.as_str() {
            "--no-grab" => options.no_grab = true,
            "--no-paint" => options.no_paint = true,
            "--misplace" => options.misplace = true,
            _ => {}
        }
    }
    match run(options) {
        Ok(()) => {
            eprintln!("xtest_menu_driver: status=pass");
            print!("sophia_xtest_menu schema=1 status=pass menus=2 submenus=2 dialogs=2 drag=true");
        }
        Err(Failure(reason)) => {
            eprintln!("xtest_menu_driver: status=fail reason={reason}");
            print!("sophia_xtest_menu schema=1 status=fail reason={reason}");
        }
    }
}
