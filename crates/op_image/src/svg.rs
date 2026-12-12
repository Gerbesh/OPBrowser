//! Small static SVG subset. No scripts, external references, CSS or entities.

mod path;
mod raster;
#[cfg(test)]
mod tests;

use super::{
    ImageError, IntrinsicSize, MAX_DIMENSION, MAX_ENCODED_BYTES, RasterImage, pixel_length,
};
use path::{Contour, Point};
use std::f64::consts::{FRAC_1_SQRT_2, TAU};

const MAX_TAGS: usize = 8192;
const MAX_SHAPES: usize = 4096;
const MAX_DEPTH: usize = 32;
const MAX_COMMANDS: usize = 16_384;
const MAX_POINTS: usize = 32_768;
const MAX_EDGES: usize = 131_072;
const MAX_WORK: usize = 64 * 1024 * 1024;

/// Limits cumulative geometry and raster work for a batch of static SVGs.
/// Inline icons on a page share one budget, including failed attempts.
#[derive(Default)]
pub struct SvgBudget {
    commands: usize,
    points: usize,
    edges: usize,
    work: usize,
}

fn charge(used: &mut usize, amount: usize, limit: usize) -> Result<(), ImageError> {
    *used = used.saturating_add(amount);
    if *used > limit {
        Err(ImageError::TooLarge)
    } else {
        Ok(())
    }
}

fn malformed() -> ImageError {
    ImageError::Decode("invalid SVG geometry or markup".into())
}

struct Tag<'a> {
    name: &'a str,
    attributes: Vec<(&'a str, &'a str)>,
    closing: bool,
    empty: bool,
}

impl<'a> Tag<'a> {
    fn get(&self, name: &str) -> Option<&'a str> {
        self.attributes
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| *value)
    }

    fn length(&self, name: &str, size: f64, origin: f64) -> f64 {
        self.get(name)
            .and_then(|value| {
                if let Some(percent) = value.strip_suffix('%') {
                    Some(origin + size * (svg_length(percent)? / 100.0))
                } else {
                    svg_length(value)
                }
            })
            .unwrap_or(0.0)
    }

    fn next(source: &mut &'a str) -> Result<Self, ImageError> {
        loop {
            let (_, rest) = source.split_once('<').ok_or_else(malformed)?;
            if let Some(after) = rest.strip_prefix("!--") {
                *source = after.split_once("-->").ok_or_else(malformed)?.1;
            } else if let Some(after) = rest.strip_prefix("![CDATA[") {
                *source = after.split_once("]]>").ok_or_else(malformed)?.1;
            } else if rest.starts_with(['?', '!']) {
                *source = rest.split_once('>').ok_or_else(malformed)?.1;
            } else {
                *source = rest;
                break;
            }
        }
        let closing = source.starts_with('/');
        let mut rest = &source[usize::from(closing)..];
        let end = rest
            .find(|ch: char| ch.is_ascii_whitespace() || matches!(ch, '/' | '>'))
            .ok_or_else(malformed)?;
        if end == 0 {
            return Err(malformed());
        }
        let name = &rest[..end];
        rest = rest[end..].trim_start();
        let mut attributes = Vec::new();
        while !rest.starts_with(['/', '>']) {
            if attributes.len() >= 64 {
                return Err(ImageError::TooLarge);
            }
            let (key, value) = rest.split_once('=').ok_or_else(malformed)?;
            let value = value.trim_start();
            let quote = value
                .chars()
                .next()
                .filter(|ch| matches!(ch, '\'' | '"'))
                .ok_or_else(malformed)?;
            let (value, tail) = value[1..].split_once(quote).ok_or_else(malformed)?;
            attributes.push((key.trim(), value.trim()));
            rest = tail.trim_start();
        }
        let empty = rest.starts_with('/');
        *source = rest[usize::from(empty)..]
            .strip_prefix('>')
            .ok_or_else(malformed)?;
        Ok(Self {
            name,
            attributes,
            closing,
            empty,
        })
    }
}

fn svg_length(value: &str) -> Option<f64> {
    let value = value.trim();
    if value.ends_with('%') {
        return None;
    }
    let value = value.strip_suffix("px").unwrap_or(value).trim();
    let number = value.parse::<f64>().ok()?;
    number.is_finite().then_some(number)
}

