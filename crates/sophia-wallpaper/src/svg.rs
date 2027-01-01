//! Still SVG wallpapers, drawn at the size of the target.
//!
//! resvg draws the picture. It has few limits of its own, and some of its work
//! comes before there is a tree to inspect. So the text is checked first, then
//! the XML, then the parsed tree. Anything outside a plain set of shapes is an
//! error, because a wallpaper with missing parts would look like a success.
use crate::{Placement, Target};
use resvg::{
    tiny_skia::{IntRect, PathSegment, Pixmap, Point, Transform},
    usvg::{
        BlendMode, Group, ImageHrefResolver, Node, Options, Paint, Path, Tree,
        roxmltree::{Document, Node as Xml, ParsingOptions},
    },
};
use std::{
    collections::HashMap,
    panic::{AssertUnwindSafe, catch_unwind},
};

type Result<T> = std::result::Result<T, &'static str>;

const SVG: &str = "http://www.w3.org/2000/svg";
const XLINK: &str = "http://www.w3.org/1999/xlink";
const XML: &str = "http://www.w3.org/XML/1998/namespace";

const BAD_XML: &str = "svg-xml";
const TOO_BIG: &str = "svg-too-large";
const TOO_SLOW: &str = "svg-too-complex";
const UNSUPPORTED: &str = "svg-unsupported";

const MAX_DEPTH: usize = 64;
const MAX_ATTRIBUTES: usize = 128;
const MAX_NAMESPACES: usize = 64;
const MAX_NODES: u32 = 150_000;
/// Elements and attribute bytes, with every `use` replaced by its target.
const MAX_ELEMENTS: usize = 50_000;
const MAX_EXPANDED_BYTES: usize = 4 << 20;
/// Each of these is multiplied by the number of elements: style sheet bytes,
/// elements in clip paths, and stops in the longest gradient, which are copied.
const MAX_STYLE_WORK: usize = 1 << 27;
const MAX_CLIP_WORK: usize = 1 << 25;
const MAX_STOP_WORK: usize = 1 << 22;
/// Pixels in the picture and in all layers that exist at one time: 160 MiB.
const MAX_LIVE_PIXELS: f64 = (40 << 20) as f64;
/// Pixels written over the whole drawing. A solid pixel counts as one.
const MAX_PIXEL_WORK: f64 = (1u64 << 31) as f64;
/// Rows crossed by the edges of all paths, and pairs of edges in one path.
const MAX_EDGE_ROWS: f64 = (1 << 25) as f64;
const MAX_EDGE_PAIRS: f64 = (1u64 << 32) as f64;
/// The length of all curves, in units of the picture.
const MAX_CURVES: f64 = 1e8;
/// The largest size in a shape, and the farthest pixel from the canvas. usvg
/// cuts an arc into more curves as it grows, and tiny-skia can panic far away.
const MAX_REACH: f64 = 1e6;

pub(crate) fn render(data: &[u8], target: Target) -> Result<Vec<u8>> {
    // resvg can panic on numbers that no real picture has. The caller may be a
    // process that must not end over a wallpaper.
    let (picture, place) =
        catch_unwind(AssertUnwindSafe(|| draw(data, target))).map_err(|_| "svg-render")??;
    Ok(opaque(picture, &place, target))
}

