//! Bounded raster buffers; Windows WIC is used only as an infrastructure codec.

use std::fmt;

mod svg;
pub use svg::SvgBudget;

pub const MAX_ENCODED_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_PIXELS: u32 = 4 * 1024 * 1024;
pub const MAX_DIMENSION: u32 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntrinsicSize {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub ratio: Option<(u32, u32)>,
}

impl IntrinsicSize {
    pub const fn raster(width: u32, height: u32) -> Self {
        Self {
            width: Some(width),
            height: Some(height),
            ratio: Some((width, height)),
        }
    }
}

/// Top-down premultiplied BGRA, ready for GDI AlphaBlend. Fields stay validated.
#[derive(Debug, PartialEq, Eq)]
pub struct RasterImage {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    intrinsic: IntrinsicSize,
}

impl RasterImage {
    pub fn from_premultiplied_bgra(
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    ) -> Result<Self, ImageError> {
        let length = pixel_length(width, height, usize::MAX)?;
        if pixels.len() != length
            || pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[..3].iter().any(|c| *c > p[3]))
        {
            return Err(ImageError::InvalidPixels);
        }
        Ok(Self {
            width,
            height,
            pixels,
            intrinsic: IntrinsicSize::raster(width, height),
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }
    pub fn height(&self) -> u32 {
        self.height
    }
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    pub fn intrinsic_size(&self) -> IntrinsicSize {
        self.intrinsic
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ImageError {
    UnsupportedFormat,
    TooLarge,
    InvalidPixels,
    Decode(String),
}

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedFormat => write!(f, "unsupported raster format"),
            Self::TooLarge => write!(f, "image exceeds the byte/pixel budget"),
            Self::InvalidPixels => write!(f, "invalid premultiplied raster pixels"),
            Self::Decode(message) => write!(f, "image decode failed: {message}"),
        }
    }
}
impl std::error::Error for ImageError {}

fn pixel_length(width: u32, height: u32, budget: usize) -> Result<usize, ImageError> {
    let pixels = width.checked_mul(height).ok_or(ImageError::TooLarge)?;
    if width == 0
        || height == 0
        || width > MAX_DIMENSION
        || height > MAX_DIMENSION
        || pixels > MAX_PIXELS
    {
        return Err(ImageError::TooLarge);
    }
    let length = pixels as usize * 4;
    if length > budget {
        return Err(ImageError::TooLarge);
    }
    Ok(length)
}

fn looks_like_svg(bytes: &[u8]) -> bool {
    let Ok(source) = std::str::from_utf8(bytes) else {
        return false;
    };
    let head = &source[..source.floor_char_boundary(source.len().min(1024))];
    head.find("<svg").is_some_and(|index| {
        head[index + 4..]
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_whitespace() || matches!(ch, '>' | '/'))
    })
}

#[cfg(any(windows, test))]
fn looks_like_webp(bytes: &[u8]) -> bool {
    let Some(header) = bytes.first_chunk::<20>() else {
        return false;
    };
    if &header[..4] != b"RIFF"
        || &header[8..12] != b"WEBP"
        || !matches!(&header[12..16], b"VP8 " | b"VP8L" | b"VP8X")
    {
        return false;
    }
    // RIFF counts from its form type, including the first chunk's 8-byte header.
    let riff = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
    let chunk = u32::from_le_bytes(header[16..20].try_into().unwrap()) as usize;
    riff <= bytes.len() - 8 && chunk > 0 && chunk <= riff.saturating_sub(12)
}

pub fn decode(bytes: &[u8], pixel_budget: usize) -> Result<RasterImage, ImageError> {
    if bytes.len() > MAX_ENCODED_BYTES {
        return Err(ImageError::TooLarge);
    }
    if looks_like_svg(bytes) {
        return SvgBudget::default().decode(bytes, pixel_budget, [0, 0, 0, 255]);
    }
    #[cfg(windows)]
    {
        wic::decode(bytes, pixel_budget)
    }
    #[cfg(not(windows))]
    {
        let _ = pixel_budget;
        Err(ImageError::UnsupportedFormat)
    }
}

