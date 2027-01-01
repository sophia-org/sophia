use sophia_wallpaper::{Mode, Target, render};

const GROUND: [u8; 3] = [10, 20, 30];

fn target(width: u32, height: u32, mode: Mode) -> Target {
    Target {
        width,
        height,
        mode,
        color: GROUND,
    }
}

fn svg(width: u32, height: u32, body: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{width}" height="{height}">{body}</svg>"#
    )
}

fn draw(body: &str) -> Result<Vec<u8>, &'static str> {
    render(svg(40, 40, body).as_bytes(), target(40, 40, Mode::Exact))
}

/// One pixel as red, green and blue. Every pixel must be opaque.
fn pixel(bytes: &[u8], width: usize, x: usize, y: usize) -> [u8; 3] {
    let at = (y * width + x) * 4;
    assert_eq!(bytes[at + 3], 255);
    [bytes[at + 2], bytes[at + 1], bytes[at]]
}

#[test]
fn colours_are_opaque_bgra_over_the_background() {
    let body = r##"<rect width="20" height="40" fill="#ff8000"/>
        <rect x="20" width="10" height="40" fill="#fff" opacity=".5"/>"##;
    let bytes = draw(body).unwrap();
    assert_eq!(bytes.len(), 40 * 40 * 4);
    assert_eq!(pixel(&bytes, 40, 5, 5), [255, 128, 0]);
    let mixed = pixel(&bytes, 40, 25, 5);
    for (value, want) in mixed.into_iter().zip([133u8, 138, 143]) {
        assert!(value.abs_diff(want) <= 1, "{mixed:?}");
    }
    assert_eq!(pixel(&bytes, 40, 35, 5), GROUND);
}

#[test]
fn each_mode_places_the_picture_and_nothing_leaves_its_area() {
    // The rectangle is larger than the picture, and must not fill the margins.
    let picture = svg(
        20,
        10,
        r##"<rect x="-99" y="-99" width="300" height="300" fill="#f00"/><rect width="4" height="10" fill="#00f"/>"##,
    );
    let at = |mode, x, y| {
        let bytes = render(picture.as_bytes(), target(40, 40, mode)).unwrap();
        pixel(&bytes, 40, x, y)
    };
    let (red, blue) = ([255, 0, 0], [0, 0, 255]);
    assert_eq!(at(Mode::Fit, 20, 9), GROUND);
    assert_eq!(at(Mode::Fit, 20, 10), red);
    assert_eq!(at(Mode::Fit, 2, 29), blue);
    assert_eq!(at(Mode::Fit, 2, 30), GROUND);
    assert_eq!(at(Mode::Fill, 0, 0), red, "the blue edge is cropped");
    assert_eq!(at(Mode::Stretch, 7, 39), blue);
    assert_eq!(at(Mode::Stretch, 8, 0), red);
    assert!(render(picture.as_bytes(), target(40, 40, Mode::Exact)).is_err());
}

