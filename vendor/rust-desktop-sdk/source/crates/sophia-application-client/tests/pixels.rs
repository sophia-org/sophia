#![cfg(target_has_atomic = "64")]
use sophia_application_client::pixels::{
    Configure, Error, Grant, Producer, Receipt, Request, Settings, SlotView,
};
use sophia_shell_protocol::pixel_ring::{OutcomeResult, PresentedResult};
use std::sync::atomic::{AtomicU64, Ordering};

fn row(name: &str) -> Vec<u8> {
    let (_, hex) = include_str!("first-frame.tsv")
        .lines()
        .filter_map(|s| s.split_once('\t'))
        .find(|(n, _)| *n == name)
        .unwrap();
    unhex(hex)
}

fn unhex(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0);
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn changed(name: &str, i: usize) -> Vec<u8> {
    let mut bytes = row(name);
    bytes[i] ^= 1;
    bytes
}

const CONFIG: Configure = Configure {
    window: 0xa1,
    serial: 11,
    width: 540,
    height: 352,
    scale: 180,
};
const BYTES: usize = 810 * 528 * 4;
const STRIDE: u64 = 1_716_224;
fn grant() -> Grant {
    let settings = Settings::read(&row("settings")).unwrap();
    assert_eq!(settings.hello().as_slice(), row("hello"));
    assert_eq!(&settings.channel().endpoint[..6], b"pix-v1");
    settings.ready(&row("ready")).unwrap()
}
fn request() -> Request {
    let request = grant().request(CONFIG, 7, 3).unwrap();
    assert_eq!(request.encode(), row("request"));
    request
}
fn granted() -> sophia_application_client::pixels::Granted {
    request().bind(&row("granted"), &row("source")).unwrap()
}
fn ring() -> Producer {
    let grant = granted();
    assert_eq!(grant.layout().source_bytes(), 2 * STRIDE);
    let (mapped, wire) = grant.mapped(2 * STRIDE).unwrap();
    assert_eq!(wire, row("mapped"));
    let ring = mapped.ready(&row("ringready")).unwrap();
    assert_eq!(ring.dimensions(), (810, 528));
    assert_eq!(ring.layout().pixel_offset(1).unwrap(), STRIDE + 4096);
    assert!(!ring.free(2));
    ring
}

#[test]
fn full_frame_outcome_release_and_late_presentation() {
    let mut r = ring();
    let word = AtomicU64::new(0);
    let mut bytes = vec![0u8; BYTES + 1];
    fn view<'a>(word: &'a AtomicU64, pixels: &'a mut [u8]) -> SlotView<'a> {
        SlotView {
            offset: STRIDE,
            word,
            pixels,
        }
    }
    let generation = || u64::from_le(word.load(Ordering::Acquire));
    let sent = r
        .draw(1, 13, view(&word, &mut bytes[..BYTES]), |image| {
            assert_eq!(generation(), 1);
            image.fill(255);
            true
        })
        .unwrap();
    assert_eq!(sent.encode(), row("offer"));
    assert_eq!(generation(), 2);
    assert!(bytes[..BYTES].iter().all(|&p| p == 255));
    assert_eq!(bytes[BYTES], 0);
    assert!(!r.free(1));
    assert_eq!(r.receipt(&row("released")), Err(Error::Stale));
    assert_eq!(
        r.receipt(&row("accepted")),
        Ok(Receipt::Outcome(13, OutcomeResult::Accepted))
    );
    assert_eq!(r.receipt(&row("presented")), Err(Error::Stale));
    for index in [16, 20, 24] {
        let mut wrong = row("released");
        wrong[index] ^= if index == 24 { 4 } else { 1 };
        assert_eq!(r.receipt(&wrong), Err(Error::Stale));
        assert!(!r.free(1));
    }
    assert_eq!(
        r.draw(1, 14, view(&word, &mut bytes[..BYTES]), |_| panic!()),
        Err(Error::Busy)
    );
    assert_eq!(
        r.receipt(&row("released")),
        Ok(Receipt::Released(sent.source))
    );
    assert!(r.free(1));
    let newer = r
        .draw(1, 14, view(&word, &mut bytes[..BYTES]), |image| {
            image.fill(42);
            true
        })
        .unwrap();
    assert_eq!(newer.source.generation, 4);
    assert_eq!(
        r.receipt(&row("presented")),
        Ok(Receipt::Presented(
            13,
            PresentedResult::Shown {
                time_usec: 999,
                refresh_count: 77
            }
        ))
    );
    assert!(r.receipt(&row("released")).is_err());
    assert!(!r.free(1));
    assert_eq!(generation(), 4);
}

