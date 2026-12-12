//! Single-layer alpha masks for small generated icons. Source rasters belong
//! to the page. A layout pass can share tinted results between matching links.
use op_css::{CssColor, MaskSize};
use op_image::RasterImage;
use std::collections::HashMap;
use std::sync::Arc;

const MAX_SIDE: i32 = 512;
const MAX_TINTED_PIXELS: usize = 1024 * 1024;
const MAX_VARIANTS: usize = 512;

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct Key {
    source: usize,
    width: i32,
    height: i32,
    rgba: [u8; 4],
    size: MaskSize,
}

#[derive(Default)]
pub(super) struct MaskCache {
    rendered: HashMap<Key, Arc<RasterImage>>,
    pixels: usize,
}

impl MaskCache {
    pub(super) fn tint(
        &mut self,
        image: &Arc<RasterImage>,
        width: i32,
        height: i32,
        color: CssColor,
        size: MaskSize,
    ) -> Option<Arc<RasterImage>> {
        if color.alpha == 0 || !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height)
        {
            return None;
        }
        let key = Key {
            // The input map retains the source Arc throughout this layout pass.
            source: Arc::as_ptr(image) as usize,
            width,
            height,
            rgba: [color.red, color.green, color.blue, color.alpha],
            size,
        };
        if let Some(hit) = self.rendered.get(&key) {
            return Some(Arc::clone(hit));
        }
        let count = width as usize * height as usize;
        if self.rendered.len() >= MAX_VARIANTS || count > MAX_TINTED_PIXELS - self.pixels {
            return None;
        }

        let sx = f64::from(width) / f64::from(image.width());
        let sy = f64::from(height) / f64::from(image.height());
        let scale = match size {
            MaskSize::Auto => 1.0,
            MaskSize::Contain => sx.min(sy),
            MaskSize::Cover => sx.max(sy),
        };
        let mut pixels = Vec::with_capacity(4 * count);
        for y in 0..height {
            for x in 0..width {
                let coverage = alpha_at(
                    image,
                    (f64::from(x) + 0.5) / scale,
                    (f64::from(y) + 0.5) / scale,
                );
                let a = (coverage * f64::from(color.alpha) / 255.0).round() as u8;
                let premultiply = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
                pixels.extend_from_slice(&[
                    premultiply(color.blue),
                    premultiply(color.green),
                    premultiply(color.red),
                    a,
                ]);
            }
        }
        let rendered = Arc::new(
            RasterImage::from_premultiplied_bgra(width as u32, height as u32, pixels).ok()?,
        );
        self.pixels += count;
        self.rendered.insert(key, Arc::clone(&rendered));
        Some(rendered)
    }
}

// Pixel centers, with the first tile anchored at the top left. Sample alpha
// only: a black SVG path is just as opaque as a white one.
fn alpha_at(image: &RasterImage, x: f64, y: f64) -> f64 {
    let width = image.width() as usize;
    let height = image.height() as usize;
    if x >= width as f64 || y >= height as f64 {
        return 0.0;
    }
    let x = (x - 0.5).max(0.0);
    let y = (y - 0.5).max(0.0);
    let (left, top) = (x as usize, y as usize);
    let (right, bottom) = ((left + 1).min(width - 1), (top + 1).min(height - 1));
    let at = |u, v| f64::from(image.pixels()[(v * width + u) * 4 + 3]);
    let row = |v| at(left, v) * (1.0 - x.fract()) + at(right, v) * x.fract();
    row(top) * (1.0 - y.fract()) + row(bottom) * y.fract()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_masks_use_coverage_not_rgb_and_share_equal_tints() {
        let image = Arc::new(
            RasterImage::from_premultiplied_bgra(2, 1, vec![0, 0, 0, 255, 128, 128, 128, 128])
                .unwrap(),
        );
        let mut cache = MaskCache::default();
        let red = CssColor {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 128,
        };
        let tinted = cache.tint(&image, 2, 1, red, MaskSize::Auto).unwrap();
        assert_eq!(tinted.pixels(), &[0, 0, 128, 128, 0, 0, 64, 64]);
        let second = cache.tint(&image, 2, 1, red, MaskSize::Auto).unwrap();
        assert!(Arc::ptr_eq(&tinted, &second));
        let white = cache
            .tint(&image, 2, 1, CssColor::WHITE, MaskSize::Auto)
            .unwrap();
        assert_eq!(white.pixels(), &[255, 255, 255, 255, 128, 128, 128, 128]);
        assert_eq!(cache.pixels, 4);
    }

    #[test]
    fn scale_preserves_aspect_and_limits_work_before_allocation() {
        let image = Arc::new(RasterImage::from_premultiplied_bgra(2, 1, vec![255; 8]).unwrap());
        let mut cache = MaskCache::default();
        let fit = cache
            .tint(&image, 2, 2, CssColor::WHITE, MaskSize::Contain)
            .unwrap();
        assert_eq!(&fit.pixels()[8..], &[0; 8]);
        let cover = cache
            .tint(&image, 2, 2, CssColor::WHITE, MaskSize::Cover)
            .unwrap();
        assert_eq!(cover.pixels(), &[255; 16]);
        assert!(
            cache
                .tint(&image, i32::MAX, 1, CssColor::WHITE, MaskSize::Auto)
                .is_none()
        );
        cache.pixels = MAX_TINTED_PIXELS;
        assert!(
            cache
                .tint(&image, 2, 2, CssColor::BLACK, MaskSize::Cover)
                .is_none()
        );
        assert!(
            cache
                .tint(&image, 2, 2, CssColor::WHITE, MaskSize::Cover)
                .is_some()
        );
    }
}
