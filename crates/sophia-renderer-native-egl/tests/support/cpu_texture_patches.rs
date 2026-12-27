//! Runs the persistent upload path against a software OpenGL pbuffer.
use super::context_attributes;
use crate::default_display::config_attributes;
use crate::gl::PersistentXrgb8888GlPipeline;
use crate::{
    NativeCompositionLayer, NativeCompositionRect, NativeCompositionSampling,
    NativeCpuCompositionLayer,
};
use glow::HasContext;
use std::num::NonZeroU64;
use std::{ffi::c_void, ptr};

fn cpu<'a>(
    pixels: &'a [u8],
    x: i32,
    version: u64,
    patch: Option<(u64, NativeCompositionRect)>,
) -> NativeCompositionLayer<'a> {
    NativeCompositionLayer::Cpu(NativeCpuCompositionLayer {
        width: 4,
        height: 3,
        stride: 16,
        format: u32::from_le_bytes(*b"XR24"),
        pixels,
        target: NativeCompositionRect {
            x,
            y: 0,
            width: 4,
            height: 3,
        },
        clip: None,
        pixel_version: NonZeroU64::new(version),
        pixel_patch: patch.map(|(base, r)| (NonZeroU64::new(base).unwrap(), r)),
        alpha: 1.0,
        sampling: NativeCompositionSampling::ExactNearest,
    })
}