/// The picture on a transparent ground, and the area that it may use.
fn draw(data: &[u8], target: Target) -> Result<(Pixmap, Placement)> {
    let text = std::str::from_utf8(data).map_err(|_| "svg-xml")?;
    check_text(text)?;
    let options = ParsingOptions {
        allow_dtd: true,
        nodes_limit: MAX_NODES,
        ..Default::default()
    };
    let xml = Document::parse_with_options(text, options).map_err(|_| BAD_XML)?;
    check_xml(&xml)?;
    // usvg outlines every stroke while it parses, and the cost grows with the
    // length of the curves. Measure them first, in a tree without strokes.
    let plain = parse(&xml, Some("*{stroke:none!important;fill:#000!important}"))?;
    let mut length = curves(plain.root());
    for clip in plain.clip_paths() {
        length += curves(clip.root());
    }
    drop(plain);
    if length.is_nan() || length > MAX_CURVES {
        return Err(TOO_SLOW);
    }
    let tree = parse(&xml, None)?;

    let size = (
        f64::from(tree.size().width()),
        f64::from(tree.size().height()),
    );
    let place = target.placement(size.0, size.1)?;
    let finite = [place.x, place.y, place.width, place.height];
    if !finite.iter().all(|v| v.is_finite()) || place.width <= 0.0 || place.height <= 0.0 {
        return Err("svg-size");
    }
    let transform = Transform::from_row(
        (place.width / size.0) as f32,
        0.0,
        0.0,
        (place.height / size.1) as f32,
        place.x as f32,
        place.y as f32,
    );
    let mut picture = Pixmap::new(target.width, target.height).ok_or("svg-memory")?;
    let canvas = (target.width as f32, target.height as f32);
    let mut work = Work::new(canvas);
    work.group(tree.root(), transform, canvas, work.live)?;
    resvg::render(&tree, transform, &mut picture.as_mut());
    Ok((picture, place))
}

fn parse(xml: &Document, style: Option<&str>) -> Result<Tree> {
    let options = Options {
        image_href_resolver: ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        style_sheet: style.map(str::to_owned),
        ..Default::default()
    };
    Tree::from_xmltree(xml, &options).map_err(|_| "svg-size")
}

/// The length of all curves. usvg outlines each path as written and again as
/// transformed, so the longer of the two counts.
fn curves(group: &Group) -> f64 {
    let mut total = 0.0;
    for node in group.children() {
        match node {
            Node::Group(child) => total += curves(child),
            Node::Path(path) => {
                let (sx, sy) = path.abs_transform().get_scale();
                let scale = f64::from(sx.max(sy).max(1.0));
                total += Shape::of(path, Transform::identity(), 0.0).curves * scale;
            }
            _ => {}
        }
    }
    total
}

/// Premultiplied RGBA to opaque BGRA in the same buffer. A picture may draw
/// past its own area, so the margins keep only the background.
fn opaque(picture: Pixmap, place: &Placement, target: Target) -> Vec<u8> {
    let inside = |at: usize, start: f64, length: f64| {
        let centre = at as f64 + 0.5;
        centre >= start && centre < start + length
    };
    let columns: Vec<bool> = (0..target.width as usize)
        .map(|x| inside(x, place.x, place.width))
        .collect();
    let mut bytes = picture.take();
    for (y, row) in bytes.chunks_exact_mut(columns.len() * 4).enumerate() {
        let row_inside = inside(y, place.y, place.height);
        for (pixel, column) in row.as_chunks_mut::<4>().0.iter_mut().zip(&columns) {
            let [r, g, b, a] = if row_inside && *column {
                *pixel
            } else {
                [0; 4]
            };
            let over = |top: u8, ground: u8| {
                let rest = u32::from(ground) * (255 - u32::from(a));
                (u32::from(top) + (rest + 127) / 255).min(255) as u8
            };
            let [red, green, blue] = target.color;
            *pixel = [over(b, blue), over(g, green), over(r, red), 255];
        }
    }
    bytes
}

