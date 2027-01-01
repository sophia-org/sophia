#![cfg(test)]

use super::*;
use sophia_config::{Rgb8, WallpaperMode};
use sophia_protocol::Size;
use sophia_wake::Wake;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

const BASE: Selection = Selection {
    profile: 1,
    owner: 1,
    transition: 0,
    publication: 1,
};
const A: HeadlessOutput = HeadlessOutput {
    id: OutputId::from_raw(1),
    size: Size {
        width: 64,
        height: 32,
    },
    scale: 1,
};
const B: HeadlessOutput = HeadlessOutput {
    id: OutputId::from_raw(2),
    size: Size {
        width: 32,
        height: 32,
    },
    scale: 1,
};

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "static-bg-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn setting(&self, output: HeadlessOutput, red: u8) -> DesktopWallpaper {
        let Size { width, height } = output.size;
        let path = self.0.join(format!("{}.ppm", output.id.raw()));
        let mut bytes = format!("P6\n{width} {height}\n255\n").into_bytes();
        bytes.extend_from_slice(&[red, 4, 5].repeat((width * height) as usize));
        fs::write(&path, bytes).unwrap();
        DesktopWallpaper {
            connector: None,
            color: Rgb8 {
                red: 3,
                green: 2,
                blue: 1,
            },
            image: Some(path),
            mode: WallpaperMode::Exact,
        }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn drain(owner: &mut Backgrounds, runtime: &mut LiveProductionVisualRuntime, wake: &Wake) {
    let limit = Instant::now() + Duration::from_secs(5);
    loop {
        wake.clear().unwrap();
        owner.poll(runtime, || wake.notifier());
        if owner.reading.is_none() {
            break;
        }
        assert!(wake.wait(Some(limit)).unwrap());
    }
}

#[test]
fn output_settings_prefer_qualified_then_plain_then_default() {
    let default = DesktopWallpaper {
        connector: None,
        color: Rgb8 {
            red: 0,
            green: 0,
            blue: 0,
        },
        image: None,
        mode: WallpaperMode::Exact,
    };
    let bare = DesktopWallpaper {
        connector: Some("DP-2".into()),
        ..default.clone()
    };
    let qualified = DesktopWallpaper {
        connector: Some("pci-1/DP-2".into()),
        ..default.clone()
    };
    let settings = [default.clone(), bare.clone(), qualified.clone()];
    // Feed the single stored key, as the native head table does.
    assert_eq!(choose(&settings, Some("pci-1/DP-2")), Some(&qualified));
    assert_eq!(choose(&settings, Some("pci-2/DP-2")), Some(&bare));
    assert_eq!(choose(&settings, Some("DP-2")), Some(&bare));
    assert_eq!(choose(&settings, Some("pci-2/DP-3")), Some(&default));
    assert_eq!(choose(&settings, None), Some(&default));
    assert_eq!(choose(&settings[1..], None), None);
}

#[test]
fn two_outputs_load_in_order_and_the_final_install_alone_wakes_an_idle_desktop() {
    let mut runtime = LiveProductionVisualRuntime::new(&[A, B], None).unwrap();
    let mut owner = Backgrounds::new();
    let folder = Folder::new();
    let left = folder.setting(A, 22);
    let right = folder.setting(B, 33);
    let wake = Wake::new().unwrap();
    owner.reconcile(&mut runtime, BASE, &[B, A], |id| {
        Some(if id == A.id { &left } else { &right })
    });
    assert_eq!(owner.budget.used(), 8);
    owner.poll(&mut runtime, || wake.notifier());
    assert_eq!(owner.reading.as_ref().unwrap().target.output(), A);
    assert!(owner.outputs[&B.id].pending);
    assert_eq!(owner.outputs[&A.id].visible().bytes(), &[1, 2, 3, 255]);
    drain(&mut owner, &mut runtime, &wake);
    assert!(
        wake.wait(Some(Instant::now() + Duration::from_millis(100)))
            .unwrap()
    );
    for (output, red) in [(A, 22), (B, 33)] {
        let active = owner.outputs[&output.id].visible();
        assert_eq!(active.size(), output.size);
        assert!(
            active
                .bytes()
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| *p == [5, 4, red, 255])
        );
    }
    assert_eq!(owner.budget.used(), 8 + 4 * (64 * 32 + 32 * 32));
    let revision = owner.revision;
    wake.clear().unwrap();
    for _ in 0..100 {
        owner.poll(&mut runtime, || panic!("idle wake"));
    }
    assert_eq!(revision, owner.revision);
    owner.reconcile(
        &mut runtime,
        Selection { profile: 2, ..BASE },
        &[A, B],
        |_| None,
    );
    assert!(owner.outputs.is_empty());
    assert_eq!(owner.budget.used(), 0);
}