#[test]
fn mismatches_stop_before_use() {
    let settings = || Settings::read(&row("settings")).unwrap();
    let mut old = row("ready");
    old[8] = 5;
    assert!(settings().ready(&old).is_err());
    assert!(settings().ready(&changed("ready", 16)).is_err());
    for i in [16, 24, 32, 40, 48, 64, 72, 80, 88, 96, 112] {
        assert!(
            request()
                .bind(&changed("granted", i), &row("source"))
                .is_err(),
            "grant {i}"
        );
    }
    for i in [16, 24, 32, 40, 48, 56, 64] {
        assert!(
            request()
                .bind(&row("granted"), &changed("source", i))
                .is_err(),
            "source {i}"
        );
    }
    assert!(granted().mapped(2 * STRIDE - 1).is_err());
    for i in [16, 24, 32, 40, 48, 64] {
        let (m, _) = granted().mapped(2 * STRIDE).unwrap();
        assert!(m.ready(&changed("ringready", i)).is_err());
    }
    let mut ready = row("ringready");
    ready[56] = 9;
    assert!(
        granted()
            .mapped(2 * STRIDE)
            .unwrap()
            .0
            .ready(&ready)
            .is_err()
    );
}

#[test]
fn dimensions_stay_wide_and_follow_grant() {
    let g = grant();
    for (width, height, scale) in [
        (0, 1, 120),
        (1, 1, 0),
        (3841, 1, 120),
        (1, 2161, 120),
        (u32::MAX, u32::MAX, u32::MAX),
    ] {
        assert!(
            g.request(
                Configure {
                    width,
                    height,
                    scale,
                    ..CONFIG
                },
                7,
                3
            )
            .is_err()
        );
    }
    for (width, height, scale, capacity) in [
        (1, 1, 1, 4u64),
        (3, 1, 60, 8),
        (1920, 1080, 120, 8_294_400),
        (2560, 1440, 120, 14_745_600),
        (3840, 2160, 120, 33_177_600),
    ] {
        let wire = g
            .request(
                Configure {
                    width,
                    height,
                    scale,
                    ..CONFIG
                },
                7,
                3,
            )
            .unwrap()
            .encode();
        assert_eq!(wire[64..72], capacity.to_le_bytes());
    }
}

#[test]
fn aborted_draw_never_offers_or_reuses_a_generation() {
    let mut r = ring();
    let word = AtomicU64::new(0);
    let mut pixels = vec![0; BYTES];
    assert_eq!(
        r.draw(
            1,
            13,
            SlotView {
                offset: 0,
                word: &word,
                pixels: &mut pixels
            },
            |_| panic!()
        ),
        Err(Error::Invalid)
    );
    assert_eq!(
        r.draw(
            1,
            13,
            SlotView {
                offset: STRIDE,
                word: &word,
                pixels: &mut pixels[..1]
            },
            |_| panic!()
        ),
        Err(Error::Invalid)
    );
    assert_eq!(word.load(Ordering::Acquire), 0);
    assert_eq!(
        r.draw(
            1,
            13,
            SlotView {
                offset: STRIDE,
                word: &word,
                pixels: &mut pixels
            },
            |_| false
        ),
        Err(Error::Abandoned)
    );
    assert_eq!(u64::from_le(word.load(Ordering::Acquire)), 1);
    let sent = r
        .draw(
            1,
            13,
            SlotView {
                offset: STRIDE,
                word: &word,
                pixels: &mut pixels,
            },
            |image| {
                image.fill(0);
                true
            },
        )
        .unwrap();
    assert_eq!(sent.source.generation, 4);
}

fn v2_row(name: &str) -> Vec<u8> {
    let mut bytes = row(name);
    bytes[7] = b'2';
    bytes
}

fn v2_request() -> Request {
    // The endpoint's spelling is irrelevant to the client's explicit choice.
    let settings = Settings::accept_stall_and_session_loss_v2(&row("settings")).unwrap();
    let mut hello = row("hello");
    hello[4] = 2;
    assert_eq!(settings.hello().as_slice(), hello);
    let req = settings
        .ready(&row("ready"))
        .unwrap()
        .request(CONFIG, 7, 3)
        .unwrap();
    assert_eq!(req.encode(), v2_row("request"));
    req
}

#[test]
fn caller_minimum_is_independent_of_shape() {
    use sophia_application_client::pixels::{COOPERATIVE_MINIMUM, meets_minimum};
    assert_eq!(COOPERATIVE_MINIMUM, 0);
    for mask in 0..32 {
        assert!(meets_minimum(mask, COOPERATIVE_MINIMUM));
        assert_eq!(meets_minimum(mask, 7), matches!(mask, 7 | 15 | 23 | 31));
    }
}

#[test]
fn consent_to_stalls_and_session_loss_preserves_zero() {
    let source = v2_row("source");
    let mut unknown = v2_row("granted");
    unknown[96] = 32;
    assert!(v2_request().bind(&unknown, &source).is_err());
    for mask in 0..32 {
        let mut g = v2_row("granted");
        g[96] = mask;
        let grant = v2_request().bind(&g, &source).unwrap();
        assert_eq!(grant.guarantees(), u64::from(mask));
        let (mapped, bytes) = grant.mapped(2 * STRIDE).unwrap();
        assert_eq!(bytes, v2_row("mapped"));
        assert!(mapped.ready(&v2_row("ringready")).unwrap().free(1));
    }
}