fn ratio_pair(width: f64, height: f64) -> Option<(u32, u32)> {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return None;
    }
    let scale = 10_000.0;
    let width = (width * scale).round().clamp(1.0, f64::from(u32::MAX)) as u32;
    let height = (height * scale).round().clamp(1.0, f64::from(u32::MAX)) as u32;
    Some((width, height))
}

fn raster_dimension(value: f64) -> Result<u32, ImageError> {
    if !value.is_finite() || value <= 0.0 || value > f64::from(MAX_DIMENSION) {
        return Err(ImageError::TooLarge);
    }
    Ok(value.round().max(1.0) as u32)
}

fn svg_raster_size(intrinsic: IntrinsicSize) -> Result<(u32, u32), ImageError> {
    let ratio = intrinsic
        .ratio
        .map(|(width, height)| f64::from(width) / f64::from(height));
    let (width, height) = match (intrinsic.width, intrinsic.height, ratio) {
        (Some(width), Some(height), _) => (f64::from(width), f64::from(height)),
        (Some(width), None, Some(ratio)) => (f64::from(width), f64::from(width) / ratio),
        (None, Some(height), Some(ratio)) => (f64::from(height) * ratio, f64::from(height)),
        (Some(width), None, None) => (f64::from(width), 150.0),
        (None, Some(height), None) => (300.0, f64::from(height)),
        (None, None, Some(ratio)) if ratio >= 2.0 => (300.0, 300.0 / ratio),
        (None, None, Some(ratio)) => (150.0 * ratio, 150.0),
        (None, None, None) => (300.0, 150.0),
    };
    Ok((raster_dimension(width)?, raster_dimension(height)?))
}

type Rgba = [u8; 4];

fn color(value: &str) -> Option<Rgba> {
    if value.eq_ignore_ascii_case("none") || value.eq_ignore_ascii_case("transparent") {
        return Some([0; 4]);
    }
    if let Some(hex) = value.strip_prefix('#') {
        if !hex.is_ascii() {
            return None;
        }
        let mut result = [255; 4];
        let step = match hex.len() {
            3 | 4 => 1,
            6 | 8 => 2,
            _ => return None,
        };
        for (index, channel) in hex.as_bytes().chunks_exact(step).enumerate() {
            let n = u8::from_str_radix(std::str::from_utf8(channel).ok()?, 16).ok()?;
            result[index] = if step == 1 { n * 17 } else { n };
        }
        return Some(result);
    }
    let rgb = match value.to_ascii_lowercase().as_str() {
        "black" => (0, 0, 0),
        "white" => (255, 255, 255),
        "red" => (255, 0, 0),
        "green" => (0, 128, 0),
        "lime" => (0, 255, 0),
        "blue" => (0, 0, 255),
        "fuchsia" | "magenta" => (255, 0, 255),
        "silver" => (192, 192, 192),
        "gray" | "grey" => (128, 128, 128),
        "orange" => (255, 165, 0),
        "aqua" | "cyan" => (0, 255, 255),
        "yellow" => (255, 255, 0),
        _ => return None,
    };
    Some([rgb.0, rgb.1, rgb.2, 255])
}

#[derive(Clone, Copy)]
enum Ink {
    Current,
    Solid(Rgba),
}

impl Ink {
    fn parse(value: &str) -> Option<Self> {
        if value.eq_ignore_ascii_case("currentColor") {
            Some(Self::Current)
        } else {
            color(value).map(Self::Solid)
        }
    }