#[test]
fn failed_reread_keeps_good_pixels_and_a_different_profile_setting_uses_its_fill() {
    let mut runtime = LiveProductionVisualRuntime::new(&[A], None).unwrap();
    let mut owner = Backgrounds::new();
    let folder = Folder::new();
    let mut setting = folder.setting(A, 41);
    let wake = Wake::new().unwrap();
    owner.reconcile(&mut runtime, BASE, &[A], |_| Some(&setting));
    drain(&mut owner, &mut runtime, &wake);
    let original = owner.outputs[&A.id].visible().pixel_version();
    fs::remove_file(setting.image.as_ref().unwrap()).unwrap();
    let reload = Selection { profile: 2, ..BASE };
    owner.reconcile(&mut runtime, reload, &[A], |_| Some(&setting));
    assert!(!owner.outputs[&A.id].pending);
    owner.reload(DesktopProfileReloadOutcome::Unchanged);
    owner.reconcile(&mut runtime, reload, &[A], |_| Some(&setting));
    assert!(owner.outputs[&A.id].pending);
    drain(&mut owner, &mut runtime, &wake);
    assert_eq!(owner.outputs[&A.id].visible().pixel_version(), original);
    setting.image = Some(folder.0.join("absent.ppm"));
    owner.reconcile(&mut runtime, reload, &[A], |_| Some(&setting));
    drain(&mut owner, &mut runtime, &wake);
    assert_eq!(owner.outputs[&A.id].visible().bytes(), &[1, 2, 3, 255]);
    assert_eq!(owner.budget.used(), 4);
}

#[test]
fn a_late_read_cannot_install_after_removal_and_return() {
    let mut runtime = LiveProductionVisualRuntime::new(&[A], None).unwrap();
    let mut owner = Backgrounds::new();
    let folder = Folder::new();
    let left = folder.setting(A, 11);
    let wake = Wake::new().unwrap();
    owner.reconcile(&mut runtime, BASE, &[A], |_| Some(&left));
    owner.poll(&mut runtime, || wake.notifier());
    let old = owner.reading.as_ref().unwrap().revision;
    owner.reconcile(&mut runtime, BASE, &[A], |_| None);
    let mut returned = LiveProductionVisualRuntime::new(&[A], None).unwrap();
    let solid = DesktopWallpaper {
        image: None,
        ..left
    };
    owner.reconcile(&mut returned, BASE, &[A], |_| Some(&solid));
    assert_ne!(owner.outputs[&A.id].revision, old);
    drain(&mut owner, &mut returned, &wake);
    assert_eq!(owner.outputs[&A.id].visible().bytes(), &[1, 2, 3, 255]);
    assert_eq!(owner.files.used(), 0);
}

#[test]
fn a_third_generation_waits_for_retirement_then_loads_the_latest_file() {
    let mut runtime = LiveProductionVisualRuntime::new(&[A], None).unwrap();
    let mut owner = Backgrounds::new();
    let folder = Folder::new();
    let setting = folder.setting(A, 11);
    let wake = Wake::new().unwrap();
    owner.reconcile(&mut runtime, BASE, &[A], |_| Some(&setting));
    drain(&mut owner, &mut runtime, &wake);
    let retained = owner.outputs[&A.id].visible().clone();
    for red in [12, 13, 14] {
        folder.setting(A, red);
        owner.reload(DesktopProfileReloadOutcome::Unchanged);
        owner.reconcile(&mut runtime, BASE, &[A], |_| Some(&setting));
        drain(&mut owner, &mut runtime, &wake);
        assert_eq!(owner.outputs[&A.id].pending, red != 12);
        assert_eq!(owner.outputs[&A.id].visible().bytes()[2], 12);
    }
    wake.clear().unwrap();
    drop(retained);
    assert!(
        wake.wait(Some(Instant::now() + Duration::from_millis(100)))
            .unwrap()
    );
    drain(&mut owner, &mut runtime, &wake);
    assert_eq!(owner.outputs[&A.id].visible().bytes()[2], 14);
    assert_eq!(owner.files.used(), 64 * 32 * 4);
}