/// The XML parser recurses into every element, compares every attribute of one
/// element with the others, and expands entities. Bound all three before it runs.
fn check_text(text: &str) -> Result<()> {
    if text.contains("<!ENTITY") {
        return Err("svg-entity");
    }
    if text.matches("xmlns").count() > MAX_NAMESPACES {
        return Err(TOO_BIG);
    }
    let mut rest = text;
    let mut depth = 0usize;
    while let Some(at) = rest.find('<') {
        rest = &rest[at..];
        let skip = [("<!--", "-->"), ("<![CDATA[", "]]>"), ("<?", "?>")]
            .into_iter()
            .find(|(open, _)| rest.starts_with(open));
        if let Some((open, close)) = skip {
            let end = rest[open.len()..].find(close).ok_or(BAD_XML)?;
            rest = &rest[open.len() + end + close.len()..];
            continue;
        }
        let (mut quote, mut attributes, mut end) = (None, 0, None);
        for (i, byte) in rest.bytes().enumerate() {
            match (quote, byte) {
                (Some(open), _) if byte == open => quote = None,
                (Some(_), _) => {}
                (None, b'"' | b'\'') => quote = Some(byte),
                (None, b'=') => attributes += 1,
                (None, b'>') => {
                    end = Some(i);
                    break;
                }
                _ => {}
            }
        }
        let end = end.ok_or(BAD_XML)?;
        let tag = &rest[..end];
        if tag.starts_with("</") {
            depth = depth.checked_sub(1).ok_or(BAD_XML)?;
        } else if !tag.starts_with("<!") && !tag.ends_with('/') {
            depth += 1;
        }
        if depth > MAX_DEPTH || attributes > MAX_ATTRIBUTES {
            return Err(TOO_BIG);
        }
        rest = &rest[end + 1..];
    }
    Ok(())
}

/// The attributes that usvg reads. It ignores all but the local name.
fn attributes<'a>(node: Xml<'a, '_>, name: &str) -> impl Iterator<Item = &'a str> {
    node.attributes()
        .filter(move |a| {
            a.name() == name && matches!(a.namespace(), None | Some(SVG | XLINK | XML))
        })
        .map(|a| a.value())
}

fn is_svg(node: Xml) -> bool {
    node.is_element() && matches!(node.tag_name().namespace(), None | Some(SVG))
}

fn is_gradient(node: Xml) -> bool {
    matches!(node.tag_name().name(), "linearGradient" | "radialGradient")
}

/// The element that `href` names. A link that leaves the document is an error.
fn link<'a, 'i>(
    node: Xml<'a, 'i>,
    ids: &HashMap<&str, Xml<'a, 'i>>,
) -> Result<Option<Xml<'a, 'i>>> {
    let mut links = attributes(node, "href");
    let Some(first) = links.next() else {
        return Ok(None);
    };
    let target = first.trim_matches(' ').strip_prefix('#');
    match target.and_then(|id| ids.get(id)) {
        Some(found) if links.all(|other| other == first) => Ok(Some(*found)),
        _ => Err("svg-link"),
    }
}

/// True when every number in the text is within reach. Numbers in path data may
/// touch, as in `1.5.5-2e3`.
fn within_reach(text: &str) -> bool {
    let bytes = text.as_bytes();
    let digits = |mut at: usize| {
        while bytes.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
        }
        at
    };
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        at = digits(at);
        if bytes.get(at) == Some(&b'.') {
            at = digits(at + 1);
        }
        if at == start {
            at += 1;
            continue;
        }
        if matches!(bytes.get(at), Some(b'e' | b'E')) {
            let sign = usize::from(matches!(bytes.get(at + 1), Some(b'+' | b'-')));
            let end = digits(at + 1 + sign);
            if end > at + 1 + sign {
                at = end;
            }
        }
        // A lone point is not a number, and usvg will not read it as one.
        if text[start..at].parse::<f64>().is_ok_and(|n| n > MAX_REACH) {
            return false;
        }
    }
    true
}

fn uses_clip_path(node: Xml) -> bool {
    node.descendants().any(|n| {
        attributes(n, "clip-path").next().is_some()
            || attributes(n, "style").any(|s| s.contains("clip-path"))
    })
}