    fn resolve(self, current: Rgba, opacity: f64) -> Rgba {
        let mut rgba = match self {
            Self::Current => current,
            Self::Solid(value) => value,
        };
        rgba[3] = (f64::from(rgba[3]) * opacity).round() as u8;
        rgba
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Cap {
    Butt,
    Round,
    Square,
}
#[derive(Clone, Copy, PartialEq)]
enum Join {
    Miter,
    Round,
    Bevel,
}

#[derive(Clone, Copy)]
struct Paint {
    current: Rgba,
    fill: Ink,
    stroke: Ink,
    fill_opacity: f64,
    stroke_opacity: f64,
    width: f64,
    cap: Cap,
    join: Join,
    even_odd: bool,
}

impl Paint {
    fn new(current: Rgba) -> Self {
        Self {
            current,
            fill: Ink::Solid([0, 0, 0, 255]),
            stroke: Ink::Solid([0; 4]),
            fill_opacity: 1.0,
            stroke_opacity: 1.0,
            width: 1.0,
            cap: Cap::Butt,
            join: Join::Miter,
            even_odd: false,
        }
    }

    fn inherit(mut self, tag: &Tag<'_>) -> Self {
        for &(name, value) in &tag.attributes {
            match name {
                "color" => self.current = color(value).unwrap_or(self.current),
                "fill" => self.fill = Ink::parse(value).unwrap_or(self.fill),
                "stroke" => self.stroke = Ink::parse(value).unwrap_or(self.stroke),
                "stroke-width" => self.width = svg_length(value).unwrap_or(self.width),
                "fill-opacity" | "stroke-opacity" => {
                    let opacity = if name == "fill-opacity" {
                        &mut self.fill_opacity
                    } else {
                        &mut self.stroke_opacity
                    };
                    if let Some(number) = svg_length(value) {
                        *opacity = number.clamp(0.0, 1.0);
                    }
                }
                "stroke-linecap" => {
                    self.cap = match value {
                        "round" => Cap::Round,
                        "butt" => Cap::Butt,
                        "square" => Cap::Square,
                        _ => self.cap,
                    }
                }
                "stroke-linejoin" => {
                    self.join = match value {
                        "round" => Join::Round,
                        "bevel" => Join::Bevel,
                        "miter" => Join::Miter,
                        _ => self.join,
                    }
                }
                "fill-rule" => self.even_odd = value == "evenodd",
                _ => {}
            }
        }
        self
    }
}

#[derive(Clone, Copy)]
struct View {
    origin: Point,
    size: Point,
    scale: Point,
}

impl View {
    fn map(self, p: Point) -> Result<Point, ImageError> {
        let mapped = Point(
            (p.0 - self.origin.0) * self.scale.0,
            (p.1 - self.origin.1) * self.scale.1,
        );
        if !mapped.0.is_finite()
            || !mapped.1.is_finite()
            || mapped.0.abs().max(mapped.1.abs()) > 1e9
        {
            return Err(ImageError::TooLarge);
        }
        Ok(mapped)
    }

    // Both circle elements and round stroke caps use the same subpixel
    // tolerance and bounded polygon. Include all four axis extrema.
    fn circle_points(self, center: Point, radius: f64) -> Result<Vec<Point>, ImageError> {
        let scale = self.scale.0.max(self.scale.1);
        let steps = (TAU * (scale * radius).sqrt()).ceil().max(8.0);
        if steps > 2048.0 {
            return Err(ImageError::TooLarge);
        }
        let count = (steps as usize).next_multiple_of(4);
        Ok((0..count)
            .map(|i| {
                let t = TAU * i as f64 / count as f64;
                center + Point(t.cos(), t.sin()) * radius
            })
            .collect())
    }

    fn circle(self, tag: &Tag<'_>, budget: &mut SvgBudget) -> Result<Vec<Contour>, ImageError> {
        let center = Point(
            tag.length("cx", self.size.0, self.origin.0),
            tag.length("cy", self.size.1, self.origin.1),
        );
        // Percentage radii use the normalized diagonal of the viewport.
        let diagonal = self.size.0.hypot(self.size.1) * FRAC_1_SQRT_2;
        let radius = tag.length("r", diagonal, 0.0);
        if radius <= 0.0 {
            return Ok(Vec::new());
        }
        let points = self.circle_points(center, radius)?;
        charge(&mut budget.points, points.len(), MAX_POINTS)?;
        Ok(vec![Contour {
            points,
            closed: true,
        }])
    }

    fn rect(self, tag: &Tag<'_>) -> Vec<Contour> {
        let x = tag.length("x", self.size.0, self.origin.0);
        let y = tag.length("y", self.size.1, self.origin.1);
        let width = tag.length("width", self.size.0, 0.0);
        let height = tag.length("height", self.size.1, 0.0);
        if width <= 0.0 || height <= 0.0 {
            return Vec::new();
        }
        vec![Contour {
            points: vec![
                Point(x, y),
                Point(x + width, y),
                Point(x + width, y + height),
                Point(x, y + height),
            ],
            closed: true,
        }]
    }
}

fn viewport(root: &Tag<'_>, pixel_budget: usize) -> Result<(RasterImage, View), ImageError> {
    let dimension = |name| {
        root.get(name)
            .and_then(svg_length)
            .filter(|v| *v > 0.0)
            .map(raster_dimension)
            .transpose()
    };
    let intrinsic_width = dimension("width")?;
    let intrinsic_height = dimension("height")?;
    let mut origin = Point(0.0, 0.0);
    let mut view_size = None;
    if let Some(value) = root.get("viewBox").or_else(|| root.get("viewbox")) {
        let mut fields = value
            .split(|ch: char| ch.is_ascii_whitespace() || ch == ',')
            .filter(|s| !s.is_empty());
        let mut number = || fields.next().and_then(svg_length).ok_or_else(malformed);
        origin = Point(number()?, number()?);
        let size = Point(number()?, number()?);
        if size.0 <= 0.0 || size.1 <= 0.0 || fields.next().is_some() {
            return Err(malformed());
        }
        view_size = Some(size);
    }
    let ratio = match (intrinsic_width, intrinsic_height) {
        (Some(w), Some(h)) => Some((w, h)),
        _ => view_size.and_then(|size| ratio_pair(size.0, size.1)),
    };
    let intrinsic = IntrinsicSize {
        width: intrinsic_width,
        height: intrinsic_height,
        ratio,
    };
    let (width, height) = svg_raster_size(intrinsic)?;
    let size = view_size.unwrap_or(Point(f64::from(width), f64::from(height)));
    let scale = Point(f64::from(width) / size.0, f64::from(height) / size.1);
    if !scale.0.is_finite() || !scale.1.is_finite() {
        return Err(malformed());
    }
    let pixels = vec![0; pixel_length(width, height, pixel_budget)?];
    Ok((
        RasterImage {
            width,
            height,
            pixels,
            intrinsic,
        },
        View {
            origin,
            size,
            scale,
        },
    ))
}

impl SvgBudget {
    /// Decode bounded static SVG with an unpremultiplied RGBA currentColor.
    /// The output buffer and pixel_budget are both measured in BGRA bytes.
    pub fn decode(
        &mut self,
        bytes: &[u8],
        pixel_budget: usize,
        current_color: [u8; 4],
    ) -> Result<RasterImage, ImageError> {
        if bytes.len() > MAX_ENCODED_BYTES {
            return Err(ImageError::TooLarge);
        }
        let mut source = std::str::from_utf8(bytes).map_err(|_| malformed())?;
        let root = Tag::next(&mut source)?;
        if root.name != "svg" || root.closing {
            return Err(malformed());
        }
        let (mut image, view) = viewport(&root, pixel_budget)?;
        if root.empty {
            return Ok(image);
        }
        let mut stack = vec![(root.name, Some(Paint::new(current_color).inherit(&root)))];
        let mut shapes = 0;
        for _ in 0..MAX_TAGS {
            let tag = Tag::next(&mut source)?;
            let &(name, parent) = stack.last().ok_or_else(malformed)?;
            if tag.closing {
                if name != tag.name {
                    return Err(malformed());
                }
                stack.pop();
                if stack.is_empty() {
                    return Ok(image);
                }
                continue;
            }
            let paint = parent.map(|p| p.inherit(&tag));
            if let Some(paint) = paint
                && matches!(tag.name, "rect" | "circle" | "path")
            {
                charge(&mut shapes, 1, MAX_SHAPES)?;
                let contours = match tag.name {
                    "rect" => view.rect(&tag),
                    "circle" => view.circle(&tag, self)?,
                    _ => path::parse(tag.get("d").unwrap_or(""), view, self)?,
                };
                raster::draw(&mut image, view, &contours, paint, self)?;
            }
            if !tag.empty {
                if stack.len() >= MAX_DEPTH {
                    return Err(ImageError::TooLarge);
                }
                // Unsupported containers (including defs and scripts) never paint.
                stack.push((tag.name, paint.filter(|_| tag.name == "g")));
            }
        }
        Err(ImageError::TooLarge)
    }
}