#[test]
fn a_4k_reload_shows_the_fill_until_the_previous_scanout_releases_its_image() {
    use std::io::Write;
    let output = HeadlessOutput {
        size: Size {
            width: 3840,
            height: 2160,
        },
        ..A
    };
    let mut runtime = LiveProductionVisualRuntime::new(&[output], None).unwrap();
    let mut owner = Backgrounds::new();
    let folder = Folder::new();
    let path = folder.0.join("large.ppm");
    let mut file = fs::File::create(&path).unwrap();
    let header = b"P6\n3840 2160\n255\n";
    file.write_all(header).unwrap();
    file.set_len(header.len() as u64 + 3840 * 2160 * 3).unwrap();
    drop(file);
    let setting = DesktopWallpaper {
        connector: None,
        color: Rgb8 {
            red: 1,
            green: 2,
            blue: 3,
        },
        image: Some(path),
        mode: WallpaperMode::Exact,
    };
    let wake = Wake::new().unwrap();
    owner.reconcile(&mut runtime, BASE, &[output], |_| Some(&setting));
    drain(&mut owner, &mut runtime, &wake);
    let old = owner.outputs[&A.id].installed.clone().unwrap();
    assert_eq!(owner.files.used(), 33_177_600);
    owner.reload(DesktopProfileReloadOutcome::Unchanged);
    owner.reconcile(&mut runtime, BASE, &[output], |_| Some(&setting));
    drain(&mut owner, &mut runtime, &wake);
    assert!(owner.outputs[&A.id].pending);
    assert_eq!(owner.outputs[&A.id].visible().bytes(), &[3, 2, 1, 255]);
    assert_eq!(owner.budget.used(), 33_177_604);
    owner.poll(&mut runtime, || wake.notifier());
    assert!(owner.reading.is_none());
    wake.clear().unwrap();
    drop(old);
    assert!(
        wake.wait(Some(Instant::now() + Duration::from_millis(100)))
            .unwrap()
    );
    drain(&mut owner, &mut runtime, &wake);
    assert!(!owner.outputs[&A.id].pending);
    assert_eq!(owner.outputs[&A.id].visible().size(), output.size);
    assert_eq!(owner.budget.used(), 33_177_604);
}

#[test]
fn a_completed_read_cannot_replace_a_lock_cover() {
    use sophia_engine::{SessionLockCover, SessionLockEpoch};
    let mut runtime = LiveProductionVisualRuntime::new(&[A], None).unwrap();
    let mut owner = Backgrounds::new();
    let folder = Folder::new();
    let setting = folder.setting(A, 17);
    let wake = Wake::new().unwrap();
    owner.reconcile(&mut runtime, BASE, &[A], |_| Some(&setting));
    owner.poll(&mut runtime, || wake.notifier());
    let scene = sophia_backend_live::LiveProductionCpuScene::new(A.size);
    let cover = SessionLockCover::fill(
        SessionLockEpoch::FIRST,
        CompositorRgb8 {
            red: 7,
            green: 8,
            blue: 9,
        },
    );
    runtime
        .set_session_lock(Some(cover.clone()), &scene, None)
        .unwrap();
    drain(&mut owner, &mut runtime, &wake);
    assert_eq!(runtime.session_lock(), Some(cover));
    assert!(owner.outputs[&A.id].installed.is_some());
    runtime.set_session_lock(None, &scene, None).unwrap();
    assert_eq!(owner.outputs[&A.id].visible().bytes()[2], 17);
}

#[test]
fn an_image_too_large_for_an_empty_account_stops_at_its_color() {
    let output = HeadlessOutput {
        size: Size {
            width: 5120,
            height: 2880,
        },
        ..A
    };
    let mut runtime = LiveProductionVisualRuntime::new(&[output], None).unwrap();
    let mut owner = Backgrounds::new();
    let setting = DesktopWallpaper {
        connector: None,
        color: Rgb8 {
            red: 8,
            green: 9,
            blue: 10,
        },
        image: Some("/never-opened.ppm".into()),
        mode: WallpaperMode::Exact,
    };
    let wake = Wake::new().unwrap();
    owner.reconcile(&mut runtime, BASE, &[output], |_| Some(&setting));
    owner.poll(&mut runtime, || wake.notifier());
    assert!(!owner.outputs[&A.id].pending);
    assert!(owner.reading.is_none());
    assert_eq!(owner.budget.used(), 4);
    assert_eq!(owner.outputs[&A.id].visible().bytes(), &[10, 9, 8, 255]);
}