/// usvg expands every `use`, follows gradient links and converts clip paths
/// before it returns. It misses some loops, so allow only what cannot loop.
fn check_xml(xml: &Document) -> Result<()> {
    let mut ids = HashMap::new();
    let mut style = 0;
    for node in xml.descendants().filter(Xml::is_element) {
        for id in attributes(node, "id") {
            if ids.insert(id, node).is_some_and(|other| other != node) {
                return Err("svg-duplicate-id");
            }
        }
        if node.tag_name().name() == "style" {
            for text in node.descendants().filter_map(|n| n.text()) {
                if text.contains("clip-path") {
                    return Err("svg-clip-path");
                }
                style += text.len();
            }
        }
    }

    let (mut elements, mut bytes) = (0usize, 0usize);
    let (mut clips, mut stops) = (0usize, 0usize);
    let mut count = |node: Xml| {
        for n in node.descendants().filter(Xml::is_element) {
            elements += 1;
            bytes += n.attributes().map(|a| a.value().len()).sum::<usize>();
        }
        if elements > MAX_ELEMENTS || bytes > MAX_EXPANDED_BYTES {
            return Err(TOO_BIG);
        }
        Ok(elements)
    };
    let mut total = count(xml.root())?;
    for node in xml.descendants().filter(|n| is_svg(*n)) {
        for name in ["d", "width", "height", "r", "rx", "ry"] {
            if !attributes(node, name).all(within_reach) {
                return Err("svg-range");
            }
        }
        match node.tag_name().name() {
            "svg" | "g" | "a" | "defs" | "symbol" | "path" | "rect" | "circle" | "ellipse"
            | "line" | "polyline" | "polygon" | "title" | "desc" | "metadata" | "style"
            | "stop" => {}
            "linearGradient" | "radialGradient" => {
                stops = stops.max(node.children().filter(Xml::is_element).count());
                let mut at = node;
                let mut steps = 0;
                while let Some(next) = link(at, &ids)? {
                    steps += 1;
                    if steps > 4 || !is_gradient(next) {
                        return Err("svg-link");
                    }
                    at = next;
                }
            }
            "use" => {
                if let Some(target) = link(node, &ids)? {
                    if target.descendants().any(|n| n.tag_name().name() == "use") {
                        return Err("svg-nested-use");
                    }
                    let in_clip = node.ancestors().any(|n| n.tag_name().name() == "clipPath");
                    if in_clip && uses_clip_path(target) {
                        return Err("svg-clip-path");
                    }
                    let before = total;
                    total = count(target)?;
                    if in_clip {
                        clips += total - before;
                    }
                }
            }
            "clipPath" => {
                if uses_clip_path(node) {
                    return Err("svg-clip-path");
                }
                if attributes(node, "clipPathUnits").any(|units| units != "userSpaceOnUse") {
                    return Err("svg-clip-path");
                }
                clips += node.descendants().count();
            }
            "image" => return Err("svg-image"),
            "text" => return Err("svg-text"),
            "filter" => return Err("svg-filter"),
            "mask" => return Err("svg-mask"),
            _ => return Err(UNSUPPORTED),
        }
    }
    if style.saturating_mul(total) > MAX_STYLE_WORK
        || clips.saturating_mul(total) > MAX_CLIP_WORK
        || stops.saturating_mul(total) > MAX_STOP_WORK
    {
        return Err(TOO_SLOW);
    }
    Ok(())
}

/// What drawing the tree will cost. It follows resvg's own steps.
struct Work {
    canvas: (f32, f32),
    live: f64,
    pixels: f64,
    rows: f64,
    pairs: f64,
}

impl Work {
    fn new(canvas: (f32, f32)) -> Self {
        Self {
            canvas,
            live: f64::from(canvas.0) * f64::from(canvas.1),
            pixels: 0.0,
            rows: 0.0,
            pairs: 0.0,
        }
    }

    fn check(&self) -> Result<()> {
        // Written so that a value that is not a number fails too.
        let fits = self.pixels <= MAX_PIXEL_WORK
            && self.rows <= MAX_EDGE_ROWS
            && self.pairs <= MAX_EDGE_PAIRS;
        if fits { Ok(()) } else { Err(TOO_SLOW) }
    }