fn draw(
    p: &PersistentXrgb8888GlPipeline,
    layers: &[NativeCompositionLayer<'_>],
    clip: Option<NativeCompositionRect>,
) -> Vec<u8> {
    p.begin_cpu_composition(layers);
    p.set_ambient_clip(clip.map(Into::into));
    p.begin_composition();
    for (index, layer) in layers.iter().enumerate() {
        let NativeCompositionLayer::Cpu(layer) = layer else {
            unreachable!()
        };
        p.draw_cached_cpu_layer(index, layer, None).unwrap();
    }
    p.validate_composition().unwrap();
    let mut pixels = vec![0; 8 * 3 * 4];
    unsafe {
        p.gl.read_pixels(
            0,
            0,
            8,
            3,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelPackData::Slice(Some(&mut pixels)),
        );
    }
    pixels
}

#[test]
#[ignore = "run with EGL_PLATFORM=surfaceless LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe"]
fn software_gl_partial_uploads_match_full_ones_and_need_the_exact_version() {
    assert_eq!(std::env::var("EGL_PLATFORM").as_deref(), Ok("surfaceless"));
    assert_eq!(std::env::var("LIBGL_ALWAYS_SOFTWARE").as_deref(), Ok("1"));
    assert_eq!(std::env::var("GALLIUM_DRIVER").as_deref(), Ok("llvmpipe"));
    let egl =
        unsafe { khronos_egl::DynamicInstance::<khronos_egl::EGL1_4>::load_required() }.unwrap();
    let display = unsafe { egl.get_display(khronos_egl::DEFAULT_DISPLAY) }.unwrap();
    egl.initialize(display).unwrap();
    egl.bind_api(khronos_egl::OPENGL_API).unwrap();
    let config = egl
        .choose_first_config(display, &config_attributes())
        .unwrap()
        .unwrap();
    let surface = egl
        .create_pbuffer_surface(
            display,
            config,
            &[
                khronos_egl::WIDTH,
                8,
                khronos_egl::HEIGHT,
                3,
                khronos_egl::NONE,
            ],
        )
        .unwrap();
    let context = egl
        .create_context(display, config, None, &context_attributes())
        .unwrap();
    egl.make_current(display, Some(surface), Some(surface), Some(context))
        .unwrap();
    let pipeline = || unsafe {
        let gl = glow::Context::from_loader_function(|name| {
            egl.get_proc_address(name)
                .map_or(ptr::null(), |p| p as *const c_void)
        });
        assert!(
            gl.get_parameter_string(glow::RENDERER)
                .to_lowercase()
                .contains("llvmpipe")
        );
        PersistentXrgb8888GlPipeline::new(gl, 8, 3).unwrap()
    };
    let cached = pipeline();
    let other = pipeline();
    let reference = pipeline();
    let mut left = [1u8; 48];
    let right = [120u8; 48];
    let rect = |x, y, width, height| NativeCompositionRect {
        x,
        y,
        width,
        height,
    };
    // `changed` really changes. `patch` is what the renderer is told of it.
    let mut check = |on: &PersistentXrgb8888GlPipeline,
                     version: u64,
                     changed: NativeCompositionRect,
                     patch,
                     clip,
                     expected_bytes| {
        // Distinct texels catch a wrong source pitch, origin or orientation.
        for y in changed.y..changed.y + changed.height {
            for x in changed.x..changed.x + changed.width {
                let at = (y * 16 + x * 4) as usize;
                left[at..at + 4].fill((version * 12 + (y * 4 + x) as u64) as u8);
            }
        }
        let layers = [cpu(&left, 0, version, patch), cpu(&right, 4, 100, None)];
        let before = on.cpu_upload_stats();
        let actual = draw(on, &layers, clip);
        assert_eq!(
            on.cpu_upload_stats().bytes - before.bytes,
            expected_bytes,
            "version {version}"
        );
        assert_eq!(
            unsafe { on.gl.get_parameter_i32(glow::UNPACK_ROW_LENGTH) },
            0
        );
        let expected = draw(
            &reference,
            &[cpu(&left, 0, 0, None), cpu(&right, 4, 0, None)],
            None,
        );
        assert_eq!(actual, expected, "version {version}");
        assert_ne!(&expected[..4], &expected[7 * 4..8 * 4]);
    };
    let middle = rect(1, 1, 2, 2);
    let (first, last) = (rect(0, 0, 1, 1), rect(3, 2, 1, 1));
    check(&cached, 1, middle, None, None, 96);
    check(&cached, 2, middle, Some((1, middle)), Some(middle), 16);
    check(&cached, 3, first, Some((2, first)), Some(first), 4);
    // A full repaint also redraws the untouched window. Its exact texture survives.
    check(&cached, 4, last, Some((3, last)), None, 4);
    // Another output draws less often, from textures of its own.
    check(&other, 4, middle, Some((3, middle)), None, 96);
    check(&cached, 5, middle, Some((4, middle)), None, 16);
    // Version 6 never reached this renderer.
    check(&cached, 7, middle, Some((6, middle)), None, 48);
    check(&other, 7, middle, Some((6, middle)), None, 48);
    cached.invalidate_cpu_composition();
    check(&cached, 8, middle, Some((7, middle)), None, 96);
    let refused = [
        rect(1, 1, 0, 2),
        rect(1, 1, 2, -1),
        rect(-1, 1, 2, 2),
        rect(3, 1, 2, 2),
        rect(1, 2, 2, 2),
        rect(i32::MAX, 1, 2, 2),
        rect(1, i32::MAX, 2, 2),
    ];
    for (version, refused) in (9..).zip(refused) {
        check(
            &cached,
            version,
            middle,
            Some((version - 1, refused)),
            None,
            48,
        );
    }
    check(
        &cached,
        16,
        rect(0, 0, 4, 3),
        Some((15, rect(0, 0, 4, 3))),
        None,
        48,
    );

    // The window is away for a while. What it had may be gone, so all comes again.
    for _ in 0..2 {
        draw(&cached, &[cpu(&right, 4, 100, None)], None);
    }
    check(&cached, 17, last, Some((16, last)), None, 48);

    drop((cached, other, reference));
    egl.make_current(display, None, None, None).unwrap();
    egl.destroy_context(display, context).unwrap();
    egl.destroy_surface(display, surface).unwrap();
    egl.terminate(display).unwrap();
}