#[test]
fn ordinary_drawing_programs_are_supported() {
    let body = r##"<!-- a > b --><title>t</title><metadata><x:y xmlns:x="z"/></metadata>
        <style>.a{fill:#0f0}</style>
        <defs><path id="box" d="M0 0H20V40H0z"/>
        <linearGradient id="base"><stop stop-color="#00f"/><stop offset="1" stop-color="#00f"/></linearGradient>
        <linearGradient id="g" xlink:href="#base"/></defs>
        <clipPath id="c"><use xlink:href="#box"/></clipPath>
        <g clip-path="url(#c)"><rect class="a" width="40" height="40"/></g>
        <rect x="30" width="10" height="40" fill="url(#g)"/>
        <path d="M20 35H30" stroke="#fff" stroke-width="4" stroke-dasharray="2 1"/>"##;
    let document = svg(40, 40, body);
    for start in [
        "",
        "\u{feff}",
        "<?xml version=\"1.0\"?><!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"http://127.0.0.1/svg11.dtd\">",
    ] {
        let bytes = render(
            format!("{start}{document}").as_bytes(),
            target(40, 40, Mode::Exact),
        )
        .unwrap();
        assert_eq!(pixel(&bytes, 40, 10, 10), [0, 255, 0]);
        assert_eq!(pixel(&bytes, 40, 25, 10), GROUND);
        assert_eq!(pixel(&bytes, 40, 35, 10), [0, 0, 255]);
    }
}

#[test]
fn unsupported_features_are_errors_and_not_missing_parts() {
    for (body, error) in [
        (
            r#"<image href="file:///etc/hosts" width="9" height="9"/>"#,
            "svg-image",
        ),
        (
            r#"<image href="data:image/png;base64,AAAA" width="9" height="9"/>"#,
            "svg-image",
        ),
        (r#"<use href="other.svg#a"/>"#, "svg-link"),
        (r#"<use href="http://127.0.0.1/a.svg#a"/>"#, "svg-link"),
        ("<text>hi</text>", "svg-text"),
        (r#"<filter id="f"/>"#, "svg-filter"),
        (
            r#"<rect width="9" height="9" style="filter:blur(2px)"/>"#,
            "svg-filter",
        ),
        (r#"<mask id="m"/>"#, "svg-mask"),
        (r#"<pattern id="p"/>"#, "svg-unsupported"),
        (r#"<marker id="p"/>"#, "svg-unsupported"),
        ("<script>1</script>", "svg-unsupported"),
        ("<foreignObject/>", "svg-unsupported"),
        ("<g><animate/></g>", "svg-unsupported"),
        ("<g>", "svg-xml"),
    ] {
        assert_eq!(draw(body).unwrap_err(), error, "{body}");
    }
    let entity = format!("<!DOCTYPE svg [<!ENTITY a \"b\">]>{}", svg(40, 40, "&a;"));
    let result = render(entity.as_bytes(), target(40, 40, Mode::Exact));
    assert_eq!(result.unwrap_err(), "svg-entity");
}

/// Each of these overflows the stack, never ends or grows without limit in
/// resvg or its parser.
#[test]
fn loops_and_expansion_are_refused() {
    let clips: String = (0..3)
        .map(|i| {
            let next = (i + 1) % 3;
            format!(r##"<clipPath id="c{i}"><path d="M0 0H9V9z" clip-path="url(#c{next})"/></clipPath>"##)
        })
        .collect();
    let clips = clips + r##"<rect width="9" height="9" clip-path="url(#c0)"/>"##;
    let styled =
        r##"<style>.a{clip-path:url(#c)}</style><clipPath id="c"><rect class="a"/></clipPath>"##;
    let gradients = r##"<linearGradient id="a" href="#b"/><linearGradient id="b" href="#c"/>
        <linearGradient id="c" href="#b"/><rect width="9" height="9" fill="url(#a)"/>"##;
    let nested =
        r##"<g id="a"><use href="#b"/></g><g id="b"><use href="#a"/></g><use href="#a"/>"##;
    let twice = r#"<g id="a"/><g xml:id="a"/>"#;
    for (body, error) in [
        (clips.as_str(), "svg-clip-path"),
        (styled, "svg-clip-path"),
        (gradients, "svg-link"),
        (nested, "svg-nested-use"),
        (twice, "svg-duplicate-id"),
    ] {
        assert_eq!(draw(body).unwrap_err(), error, "{body}");
    }
}

#[test]
fn size_and_work_have_limits() {
    let attributes: String = (0..200).map(|i| format!(" a{i}=\"\"")).collect();
    let full = r#"<rect width="4096" height="2816"/>"#;
    let row: String = (0..70_000)
        .map(|i| format!("L{} {}", i % 97, i % 3))
        .collect();
    let copies = format!(
        r##"<path id="p" d="M0 0{row}"/>{}"##,
        r##"<use href="#p"/>"##.repeat(200)
    );
    for (body, error) in [
        ("<g>".repeat(600_000), "svg-too-large"),
        // A quoted end of a tag must not hide the depth.
        (r#"<g a="/>">"#.repeat(100_000), "svg-too-large"),
        (format!("<g{attributes}/>"), "svg-too-large"),
        ("<g/>".repeat(60_000), "svg-too-large"),
        (copies, "svg-too-large"),
        (
            format!(
                "<style>{}</style>{}",
                "a{}".repeat(20_000),
                "<g/>".repeat(9_000)
            ),
            "svg-too-complex",
        ),
        (format!(r#"<path d="M0 0{row}"/>"#), "svg-too-complex"),
        (
            r#"<path stroke="red" stroke-dasharray=".001" d="M0 0H4000"/>"#.into(),
            "svg-too-complex",
        ),
        (full.repeat(400), "svg-too-complex"),
        (r#"<rect width="1e30" height="1e30"/>"#.into(), "svg-range"),
        // usvg would cut this arc into more curves than memory can hold.
        (
            r#"<path d="M0 0A1e300 1e300 0 0 0 9 9"/>"#.into(),
            "svg-range",
        ),
        (r#"<path d="M0 0a.5.5e99 0 0 0 9 9"/>"#.into(), "svg-range"),
        (
            r#"<rect width="9" height="9" transform="scale(1e9)"/>"#.into(),
            "svg-range",
        ),
        // Seconds and gigabytes in usvg, which outlines each stroke.
        (
            format!(
                r#"<path stroke="red" d="M0 0{}"/>"#,
                "a1e5 1e5 0 1 0 9 9".repeat(20_000)
            ),
            "svg-too-complex",
        ),
    ] {
        let result = render(
            svg(4096, 2816, &body).as_bytes(),
            target(4096, 2816, Mode::Exact),
        );
        assert_eq!(result.unwrap_err(), error, "{:.60}", body);
    }
    // Without a limit this layer would be 25 times the size of the target.
    let far = r#"<rect x="-9e4" y="-9e4" width="2e5" height="2e5"/>"#;
    let layer = format!(r#"<g opacity=".5">{far}{far}</g>"#);
    let result = render(
        svg(4096, 2816, &layer).as_bytes(),
        target(4096, 2816, Mode::Exact),
    );
    assert_eq!(result.unwrap_err(), "svg-layers");
}

/// Test threads have a smaller stack than a program's main thread.
#[test]
fn the_deepest_accepted_picture_fits_the_stack() {
    let open = r#"<g opacity=".9">"#.repeat(62);
    let close = "</g>".repeat(62);
    let body = format!(
        r##"<defs><g id="deep">{0}<path d="M0 0H40V40z"/><path d="M0 0V40H40z"/>{1}</g></defs>"##,
        r#"<g opacity=".9">"#.repeat(60),
        "</g>".repeat(60),
    );
    let body = format!(r##"{body}{open}<use href="#deep"/><path d="M0 0H9V9z"/>{close}"##);
    assert_eq!(draw(&body).map(|b| b.len()), Ok(40 * 40 * 4));
}