    fn group(
        &mut self,
        group: &Group,
        transform: Transform,
        mut canvas: (f32, f32),
        mut live: f64,
    ) -> Result<()> {
        if !group.filters().is_empty() {
            return Err("svg-filter");
        }
        if group.mask().is_some() {
            return Err("svg-mask");
        }
        let mut transform = transform.pre_concat(group.transform());
        if group.should_isolate() {
            let Some(layer) = layer(group, transform, self.canvas) else {
                return Ok(());
            };
            transform = Transform::from_translate(-layer.x() as f32, -layer.y() as f32)
                .pre_concat(transform);
            canvas = (layer.width() as f32, layer.height() as f32);
            let area = f64::from(canvas.0) * f64::from(canvas.1);
            let blend = if group.blend_mode() == BlendMode::Normal {
                2.0
            } else {
                16.0
            };
            live += area;
            self.pixels += area * blend;
            // One more layer and a mask exist while the clip path is applied.
            let clip = group.clip_path();
            let most = live + if clip.is_some() { 1.25 * area } else { 0.0 };
            if most > MAX_LIVE_PIXELS {
                return Err("svg-layers");
            }
            if let Some(clip) = clip {
                if clip.clip_path().is_some() {
                    return Err("svg-clip-path");
                }
                self.pixels += area * 4.0;
                self.clip(clip.root(), transform.pre_concat(clip.transform()), canvas)?;
            }
        }
        for node in group.children() {
            match node {
                Node::Group(child) => self.group(child, transform, canvas, live)?,
                Node::Path(path) => self.path(path, transform, canvas, false)?,
                Node::Image(_) | Node::Text(_) => return Err(UNSUPPORTED),
            }
        }
        self.check()
    }

    /// A clip path only fills. It makes no layers unless clip paths nest.
    fn clip(&mut self, group: &Group, transform: Transform, canvas: (f32, f32)) -> Result<()> {
        for node in group.children() {
            match node {
                Node::Group(child) if child.clip_path().is_none() => {
                    self.clip(child, transform.pre_concat(child.transform()), canvas)?;
                }
                Node::Path(path) => self.path(path, transform, canvas, true)?,
                _ => return Err("svg-clip-path"),
            }
        }
        self.check()
    }

    fn path(
        &mut self,
        path: &Path,
        transform: Transform,
        canvas: (f32, f32),
        clip: bool,
    ) -> Result<()> {
        if !path.is_visible() {
            return Ok(());
        }
        let shape = Shape::of(path, transform, canvas.1);
        shape.within(0.0)?;
        // tiny-skia draws a wide canvas in tiles and walks the path for each.
        let tiles = f64::from((canvas.0 / 8191.0).ceil() * (canvas.1 / 8191.0).ceil());
        if let Some(fill) = path.fill() {
            self.pixels += shape.area(0.0, canvas) * paint(fill.paint())?;
            self.rows += shape.rows * tiles;
            self.pairs += shape.edges * shape.edges * tiles;
        }
        if let Some(stroke) = path.stroke().filter(|_| !clip) {
            let (sx, sy) = transform.get_scale();
            let width = f64::from(stroke.width().get()) * f64::from(sx.max(sy));
            let reach = width * f64::from(stroke.miterlimit().get()).max(1.0);
            shape.within(reach)?;
            let mut pieces = shape.edges;
            if let Some(dashes) = stroke.dasharray() {
                let turn: f64 = dashes.iter().map(|d| f64::from(*d)).sum();
                pieces += shape.length / turn * dashes.len() as f64;
            }
            // Two sides, and about four edges for each join or cap.
            let edges = pieces * 6.0;
            self.pixels += shape.area(reach, canvas) * paint(stroke.paint())?;
            self.rows +=
                (shape.rows * 2.0 + edges * width.min(f64::from(canvas.1)) + edges) * tiles;
            self.pairs += edges * edges * tiles;
        }
        self.check()
    }
}