/// Convert one RGB color expressed in an embedded ICC source profile to
/// output sRGB using Windows Image Component's color-transform pipeline.
/// Profile loading is separately bounded by the caller.
pub fn convert_icc_rgb(profile: &[u8], rgb: [u8; 3]) -> Result<[u8; 3], ImageError> {
    if profile.is_empty() || profile.len() > 1024 * 1024 {
        return Err(ImageError::TooLarge);
    }
    #[cfg(windows)]
    {
        wic::convert_icc_rgb(profile, rgb)
    }
    #[cfg(not(windows))]
    {
        let _ = rgb;
        Err(ImageError::UnsupportedFormat)
    }
}

#[cfg(windows)]
mod wic {
    use super::*;
    use windows::Win32::Foundation::{
        E_OUTOFMEMORY, REGDB_E_CLASSNOTREG, WINCODEC_ERR_COMPONENTNOTFOUND,
    };
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::*;
    use windows::core::Interface;

    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    pub(super) fn convert_icc_rgb(profile: &[u8], rgb: [u8; 3]) -> Result<[u8; 3], ImageError> {
        let operation = || -> windows::core::Result<[u8; 3]> {
            unsafe {
                CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            }
            let _apartment = Apartment;
            unsafe {
                let factory: IWICImagingFactory =
                    CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
                let source_context = factory.CreateColorContext()?;
                source_context.InitializeFromMemory(profile)?;
                let destination = factory.CreateColorContext()?;
                destination.InitializeFromExifColorSpace(1)?;
                let pixel = [rgb[2], rgb[1], rgb[0], 255];
                let bitmap = factory.CreateBitmapFromMemory(
                    1,
                    1,
                    &GUID_WICPixelFormat32bppBGRA,
                    4,
                    &pixel,
                )?;
                let transform = factory.CreateColorTransformer()?;
                transform.Initialize(
                    &bitmap,
                    &source_context,
                    &destination,
                    &GUID_WICPixelFormat32bppBGRA,
                )?;
                let mut result = [0; 4];
                transform.CopyPixels(std::ptr::null(), 4, &mut result)?;
                Ok([result[2], result[1], result[0]])
            }
        };
        operation().map_err(|error| ImageError::Decode(error.to_string()))
    }

