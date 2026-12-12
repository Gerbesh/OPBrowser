//! Scan convert fills and stroke outlines. A single winding pass unions
//! overlapping stroke pieces before compositing, including translucent joins.
use super::{
    Cap, Contour, ImageError, Join, MAX_EDGES, MAX_WORK, Paint, Point, RasterImage, Rgba,
    SvgBudget, View, charge,
};
use std::f64::consts::TAU;

const ROW_SAMPLES: usize = 4;
const SUBPIXELS: usize = 16;
const FULL: u32 = (ROW_SAMPLES * SUBPIXELS) as u32;

struct Edge {
    a: Point,
    b: Point,
}

struct Outline<'a> {
    view: View,
    edges: Vec<Edge>,
    budget: &'a mut SvgBudget,
}

impl Outline<'_> {
    fn polygon(&mut self, points: &[Point]) -> Result<(), ImageError> {
        if points.len() < 3 {
            return Ok(());
        }
        charge(&mut self.budget.edges, points.len(), MAX_EDGES)?;
        let mut a = self.view.map(points[points.len() - 1])?;
        for &point in points {
            let b = self.view.map(point)?;
            if a.1 != b.1 {
                self.edges.push(Edge { a, b });
            }
            a = b;
        }
        Ok(())
    }

    fn disk(&mut self, p: Point, radius: f64) -> Result<(), ImageError> {
        let scale = self.view.scale.0.max(self.view.scale.1);
        let steps = (TAU * (scale * radius).sqrt()).ceil().max(8.0);
        if steps > 2048.0 {
            return Err(ImageError::TooLarge);
        }
        let count = (steps as usize).next_multiple_of(4);
        let points: Vec<_> = (0..count)
            .map(|i| {
                let t = TAU * i as f64 / count as f64;
                p + Point(t.cos(), t.sin()) * radius
            })
            .collect();
        self.polygon(&points)
    }

    fn join(
        &mut self,
        p: Point,
        before: Point,
        after: Point,
        radius: f64,
        join: Join,
    ) -> Result<(), ImageError> {
        if join == Join::Round {
            return self.disk(p, radius);
        }
        let cross = before.cross(after);
        if cross == 0.0 {
            return Ok(());
        }
        let (a, b) = if cross > 0.0 {
            (before.normal() * -radius, after.normal() * -radius)
        } else {
            (after.normal() * radius, before.normal() * radius)
        };
        let sum = a + b;
        let length = sum.length();
        // Default miter limit is four radii. Bevel sharper corners.
        if join == Join::Miter && length >= radius * 0.5 {
            let corner = sum * (2.0 * (radius / length).powi(2));
            self.polygon(&[p, p + a, p + corner, p + b])
        } else {
            self.polygon(&[p, p + a, p + b])
        }
    }

    fn stroke(&mut self, path: &Contour, paint: Paint) -> Result<(), ImageError> {
        let radius = paint.width * 0.5;
        let Some(&start) = path.points.first() else {
            return Ok(());
        };
        let mut end = start;
        let mut first = None;
        let mut previous = None;
        for &p in path
            .points
            .iter()
            .skip(1)
            .chain(path.closed.then_some(&start))
        {
            let delta = p - end;
            let length = delta.length();
            if length == 0.0 {
                continue;
            }
            let direction = delta * (1.0 / length);
            let normal = direction.normal() * radius;
            self.polygon(&[end - normal, p - normal, p + normal, end + normal])?;
            if let Some(before) = previous {
                self.join(end, before, direction, radius, paint.join)?;
            }
            first.get_or_insert(direction);
            previous = Some(direction);
            end = p;
        }
        let (Some(first), Some(last)) = (first, previous) else {
            if path.points.len() > 1 && paint.cap == Cap::Round {
                self.disk(start, radius)?;
            }
            return Ok(());
        };
        if path.closed {
            return self.join(start, last, first, radius, paint.join);
        }
        for (p, d) in [(start, first * -1.0), (end, last)] {
            match paint.cap {
                Cap::Round => self.disk(p, radius)?,
                Cap::Square => {
                    let n = d.normal() * radius;
                    let q = p + d * radius;
                    self.polygon(&[p - n, q - n, q + n, p + n])?;
                }
                Cap::Butt => {}
            }
        }
        Ok(())
    }

    fn paint(
        &mut self,
        image: &mut RasterImage,
        color: Rgba,
        even_odd: bool,
    ) -> Result<(), ImageError> {
        if self.edges.is_empty() {
            return Ok(());
        }
        let width = image.width as usize;
        let height = image.height as usize;
        let (mut x0, mut y0, mut x1, mut y1) = (width, height, 0, 0);
        for e in &self.edges {
            x0 = x0.min(e.a.0.min(e.b.0).floor() as usize);
            y0 = y0.min(e.a.1.min(e.b.1).floor() as usize);
            x1 = x1.max(e.a.0.max(e.b.0).ceil() as usize).min(width);
            y1 = y1.max(e.a.1.max(e.b.1).ceil() as usize).min(height);
        }
        if x1 <= x0 || y1 <= y0 {
            return Ok(());
        }
        charge(
            &mut self.budget.work,
            (y1 - y0).saturating_mul(x1 - x0 + self.edges.len() * ROW_SAMPLES),
            MAX_WORK,
        )?;
        let mut coverage = vec![0u8; x1 - x0];
        let mut hits = Vec::new();
        for row in y0..y1 {
            coverage.fill(0);
            for sample in 0..ROW_SAMPLES {
                let y = row as f64 + (sample as f64 + 0.5) / ROW_SAMPLES as f64;
                hits.clear();
                for &Edge { a, b } in &self.edges {
                    // Half-open intervals count a vertex shared by two edges once.
                    if (a.1 <= y) == (b.1 <= y) {
                        continue;
                    }
                    let t = (y - a.1) / (b.1 - a.1);
                    let x = a.0 + (b.0 - a.0) * t;
                    let subpixel = ((x - x0 as f64) * SUBPIXELS as f64).round() as usize;
                    hits.push((
                        subpixel.min(coverage.len() * SUBPIXELS),
                        if b.1 > a.1 { 1 } else { -1 },
                    ));
                }
                let sorting = hits.len() * hits.len().max(1).ilog2() as usize;
                charge(&mut self.budget.work, sorting, MAX_WORK)?;
                hits.sort_unstable_by_key(|&(x, _)| x);
                let mut winding = 0i32;
                let mut left = 0;
                for &(right, change) in &hits {
                    let inside = if even_odd {
                        winding % 2 != 0
                    } else {
                        winding != 0
                    };
                    if inside && right > left {
                        let first = left / SUBPIXELS;
                        let end = right.div_ceil(SUBPIXELS);
                        charge(&mut self.budget.work, end - first, MAX_WORK)?;
                        for (i, area) in coverage[first..end].iter_mut().enumerate() {
                            let x = (first + i) * SUBPIXELS;
                            *area += (right.min(x + SUBPIXELS) - left.max(x)) as u8;
                        }
                    }
                    winding += change;
                    left = right;
                }
            }
            let offset = (row * width + x0) * 4;
            let (row_pixels, _) = image.pixels[offset..].as_chunks_mut::<4>();
            for (pixel, &area) in row_pixels.iter_mut().zip(&coverage) {
                if area == 0 {
                    continue;
                }
                let alpha = (u32::from(color[3]) * u32::from(area) + FULL / 2) / FULL;
                let bgra = [color[2], color[1], color[0], 255];
                for (dst, src) in pixel.iter_mut().zip(bgra) {
                    *dst = ((u32::from(src) * alpha + u32::from(*dst) * (255 - alpha) + 127) / 255)
                        as u8;
                }
            }
        }
        Ok(())
    }
}

pub(super) fn draw(
    image: &mut RasterImage,
    view: View,
    paths: &[Contour],
    paint: Paint,
    budget: &mut SvgBudget,
) -> Result<(), ImageError> {
    let mut outline = Outline {
        view,
        edges: Vec::new(),
        budget,
    };
    let fill = paint.fill.resolve(paint.current, paint.fill_opacity);
    if fill[3] != 0 {
        for path in paths {
            outline.polygon(&path.points)?;
        }
        outline.paint(image, fill, paint.even_odd)?;
    }
    let stroke = paint.stroke.resolve(paint.current, paint.stroke_opacity);
    if stroke[3] != 0 && paint.width > 0.0 {
        outline.edges.clear();
        for path in paths {
            outline.stroke(path, paint)?;
        }
        outline.paint(image, stroke, false)?;
    }
    Ok(())
}