#[test]
fn mixed_versions_fail_even_when_all_required_bits_are_present() {
    for (g, s) in [
        (row("granted"), v2_row("source")),
        (v2_row("granted"), row("source")),
    ] {
        assert!(v2_request().bind(&g, &s).is_err());
        assert!(request().bind(&g, &s).is_err());
    }
    let grant = v2_request()
        .bind(&v2_row("granted"), &v2_row("source"))
        .unwrap();
    assert!(
        grant
            .mapped(2 * STRIDE)
            .unwrap()
            .0
            .ready(&row("ringready"))
            .is_err()
    );
    assert!(
        granted()
            .mapped(2 * STRIDE)
            .unwrap()
            .0
            .ready(&v2_row("ringready"))
            .is_err()
    );
}

#[test]
fn resize_keeps_the_release_and_limits_the_draw_slice() {
    // Use the literal first-frame capacity as the channel ceiling.
    let mut settings = row("settings");
    settings[40..48].copy_from_slice(&(BYTES as u64).to_le_bytes());
    let grant = Settings::read(&settings)
        .unwrap()
        .ready(&row("ready"))
        .unwrap();
    let small = Configure {
        scale: 120,
        ..CONFIG
    };
    let req = grant.request_max(small, 7, 3).unwrap();
    assert_eq!(req.encode(), row("request"));
    let grant = req.bind(&row("granted"), &row("source")).unwrap();
    let mut p = grant
        .mapped(2 * STRIDE)
        .unwrap()
        .0
        .ready(&row("ringready"))
        .unwrap();
    let word = AtomicU64::new(0);
    let mut bytes = vec![55; BYTES];
    let view = |pixels| SlotView {
        offset: STRIDE,
        word: &word,
        pixels,
    };
    let size = 540 * 352 * 4;
    p.draw(1, 13, view(&mut bytes), |image| {
        assert_eq!(image.len(), size);
        image.fill(99);
        true
    })
    .unwrap();
    assert_eq!(bytes[size], 55);
    let larger = Configure {
        serial: 20,
        ..CONFIG
    };
    assert_eq!(p.reconfigure(small), Err(Error::Stale));
    assert_eq!(
        p.reconfigure(Configure {
            window: 99,
            ..larger
        }),
        Err(Error::Stale)
    );
    for bad in [
        Configure {
            width: 541,
            ..larger
        },
        Configure {
            width: 3841,
            height: 1,
            scale: 120,
            ..larger
        },
        Configure {
            width: 1,
            height: 2161,
            scale: 120,
            ..larger
        },
    ] {
        assert_eq!(p.reconfigure(bad), Err(Error::Invalid));
    }
    assert_eq!(p.dimensions(), (540, 352));
    p.reconfigure(larger).unwrap();
    assert!(!p.free(1));
    p.receipt(&row("accepted")).unwrap();
    assert_eq!(p.not_admitted(1, 13), Err(Error::Stale));
    p.receipt(&row("released")).unwrap();
    let offer = p
        .draw(
            1,
            14,
            SlotView {
                offset: STRIDE,
                word: &word,
                pixels: &mut bytes,
            },
            |pixels| pixels.len() == BYTES,
        )
        .unwrap();
    assert_eq!(
        (
            offer.configure,
            offer.width,
            offer.height,
            offer.source.generation
        ),
        (20, 810, 528, 4)
    );
    p.receipt(&row("presented")).unwrap();
    assert!(!p.free(1));
    assert_eq!(p.not_admitted(1, 13), Err(Error::Stale));
    p.not_admitted(1, 14).unwrap();
    assert!(p.free(1));
    let next = p
        .draw(
            1,
            15,
            SlotView {
                offset: STRIDE,
                word: &word,
                pixels: &mut bytes,
            },
            |_| true,
        )
        .unwrap();
    assert_eq!(next.source.generation, 6);
}

#[test]
fn v2_hello_matches_only_the_expected_application_packet() {
    let mut greeting = None;
    let (mut matched, mut different) = (0, 0);
    for line in include_str!("../../../spec/golden/sophia-application-pixels-v2.tsv").lines() {
        if line.starts_with('#') {
            continue;
        }
        let [name, role, family, verdict, hex, values]: [&str; 6] =
            line.split('\t').collect::<Vec<_>>().try_into().unwrap();
        if name == "setup" {
            assert!(greeting.is_none());
            let settings = Settings::accept_stall_and_session_loss_v2(&unhex(hex)).unwrap();
            greeting = Some(settings.hello());
        }
        if family != "hello" {
            continue;
        }
        let hello = greeting.as_ref().expect("setup before Hello");
        if role == "app" && hello.as_slice() == unhex(hex) {
            assert_eq!(verdict, "ok", "{name}");
            assert_eq!(values, "40,2,1,3,0,0,101,103,0");
            matched += 1;
        } else {
            assert_eq!((verdict, values), ("reject", "-"), "{name}");
            different += 1;
        }
    }
    assert_eq!((matched, different), (1, 15));
}
