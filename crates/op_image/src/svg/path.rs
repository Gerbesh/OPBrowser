//! SVG path data, flattened to subpaths at the target raster scale.
use super::{ImageError, MAX_COMMANDS, MAX_POINTS, SvgBudget, View, charge, malformed};
use std::f64::consts::TAU;
use std::ops::{Add, Mul, Sub};

#[derive(Debug, Default, PartialEq, Clone, Copy)]
pub(super) struct Point(pub f64, pub f64);

impl Add for Point {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self(self.0 + b.0, self.1 + b.1)
    }
}
impl Sub for Point {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        Self(self.0 - b.0, self.1 - b.1)
    }
}
impl Mul<f64> for Point {
    type Output = Self;
    fn mul(self, b: f64) -> Self {
        Self(self.0 * b, self.1 * b)
    }
}
impl Point {
    pub fn length(self) -> f64 {
        self.0.hypot(self.1)
    }
    pub fn normal(self) -> Self {
        Self(-self.1, self.0)
    }
    pub fn cross(self, b: Self) -> f64 {
        self.0 * b.1 - self.1 * b.0
    }
}

#[derive(Default)]
pub(super) struct Contour {
    pub points: Vec<Point>,
    pub closed: bool,
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.0.first().copied()
    }

    fn skip(&mut self) {
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_whitespace() || c == b',')
        {
            self.0 = &self.0[1..];
        }
    }

    fn digits(&mut self) {
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.0 = &self.0[1..];
        }
    }

    fn sign(&mut self) {
        if matches!(self.peek(), Some(b'+' | b'-')) {
            self.0 = &self.0[1..];
        }
    }

    fn number(&mut self) -> Result<f64, ImageError> {
        self.skip();
        let start = self.0;
        self.sign();
        self.digits();
        if self.peek() == Some(b'.') {
            self.0 = &self.0[1..];
            self.digits();
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.0 = &self.0[1..];
            self.sign();
            self.digits();
        }
        let count = start.len() - self.0.len();
        if count > 64 {
            return Err(ImageError::TooLarge);
        }
        let number = std::str::from_utf8(&start[..count])
            .ok()
            .and_then(|s| s.parse::<f64>().ok())
            .ok_or_else(malformed)?;
        if !number.is_finite() || number.abs() > 1e8 {
            return Err(ImageError::TooLarge);
        }
        Ok(number)
    }

    // Arc flags are individual tokens even when followed by digits.
    fn flag(&mut self) -> Result<bool, ImageError> {
        self.skip();
        let Some(value @ (b'0' | b'1')) = self.peek() else {
            return Err(malformed());
        };
        self.0 = &self.0[1..];
        Ok(value == b'1')
    }

    fn point(&mut self, origin: Point) -> Result<Point, ImageError> {
        Ok(origin + Point(self.number()?, self.number()?))
    }
}

struct Builder<'a> {
    view: View,
    budget: &'a mut SvgBudget,
    contour: Contour,
}

impl Builder<'_> {
    fn add(&mut self, point: Point) -> Result<(), ImageError> {
        charge(&mut self.budget.points, 1, MAX_POINTS)?;
        self.view.map(point)?;
        self.contour.points.push(point);
        Ok(())
    }

    // A linear interpolant over each of n equal parameter intervals
    // deviates by at most max|f''| / (8 n²). Target 1/8 pixel.
    fn steps(&self, second_derivative: f64) -> Result<usize, ImageError> {
        let scale = self.view.scale.0.max(self.view.scale.1);
        let steps = (second_derivative * scale).sqrt().ceil();
        if !steps.is_finite() || steps > (MAX_POINTS - self.budget.points) as f64 {
            return Err(ImageError::TooLarge);
        }
        Ok((steps as usize).max(1))
    }

    fn cubic(&mut self, a: Point, b: Point, c: Point, d: Point) -> Result<(), ImageError> {
        let curvature = (a - b * 2.0 + c).length().max((b - c * 2.0 + d).length());
        let count = self.steps(6.0 * curvature)?;
        for i in 1..count {
            let t = i as f64 / count as f64;
            let u = 1.0 - t;
            self.add(
                a * (u * u * u) + b * (3.0 * u * u * t) + c * (3.0 * u * t * t) + d * (t * t * t),
            )?;
        }
        self.add(d)
    }

    fn arc(
        &mut self,
        a: Point,
        b: Point,
        radii: Point,
        rotation: f64,
        large: bool,
        sweep: bool,
    ) -> Result<(), ImageError> {
        if a == b {
            return Ok(());
        }
        let mut rx = radii.0.abs();
        let mut ry = radii.1.abs();
        if rx < 1e-10 || ry < 1e-10 {
            return self.add(b);
        }
        // In the unit circle frame the midpoint-to-center vector is
        // perpendicular to the half chord. Enlarge radii for long chords.
        let (sin, cos) = rotation.to_radians().sin_cos();
        let delta = (a - b) * 0.5;
        let mut chord = Point(
            (delta.0 * cos + delta.1 * sin) / rx,
            (delta.1 * cos - delta.0 * sin) / ry,
        );
        let length = chord.length();
        if length <= f64::EPSILON {
            return self.add(b);
        }
        let center = if length >= 1.0 {
            rx *= length;
            ry *= length;
            chord = chord * (1.0 / length);
            Point::default()
        } else {
            let sign = if large == sweep { 1.0 } else { -1.0 };
            chord.normal() * (sign * (1.0 - length * length).sqrt() / length)
        };
        let start = (chord.1 - center.1).atan2(chord.0 - center.0);
        let end = (-chord.1 - center.1).atan2(-chord.0 - center.0);
        let mut angle = (end - start).rem_euclid(TAU);
        if !sweep {
            angle -= TAU;
        }
        let count = self.steps(rx.max(ry) * angle * angle)?;
        for i in 1..count {
            let theta = start + angle * i as f64 / count as f64;
            let x = (center.0 + theta.cos()) * rx;
            let y = (center.1 + theta.sin()) * ry;
            self.add((a + b) * 0.5 + Point(x * cos - y * sin, x * sin + y * cos))?;
        }
        self.add(b)
    }
}