    pub(super) fn decode(bytes: &[u8], pixel_budget: usize) -> Result<RasterImage, ImageError> {
        let container = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            GUID_ContainerFormatPng
        } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
            GUID_ContainerFormatJpeg
        } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            GUID_ContainerFormatGif
        } else if bytes.starts_with(b"BM") {
            GUID_ContainerFormatBmp
        } else if looks_like_webp(bytes) {
            GUID_ContainerFormatWebp
        } else {
            return Err(ImageError::UnsupportedFormat);
        };
        let operation = || -> windows::core::Result<RasterImage> {
            // Balance each successful COM initialization, including S_FALSE.
            unsafe {
                CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            }
            let _apartment = Apartment;
            // COM objects are local to this call and drop before the apartment.
            // Input memory remains alive and unmodified until the decoder drops.
            unsafe {
                let factory: IWICImagingFactory =
                    CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
                let stream = factory.CreateStream()?;
                stream.InitializeFromMemory(bytes)?;
                // WebP is optional. Pin its Microsoft decoder so a missing
                // component cannot trigger discovery of third-party codecs.
                let decoder = if container == GUID_ContainerFormatWebp {
                    CoCreateInstance(&CLSID_WICWebpDecoder, None, CLSCTX_INPROC_SERVER)?
                } else {
                    factory.CreateDecoder(&container, &GUID_VendorMicrosoft)?
                };
                decoder.Initialize(&stream, WICDecodeMetadataCacheOnDemand)?;
                let frame = decoder.GetFrame(0)?;
                let (mut width, mut height) = (0, 0);
                frame.GetSize(&mut width, &mut height)?;
                // Size/budget validation happens before allocating or copying pixels.
                let length = match pixel_length(width, height, pixel_budget) {
                    Ok(length) => length,
                    Err(_) => {
                        return Err(windows::core::Error::from_hresult(E_OUTOFMEMORY));
                    }
                };
                // WIC does not implicitly apply embedded ICC profiles when
                // converting frame pixels to PBGRA. Explicitly transform the
                // embedded source space to the display's sRGB target first.
                // Unprofiled images and unsupported/corrupt profiles keep the
                // normal decode path instead of making the image disappear.
                let mut actual = 0u32;
                let count_status = frame.GetColorContexts(&mut [], &mut actual);
                let mut contexts = (0..actual.min(8))
                    .filter_map(|_| factory.CreateColorContext().ok().map(Some))
                    .collect::<Vec<_>>();
                let color_context_status = if count_status.is_ok() && !contexts.is_empty() {
                    frame.GetColorContexts(&mut contexts, &mut actual)
                } else {
                    count_status
                };

                let profiled_source = if color_context_status.is_ok() && actual > 0 {
                    contexts
                        .into_iter()
                        .flatten()
                        .find(|context| {
                            context
                                .GetType()
                                .is_ok_and(|kind| kind == WICColorContextProfile)
                        })
                        .and_then(|source_context| {
                            let destination = factory.CreateColorContext().ok()?;
                            destination.InitializeFromExifColorSpace(1).ok()?;
                            let transformed = factory.CreateColorTransformer().ok()?;
                            transformed
                                .Initialize(
                                    &frame,
                                    &source_context,
                                    &destination,
                                    &GUID_WICPixelFormat32bppBGRA,
                                )
                                .ok()?;
                            Some(transformed)
                        })
                } else {
                    None
                };
                let converter = factory.CreateFormatConverter()?;
                let source: IWICBitmapSource = if let Some(transform) = profiled_source {
                    transform.cast()?
                } else {
                    frame.cast()?
                };
                converter.Initialize(
                    &source,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeCustom,
                )?;
                let mut pixels = vec![0; length];
                converter.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
                Ok(RasterImage {
                    width,
                    height,
                    pixels,
                    intrinsic: IntrinsicSize::raster(width, height),
                })
            }
        };
        operation().map_err(|error| match error.code() {
            E_OUTOFMEMORY => ImageError::TooLarge,
            REGDB_E_CLASSNOTREG | WINCODEC_ERR_COMPONENTNOTFOUND
                if container == GUID_ContainerFormatWebp =>
            {
                ImageError::UnsupportedFormat
            }
            _ => ImageError::Decode(error.to_string()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Self-generated two-pixel lossy WebP.
    const WEBP: &[u8] = b"RIFF\x32\0\0\0WEBPVP8 \x26\0\0\0\
        \xd0\x01\0\x9d\x01\x2a\x02\0\x01\0\x01\x40\x26\x25\x94\x02\x74\x01\x0e\
        \xfe\x03\xc8\0\0\xfd\xc4\x25\xb2\xc4\x17\x60\xcb\x6d\x8a\x4f\x2a\x80\0";

    #[test]
    fn webp_requires_a_bounded_riff_and_known_first_chunk() {
        assert!(looks_like_webp(WEBP));
        for end in 0..WEBP.len() {
            assert!(!looks_like_webp(&WEBP[..end]));
        }
        for index in [0, 4, 8, 12, 16] {
            let mut damaged = WEBP.to_vec();
            damaged[index] = 0xff;
            assert!(!looks_like_webp(&damaged));
        }
        let mut extended = WEBP.to_vec();
        extended[15] = b'X';
        assert!(looks_like_webp(&extended));
    }

    #[test]
    #[cfg(windows)]
    fn optional_webp_codec_obeys_the_pixel_budget() {
        let image = match decode(WEBP, 8) {
            Err(ImageError::UnsupportedFormat) => return,
            result => result.unwrap(),
        };
        assert_eq!((image.width(), image.height()), (2, 1));
        assert_eq!(image.pixels().len(), 8);
        assert_eq!(decode(WEBP, 7), Err(ImageError::TooLarge));
    }

    #[test]
    #[cfg(windows)]
    fn standalone_icc_colors_transform_to_output_srgb() {
        let path =
            std::path::Path::new("../../target/compat-wpt/css/css-color/support/swapped.icc");
        if !path.is_file() {
            return;
        }
        let bytes = std::fs::read(path).unwrap();
        assert_eq!(convert_icc_rgb(&bytes, [153, 0, 0]).unwrap(), [0, 153, 0]);
        assert_eq!(convert_icc_rgb(&bytes, [0, 153, 0]).unwrap(), [153, 0, 0]);
        assert!(convert_icc_rgb(&[0, 1, 2, 3], [153, 0, 0]).is_err());
    }

    #[test]
    #[cfg(windows)]
    fn embedded_icc_png_uses_profile_when_wpt_fixtures_are_available() {
        // The pinned upstream fixtures live in ignored target/compat-wpt.
        // CI without that checkout still runs the decoder's built-in tests.
        let root = "../../target/compat-wpt/css/css-color/support/";
        let profiled = std::path::Path::new(root).join("swap-990000-iCCP.png");
        let srgb = std::path::Path::new(root).join("009900-sRGB.png");
        if !profiled.is_file() || !srgb.is_file() {
            return;
        }
        for path in [&profiled, &srgb] {
            let image = decode(&std::fs::read(path).unwrap(), 200 * 200 * 4).unwrap();
            assert_eq!((image.width(), image.height()), (200, 200));
            let color = &image.pixels()[..4];
            assert_eq!(color, &[0, 153, 0, 255], "{}", path.display());
        }
    }

    #[test]
    #[cfg(windows)]
    fn decodes_builtin_formats_and_premultiplied_png_without_unbounded_pixels() {
        let png = include_bytes!("../../../examples/images/colors.png");
        let image = decode(png, 16).unwrap();
        assert_eq!((image.width(), image.height()), (2, 2));
        assert_eq!(
            image.pixels(),
            [0, 0, 255, 255, 0, 255, 0, 255, 128, 0, 0, 128, 0, 0, 0, 0]
        );
        for bytes in [
            include_bytes!("../../../examples/images/colors.jpg").as_slice(),
            include_bytes!("../../../examples/images/colors.gif").as_slice(),
            include_bytes!("../../../examples/images/colors.bmp").as_slice(),
        ] {
            let image = decode(bytes, 16).unwrap();
            assert_eq!((image.width(), image.height()), (2, 2));
            assert_eq!(image.pixels().len(), 16);
        }
        assert_eq!(decode(png, 15), Err(ImageError::TooLarge));
        assert_eq!(
            decode(
                include_bytes!("../../../examples/images/oversized.png"),
                usize::MAX
            ),
            Err(ImageError::TooLarge)
        );
        assert!(decode(&png[..16], 100).is_err());
    }

    #[test]
    fn decodes_bounded_svg_rects_and_preserves_intrinsic_metadata() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="50" height="25" viewBox="0 0 1000 1000">
            <rect fill="#ff00ff" x="0" y="0" width="1000" height="1000"/>
        </svg>"##;
        let image = decode(svg, 50 * 25 * 4).unwrap();
        assert_eq!((image.width(), image.height()), (50, 25));
        assert_eq!(
            image.intrinsic_size(),
            IntrinsicSize {
                width: Some(50),
                height: Some(25),
                ratio: Some((50, 25)),
            }
        );
        assert_eq!(&image.pixels()[..4], &[255, 0, 255, 255]);

        let ratio_only =
            br#"<svg viewBox="0 0 1000 500"><rect fill="blue" width="100%" height="100%"/></svg>"#;
        let image = decode(ratio_only, 300 * 150 * 4).unwrap();
        assert_eq!((image.width(), image.height()), (300, 150));
        assert_eq!(
            image.intrinsic_size(),
            IntrinsicSize {
                width: None,
                height: None,
                ratio: Some((10_000_000, 5_000_000)),
            }
        );
        assert_eq!(&image.pixels()[..4], &[255, 0, 0, 255]);

        let no_ratio = br#"<svg height="25"><rect fill="aqua" width="100%" height="100%"/></svg>"#;
        let image = decode(no_ratio, 300 * 25 * 4).unwrap();
        assert_eq!((image.width(), image.height()), (300, 25));
        assert_eq!(
            image.intrinsic_size(),
            IntrinsicSize {
                width: None,
                height: Some(25),
                ratio: None,
            }
        );
    }

    #[test]
    fn rejects_bad_raster_shapes_and_premultiplication() {
        assert_eq!(
            pixel_length(4096, 4096, usize::MAX),
            Err(ImageError::TooLarge)
        );
        assert_eq!(pixel_length(1, 1, 3), Err(ImageError::TooLarge));
        assert!(RasterImage::from_premultiplied_bgra(0, 1, vec![]).is_err());
        assert!(RasterImage::from_premultiplied_bgra(1, 1, vec![0; 3]).is_err());
        assert!(RasterImage::from_premultiplied_bgra(1, 1, vec![255, 0, 0, 128]).is_err());
        assert!(RasterImage::from_premultiplied_bgra(1, 1, vec![0, 0, 128, 128]).is_ok());
    }
}