#[test]
fn accepted_reloads_reread_a_replaced_file_even_with_another_profile_edit() {
    use DesktopProfileReloadOutcome::{Applied, Declined, Deferred, RestartRequired, Unchanged};
    let mut runtime = LiveProductionVisualRuntime::new(&[A], None).unwrap();
    let mut owner = Backgrounds::new();
    let folder = Folder::new();
    let setting = folder.setting(A, 17);
    let wake = Wake::new().unwrap();
    owner.reconcile(&mut runtime, BASE, &[A], |_| Some(&setting));
    drain(&mut owner, &mut runtime, &wake);
    let mut state = BASE;
    for (outcome, red) in [
        (Declined, 18),
        (Deferred, 19),
        (Applied, 20),
        (RestartRequired, 21),
        (Unchanged, 22),
    ] {
        folder.setting(A, red);
        owner.reload(outcome);
        if outcome == Applied {
            state.profile += 1;
        }
        if owner.selection != Some(state) {
            owner.reconcile(&mut runtime, state, &[A], |_| Some(&setting));
        }
        drain(&mut owner, &mut runtime, &wake);
        let wanted = if matches!(outcome, Declined | Deferred) {
            17
        } else {
            red
        };
        assert_eq!(
            owner.outputs[&A.id].visible().bytes()[2],
            wanted,
            "{outcome:?}"
        );
    }
}

#[test]
fn a_neighbor_returning_its_image_budget_makes_a_previously_refused_image_fit() {
    use std::io::Write;
    let large = HeadlessOutput {
        size: Size {
            width: 3840,
            height: 2160,
        },
        ..A
    };
    let small = HeadlessOutput {
        size: Size {
            width: 2560,
            height: 1440,
        },
        ..B
    };
    let outputs = [large, small];
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let mut owner = Backgrounds::new();
    let folder = Folder::new();
    let file_for = |output: HeadlessOutput| {
        let path = folder.0.join(format!("{}.ppm", output.id.raw()));
        let Size { width, height } = output.size;
        let mut f = fs::File::create(&path).unwrap();
        let header = format!("P6\n{width} {height}\n255\n");
        f.write_all(header.as_bytes()).unwrap();
        f.set_len(header.len() as u64 + (width * height * 3) as u64)
            .unwrap();
        DesktopWallpaper {
            connector: None,
            color: Rgb8 {
                red: 1,
                green: 2,
                blue: 3,
            },
            image: Some(path),
            mode: WallpaperMode::Exact,
        }
    };
    let mut first = file_for(large);
    let second = file_for(small);
    let wake = Wake::new().unwrap();
    owner.reconcile(&mut runtime, BASE, &outputs, |id| {
        Some(if id == A.id { &first } else { &second })
    });
    drain(&mut owner, &mut runtime, &wake);
    assert!(owner.outputs[&A.id].installed.is_some());
    assert!(owner.outputs[&B.id].installed.is_none());
    assert!(!owner.outputs[&B.id].pending);
    first.image = None;
    owner.reconcile(
        &mut runtime,
        Selection { profile: 2, ..BASE },
        &outputs,
        |id| Some(if id == A.id { &first } else { &second }),
    );
    drain(&mut owner, &mut runtime, &wake);
    assert_eq!(owner.outputs[&B.id].visible().size(), small.size);
    assert_eq!(owner.files.used(), 14_745_600);
}

#[test]
fn a_bare_connector_rule_applies_to_a_gpu_qualified_native_head() {
    let default = DesktopWallpaper {
        connector: None,
        color: Rgb8 {
            red: 1,
            green: 2,
            blue: 3,
        },
        image: None,
        mode: WallpaperMode::Exact,
    };
    let mut runtime = LiveProductionVisualRuntime::new(&[A], None).unwrap();
    let mut owner = Backgrounds::new();
    let folder = Folder::new();
    let wake = Wake::new().unwrap();
    let mut bare = folder.setting(A, 92);
    bare.connector = Some("Virtual-1".into());
    let settings = [default, bare];
    owner.reconcile(&mut runtime, BASE, &[A], |_| {
        choose(&settings, Some("pci-0000:00:02.0/Virtual-1"))
    });
    drain(&mut owner, &mut runtime, &wake);
    assert_eq!(owner.outputs[&A.id].visible().size(), A.size);
    assert_eq!(owner.outputs[&A.id].visible().bytes()[2], 92);
}