pub(super) fn parse(
    data: &str,
    view: View,
    budget: &mut SvgBudget,
) -> Result<Vec<Contour>, ImageError> {
    let mut reader = Reader(data.as_bytes());
    let mut builder = Builder {
        view,
        budget,
        contour: Contour::default(),
    };
    let mut contours = Vec::new();
    let mut current = Point::default();
    let mut command = None;
    let mut control = None;
    loop {
        reader.skip();
        let Some(next) = reader.peek() else { break };
        charge(&mut builder.budget.commands, 1, MAX_COMMANDS)?;
        if next.is_ascii_alphabetic() {
            command = Some(next);
            reader.0 = &reader.0[1..];
        }
        let raw = command.ok_or_else(malformed)?;
        let origin = if raw.is_ascii_lowercase() {
            current
        } else {
            Point::default()
        };
        let op = raw.to_ascii_uppercase();
        let reflected = |kind| match control {
            Some((previous, point)) if previous == kind => current * 2.0 - point,
            _ => current,
        };
        let mut next_control = None;
        if op != b'M' && builder.contour.points.is_empty() {
            if contours.is_empty() {
                return Err(malformed());
            }
            builder.add(current)?;
        }
        match op {
            b'M' => {
                if !builder.contour.points.is_empty() {
                    contours.push(std::mem::take(&mut builder.contour));
                }
                current = reader.point(origin)?;
                builder.add(current)?;
                command = Some(if raw == b'm' { b'l' } else { b'L' });
            }
            b'L' | b'H' | b'V' => {
                current = match op {
                    b'H' => Point(reader.number()? + origin.0, current.1),
                    b'V' => Point(current.0, reader.number()? + origin.1),
                    _ => reader.point(origin)?,
                };
                builder.add(current)?;
            }
            b'C' | b'S' => {
                let b = if op == b'C' {
                    reader.point(origin)?
                } else {
                    reflected(b'C')
                };
                let c = reader.point(origin)?;
                let end = reader.point(origin)?;
                builder.cubic(current, b, c, end)?;
                current = end;
                next_control = Some((b'C', c));
            }
            b'Q' | b'T' => {
                let q = if op == b'Q' {
                    reader.point(origin)?
                } else {
                    reflected(b'Q')
                };
                let end = reader.point(origin)?;
                builder.cubic(
                    current,
                    current + (q - current) * (2.0 / 3.0),
                    end + (q - end) * (2.0 / 3.0),
                    end,
                )?;
                current = end;
                next_control = Some((b'Q', q));
            }
            b'A' => {
                let radii = reader.point(Point::default())?;
                let rotation = reader.number()?;
                let large = reader.flag()?;
                let sweep = reader.flag()?;
                let end = reader.point(origin)?;
                builder.arc(current, end, radii, rotation, large, sweep)?;
                current = end;
            }
            b'Z' => {
                current = builder.contour.points[0];
                builder.contour.closed = true;
                contours.push(std::mem::take(&mut builder.contour));
                command = None;
            }
            _ => return Err(malformed()),
        }
        control = next_control;
    }
    if !builder.contour.points.is_empty() {
        contours.push(builder.contour);
    }
    Ok(contours)
}