/// The layer that resvg makes for a group, or `None` when it draws nothing.
fn layer(group: &Group, transform: Transform, canvas: (f32, f32)) -> Option<IntRect> {
    let bounds = group.layer_bounding_box().transform(transform)?;
    let (width, height) = (canvas.0 as i32, canvas.1 as i32);
    let left = (bounds.x().floor() as i32).checked_sub(2)?;
    let top = (bounds.y().floor() as i32).checked_sub(2)?;
    let right = left.checked_add((bounds.width().ceil() as i32).checked_add(4)?)?;
    let bottom = top.checked_add((bounds.height().ceil() as i32).checked_add(4)?)?;
    IntRect::from_ltrb(
        left.max(-2 * width),
        top.max(-2 * height),
        right.min(3 * width),
        bottom.min(3 * height),
    )
}

/// The cost of one pixel of this paint, compared with a plain colour.
fn paint(paint: &Paint) -> Result<f64> {
    let stops = match paint {
        Paint::Color(_) => return Ok(1.0),
        Paint::LinearGradient(gradient) => gradient.stops().len(),
        Paint::RadialGradient(gradient) => gradient.stops().len(),
        Paint::Pattern(_) => return Err(UNSUPPORTED),
    };
    Ok(8.0 + stops as f64)
}

/// A path on the canvas: its bounds, and what its edges cost.
struct Shape {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    edges: f64,
    rows: f64,
    length: f64,
    curves: f64,
}

impl Shape {
    fn of(path: &Path, transform: Transform, height: f32) -> Self {
        let mut shape = Self {
            left: f64::INFINITY,
            top: f64::INFINITY,
            right: f64::NEG_INFINITY,
            bottom: f64::NEG_INFINITY,
            edges: 0.0,
            rows: 0.0,
            length: 0.0,
            curves: 0.0,
        };
        let (mut first, mut last) = (Point::zero(), Point::zero());
        for segment in path.data().segments() {
            let points = match segment {
                PathSegment::MoveTo(p) => {
                    (first, last) = (p, p);
                    continue;
                }
                PathSegment::LineTo(p) => [p, p, p],
                PathSegment::QuadTo(p1, p) => [p1, p, p],
                PathSegment::CubicTo(p1, p2, p) => [p1, p2, p],
                PathSegment::Close => [first; 3],
            };
            let before = shape.length;
            let (mut top, mut bottom) = (f32::INFINITY, f32::NEG_INFINITY);
            for mut point in [last, points[0], points[1], points[2]] {
                shape.length += f64::from(point.distance(last));
                last = point;
                transform.map_point(&mut point);
                shape.left = shape.left.min(point.x.into());
                shape.right = shape.right.max(point.x.into());
                top = top.min(point.y);
                bottom = bottom.max(point.y);
            }
            shape.top = shape.top.min(top.into());
            shape.bottom = shape.bottom.max(bottom.into());
            shape.rows += f64::from(bottom.clamp(0.0, height) - top.clamp(0.0, height)) + 1.0;
            shape.edges += 1.0;
            if !matches!(segment, PathSegment::LineTo(_) | PathSegment::Close) {
                shape.curves += shape.length - before;
            }
        }
        shape
    }

    fn within(&self, reach: f64) -> Result<()> {
        // A path with no edges has infinite bounds, and draws nothing.
        let fits = self.edges == 0.0
            || [-self.left, -self.top, self.right, self.bottom]
                .iter()
                .all(|side| side + reach <= MAX_REACH);
        if fits { Ok(()) } else { Err("svg-range") }
    }

    /// The pixels inside the canvas, with `reach` more on each side.
    fn area(&self, reach: f64, canvas: (f32, f32)) -> f64 {
        let side = |from: f64, to: f64, most: f32| {
            let most = f64::from(most);
            (to + reach + 1.0).clamp(0.0, most) - (from - reach - 1.0).clamp(0.0, most)
        };
        if self.edges == 0.0 {
            return 0.0;
        }
        side(self.left, self.right, canvas.0) * side(self.top, self.bottom, canvas.1)
    }
}
