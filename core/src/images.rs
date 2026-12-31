//! The images in a message's text: fetched from the web, read from an inline image's (`cid:`)
//! attachment, or decoded from the HTML itself (a `data:` URL), and made pixels to draw. Only an
//! approved sender's mail, or my own, may load any (`Store::remote_content`, which whoever shows it
//! asks first).
//!
//! What's in mail isn't trusted: how much is read and how big an image is decoded are limited, and
//! an SVG reaches for nothing outside itself. One wider than it can be drawn is made that wide as
//! it loads: a phone's photo is 24 or 48 megapixels.
//!
//! Square images as big as a setting or smaller (`small_squares`: Settings' Reading, or an
//! image's menu) are left out: a newsletter's social icons, the links around them with them
//! (`rich::is_small_square`).

mod public;
mod svg;

use std::borrow::Cow;
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use image::error::{LimitError, LimitErrorKind};
use image::metadata::Orientation;
use image::{
    DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader, ImageResult, RgbaImage,
};

use crate::store::Store;
use crate::{LogErr as _, debug_log, rich};

/// Where an image comes from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ImageRequest {
    /// An `http(s)` URL.
    Web(Arc<str>),
    /// A file: an inline image's attachment, downloaded.
    File(Arc<Path>),
    /// A `data:` URL: the image written into the message's HTML.
    Data(Arc<str>),
}

impl ImageRequest {
    /// What it's from, for the log.
    fn describe(&self) -> String {
        match self {
            ImageRequest::Web(url) | ImageRequest::Data(url) => short(url).into_owned(),
            ImageRequest::File(path) => path.display().to_string(),
        }
    }
}

/// A URL's server (`https://example.com/a/b?c` → `example.com`), or the URL if it has none.
fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    // Past any user name and password.
    host.rsplit_once('@').map_or(host, |(_, host)| host)
}

/// An image's source as the log has it: a `data:` URL (the whole image, often thousands of
/// characters) cut after its first few, with how long it is.
pub fn short(source: &str) -> Cow<'_, str> {
    const KEPT: usize = 40;
    let data = rich::strip_start(source, "data:").is_some();
    match source.char_indices().nth(KEPT) {
        Some((cut, _)) if data => {
            Cow::Owned(format!("{}… ({} bytes)", &source[..cut], source.len()))
        }
        _ => Cow::Borrowed(source),
    }
}

/// The bytes of a `data:` URL, decoded as a browser does (base64 or percent-encoded).
fn decode_data_url(url: &str) -> anyhow::Result<Vec<u8>> {
    let url = data_url::DataUrl::process(url).map_err(|error| anyhow::anyhow!("{error}"))?;
    let mut bytes = Vec::new();
    url.decode(|chunk| {
        if chunk.len() > LARGEST as usize - bytes.len() {
            return Err(());
        }
        bytes.extend_from_slice(chunk);
        Ok(())
    })
    .map_err(|_| anyhow::anyhow!("invalid or oversized data URL"))?;
    Ok(bytes)
}

/// The image's bytes as they came: fetched again from the web (it waits for them: call it off
/// the main thread), read from its file, or decoded from its `data:` URL. What a right-click on
/// a drawn image saves or takes for a picture (`email_view/image_menu.rs`).
pub fn bytes(request: &ImageRequest) -> anyhow::Result<Vec<u8>> {
    match request {
        ImageRequest::Web(url) => fetch(url),
        ImageRequest::File(path) => read_file(path),
        ImageRequest::Data(url) => decode_data_url(url),
    }
}

/// The name an image is saved under: its file's (an inline image's attachment), the last part of
/// its URL's path (`https://example.com/a/hero.png?w=600` → `hero.png`), or `image`. An
/// extension for what `bytes` are follows a name with no image's extension (`photo` →
/// `photo.jpg`). Made to stay inside a folder as it's saved (`attachments::save_bytes`).
pub fn file_name(request: &ImageRequest, bytes: &[u8]) -> String {
    let name = match request {
        ImageRequest::File(path) => path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned()),
        ImageRequest::Web(url) => {
            let path = url.split_once("://").map_or("", |(_, rest)| rest);
            let path = path.split(['?', '#']).next().unwrap_or_default();
            (path.split_once('/'))
                .and_then(|(_, path)| path.rsplit('/').next())
                .map(percent_decoded)
        }
        ImageRequest::Data(_) => None,
    };
    let name = name
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "image".to_string());
    let has_extension = (name.rsplit_once('.'))
        .is_some_and(|(stem, extension)| !stem.is_empty() && is_image_extension(extension));
    match format_of(bytes).map(extension) {
        Some(extension) if !has_extension => format!("{name}.{extension}"),
        _ => name,
    }
}

/// `%20` and the like decoded (a URL's path), what isn't UTF-8 replaced.
pub(crate) fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = (bytes.get(at + 1..at + 3))
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match (bytes[at], hex) {
            (b'%', Some(byte)) => {
                decoded.push(byte);
                at += 3;
            }
            (byte, _) => {
                decoded.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy_owned(decoded)
}

/// What kinds of image there are, as `format_of` tells them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Png,
    Jpeg,
    Gif,
    Webp,
    Bmp,
    Tiff,
    Ico,
    Svg,
}

/// The extension a file of `format` has.
fn extension(format: Format) -> &'static str {
    match format {
        Format::Png => "png",
        Format::Jpeg => "jpg",
        Format::Gif => "gif",
        Format::Webp => "webp",
        Format::Bmp => "bmp",
        Format::Tiff => "tiff",
        Format::Ico => "ico",
        Format::Svg => "svg",
    }
}

/// Whether a file whose name ends with `extension` is an image, SVGs among them.
pub fn is_image_extension(extension: &str) -> bool {
    const IMAGES: [&str; 15] = [
        "png", "jpg", "jpeg", "jpe", "jfif", "gif", "webp", "bmp", "tif", "tiff", "ico", "svg",
        "heic", "heif", "avif",
    ];
    IMAGES
        .iter()
        .any(|image| image.eq_ignore_ascii_case(extension))
}

/// An image to draw: its pixels, and how big it is as it came.
pub struct Picture {
    /// No wider than was asked.
    pub pixels: RgbaImage,
    /// Its width and height as it came, upright, its pixels as the page's (as a browser has
    /// them): what it's laid out by, and what tells a tracking pixel.
    pub natural: (u32, u32),
}

/// Loads an image to draw at most `widest` pixels across: its bytes (`bytes`), decoded. It waits
/// for them: call it off the main thread. Logged either way; or why it isn't loaded.
pub fn load(source: &ImageRequest, widest: u32) -> Result<Picture, String> {
    let result = bytes(source).and_then(|bytes| decode(&bytes, widest));
    match result {
        Ok(loaded) => {
            let (width, height) = loaded.natural;
            let drawn = loaded.pixels.dimensions();
            let narrowed = if drawn.0 == width {
                String::new()
            } else {
                format!(", drawn from {}×{}", drawn.0, drawn.1)
            };
            debug_log(format_args!(
                "loaded image {}: {width}×{height}{narrowed}",
                source.describe(),
            ));
            Ok(loaded)
        }
        Err(error) => {
            let error = format!("{error:#}");
            debug_log(format_args!(
                "failed to load image {}: {error}",
                source.describe()
            ));
            // The log file has the server alone: a remote image's URL often says who it was
            // sent to (a tracking pixel's).
            let (from, said) = match source {
                ImageRequest::Web(url) => {
                    let host = host(url);
                    (host.to_string(), error.replace(url.as_ref(), host))
                }
                ImageRequest::Data(_) => ("a data: URL".to_string(), error.clone()),
                ImageRequest::File(_) => ("an attachment".to_string(), error.clone()),
            };
            crate::app_log::write(
                log::Level::Warn,
                "images",
                &format_args!("failed to load an image from {from}: {said}"),
            );
            Err(error)
        }
    }
}

/// How long an image may take to come, all of it.
const TIMEOUT: Duration = Duration::from_secs(20);
/// The most an image may be, in bytes.
const LARGEST: u64 = 25 * 1024 * 1024;

/// Fetches nothing but the image: no cookies, no referrer, a browser's user agent (as Apple
/// Mail's web view says it), its redirects followed, and never from the local network
/// (`images/public.rs`). It waits for it, which is fine on
/// Grand Central Dispatch's threads (gpui's background ones: it makes more while some wait).
fn fetch(url: &str) -> anyhow::Result<Vec<u8>> {
    anyhow::ensure!(
        !crate::off_screen(),
        "no network while the UI's tested off screen"
    );
    static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| agent(false));
    read_limited(AGENT.get(url).call()?.into_body().into_reader(), LARGEST)
}

/// `fetch`, over HTTPS only, its redirects too, and `largest` bytes at most: a company's logo
/// (`logos.rs`).
pub(crate) fn fetch_https(url: &str, largest: u64) -> anyhow::Result<Vec<u8>> {
    anyhow::ensure!(
        !crate::off_screen(),
        "no network while the UI's tested off screen"
    );
    static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| agent(true));
    read_limited(AGENT.get(url).call()?.into_body().into_reader(), largest)
}

fn agent(https_only: bool) -> ureq::Agent {
    agent_with(https_only, public::Public::default())
}

fn agent_with(
    https_only: bool,
    resolver: impl ureq::unversioned::resolver::Resolver,
) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    let config = ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(https_only)
        .timeout_global(Some(TIMEOUT))
        .user_agent(
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 \
             (KHTML, like Gecko)",
        )
        .build();
    let connector = ureq::unversioned::transport::DefaultConnector::default();
    ureq::Agent::with_parts(config, connector, resolver)
}

/// Whether `error` is that what was asked for is on the local network: it's never fetched.
pub(crate) fn is_local(error: &anyhow::Error) -> bool {
    match error.downcast_ref::<ureq::Error>() {
        Some(ureq::Error::Other(error)) => error.is::<public::Local>(),
        _ => false,
    }
}

pub fn read_file(path: &Path) -> anyhow::Result<Vec<u8>> {
    read_limited(std::fs::File::open(path)?, LARGEST)
}

fn read_limited(reader: impl Read, largest: u64) -> anyhow::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(largest + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > largest {
        return Err(TooBig(largest).into());
    }
    Ok(bytes)
}

/// More bytes than are read: it's no smaller the next time.
#[derive(Debug)]
pub(crate) struct TooBig(u64);

impl std::fmt::Display for TooBig {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "larger than {} bytes", self.0)
    }
}

impl std::error::Error for TooBig {}

const MAX_SIDE: u32 = 8192;
/// A 48-megapixel phone camera's photo (8064×6048) and a little more.
const MAX_PIXELS: u64 = 50 * 1024 * 1024;
/// Decoded whole before it's made smaller: 8-bit RGBA at the most pixels, or fewer at 16 bits a
/// channel.
const MAX_BYTES: u64 = MAX_PIXELS * 4;

/// What the image crate may decode: no side longer than `MAX_SIDE`, nothing bigger than
/// `MAX_BYTES` (`decoder` checks how many pixels, once it's read them).
fn limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_BYTES);
    limits
}

/// Whether an image that big may be decoded: a small file can say it's a billion pixels.
pub(crate) fn check_size(width: u32, height: u32) -> anyhow::Result<()> {
    anyhow::ensure!(
        (1..=MAX_SIDE).contains(&width)
            && (1..=MAX_SIDE).contains(&height)
            && u64::from(width) * u64::from(height) <= MAX_PIXELS,
        "invalid image size"
    );
    Ok(())
}

/// The size an image `width` × `height` is drawn from: no wider than `widest`, its shape kept,
/// at least a pixel high.
fn narrowed(width: u32, height: u32, widest: u32) -> (u32, u32) {
    if width <= widest {
        return (width, height);
    }
    let height = (u64::from(height) * u64::from(widest) + u64::from(width) / 2) / u64::from(width);
    (widest, (height as u32).max(1))
}

/// Reads the image in `bytes` (its first frame), its size checked first, and how it's turned
/// upright; none too big, whoever sent it.
pub(crate) fn decoder(bytes: &[u8]) -> ImageResult<(impl ImageDecoder + '_, Orientation)> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    reader.limits(limits());
    let mut decoder = reader.into_decoder()?;
    let (width, height) = decoder.dimensions();
    if check_size(width, height).is_err() || decoder.total_bytes() > MAX_BYTES {
        let kind = LimitErrorKind::DimensionError;
        return Err(ImageError::Limits(LimitError::from_kind(kind)));
    }
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    Ok((decoder, orientation))
}

/// Held while something big is decoded or an SVG drawn: a message may have dozens, and each can
/// take hundreds of megabytes.
fn one_at_a_time() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An image this big, decoded, waits for the others that are (`one_at_a_time`), in bytes.
const BIG: u64 = 32 * 1024 * 1024;

/// Sheets paint frame zero. Decode only that frame and bound the expanded pixel buffer.
fn decode(bytes: &[u8], widest: u32) -> anyhow::Result<Picture> {
    let (pixels, natural) = match format_of(bytes) {
        None => anyhow::bail!("not an image"),
        Some(Format::Svg) => render_svg(bytes, widest)?,
        Some(_) => {
            let (decoder, orientation) = decoder(bytes)?;
            let (width, height) = decoder.dimensions();
            let _one = (decoder.total_bytes() > BIG).then(one_at_a_time);
            let mut image = DynamicImage::from_decoder(decoder)?;
            // Its sides as it's shown, upright.
            let turned = matches!(
                orientation,
                Orientation::Rotate90
                    | Orientation::Rotate270
                    | Orientation::Rotate90FlipH
                    | Orientation::Rotate270FlipH
            );
            let natural = if turned {
                (height, width)
            } else {
                (width, height)
            };
            let drawn = narrowed(natural.0, natural.1, widest);
            if drawn != natural {
                // Made smaller before it's turned upright, which copies it. Each pixel the
                // average of those it covers: a filter's resize holds the image again as floats.
                let (width, height) = if turned { (drawn.1, drawn.0) } else { drawn };
                image = image.thumbnail_exact(width, height);
            }
            image.apply_orientation(orientation);
            (image.into_rgba8(), natural)
        }
    };
    Ok(Picture { pixels, natural })
}

/// How wide an SVG is drawn to be opened in the browser, at most.
const WIDEST_OPENED: u32 = 4096;

/// The image in `bytes` as a file a browser can't run anything of, and its extension: as it
/// came, by what it starts with, whatever its name was; an SVG drawn, as a PNG, as a browser
/// runs its scripts.
pub fn inert(bytes: Vec<u8>) -> anyhow::Result<(Vec<u8>, &'static str)> {
    match format_of(&bytes) {
        None => anyhow::bail!("it isn't an image"),
        Some(Format::Svg) => {
            let drawn = decode(&bytes, WIDEST_OPENED)?;
            let mut png = Cursor::new(Vec::new());
            drawn.pixels.write_to(&mut png, ImageFormat::Png)?;
            Ok((png.into_inner(), "png"))
        }
        Some(format) => Ok((bytes, extension(format))),
    }
}

/// An SVG drawn no wider than `widest`, and its own size (`svg.rs`: within bounds, and nothing
/// from outside it).
fn render_svg(bytes: &[u8], widest: u32) -> anyhow::Result<(RgbaImage, (u32, u32))> {
    use resvg::tiny_skia::{Pixmap, Transform};
    let _one = one_at_a_time();
    svg::on_a_stack(|| {
        let tree = svg::read(bytes)?;
        let size = tree.size().to_int_size();
        let (width, height) = (size.width(), size.height());
        check_size(width, height)?;
        let (drawn_width, drawn_height) = narrowed(width, height, widest);
        let mut pixmap = Pixmap::new(drawn_width, drawn_height)
            .ok_or_else(|| anyhow::anyhow!("invalid SVG size"))?;
        let place = Transform::from_scale(
            drawn_width as f32 / width as f32,
            drawn_height as f32 / height as f32,
        );
        svg::draw(&tree, place, &mut pixmap)?;
        let mut image = RgbaImage::new(drawn_width, drawn_height);
        for (out, pixel) in image.pixels_mut().zip(pixmap.pixels()) {
            let color = pixel.demultiply();
            *out = image::Rgba([color.red(), color.green(), color.blue(), color.alpha()]);
        }
        Ok((image, (width, height)))
    })
}

/// The SVG in `bytes` in the middle of a white square `side` pixels across, as big as fits: a
/// company's logo (`logos.rs`), drawn at that size whatever its own is, which many don't say.
pub(crate) fn svg_on_white(bytes: &[u8], side: u32) -> anyhow::Result<RgbaImage> {
    use resvg::tiny_skia::{Color, Pixmap, Transform};
    let _one = one_at_a_time();
    svg::on_a_stack(|| {
        let tree = svg::read(bytes)?;
        let (width, height) = (tree.size().width(), tree.size().height());
        let mut pixmap = Pixmap::new(side, side).ok_or_else(|| anyhow::anyhow!("no size"))?;
        pixmap.fill(Color::WHITE);
        let across = side as f32;
        let scale = across / width.max(height);
        let place = Transform::from_scale(scale, scale).post_translate(
            (across - width * scale) / 2.,
            (across - height * scale) / 2.,
        );
        svg::draw(&tree, place, &mut pixmap)?;
        // On white, no pixel is see-through: as they are, they're straight colors.
        RgbaImage::from_raw(side, side, pixmap.take()).ok_or_else(|| anyhow::anyhow!("no pixels"))
    })
}

/// What kind of image `bytes` are, by how they start (a server's Content-Type is often wrong).
fn format_of(bytes: &[u8]) -> Option<Format> {
    let starts = |prefix: &[u8]| bytes.starts_with(prefix);
    if starts(b"\x89PNG\r\n\x1a\n") {
        Some(Format::Png)
    } else if starts(b"\xff\xd8\xff") {
        Some(Format::Jpeg)
    } else if starts(b"GIF87a") || starts(b"GIF89a") {
        Some(Format::Gif)
    } else if starts(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some(Format::Webp)
    } else if starts(b"BM") {
        Some(Format::Bmp)
    } else if starts(b"II*\0") || starts(b"MM\0*") {
        Some(Format::Tiff)
    } else if starts(b"\0\0\x01\0") {
        Some(Format::Ico)
    } else {
        let text = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_lowercase();
        text.contains("<svg").then_some(Format::Svg)
    }
}

/// The setting square images are left out up to (`small_squares`), in pixels; kept on the server
/// with the others that aren't the Mac's (`store::records::SETTINGS`).
pub const SMALL_SQUARES_SETTING: &str = "small_squares";

/// Up to how big square images are left out where nothing's set: most social networks' icons in
/// mail are 14 to 32 pixels; a shop's product pictures, from 40.
pub const SMALL_SQUARES: u32 = 32;

/// Up to how big, in pixels, square images are left out of a message's text, 0 for none:
/// `SMALL_SQUARES` where nothing's set, or it isn't a number.
pub fn small_squares(store: &Store) -> u32 {
    let setting = store.setting(SMALL_SQUARES_SETTING);
    let setting = (setting.log_err("read up to how big square images are left out")).flatten();
    let limit = setting.and_then(|limit| limit.trim().parse::<u32>().ok());
    limit.map_or(SMALL_SQUARES, |limit| limit.min(rich::MOST_SMALL_SQUARE))
}

/// Leaves square images out up to `limit` pixels from now on (at most `rich::MOST_SMALL_SQUARE`).
pub fn set_small_squares(limit: u32, store: &Store) {
    store
        .set_setting(SMALL_SQUARES_SETTING, &limit.to_string())
        .log_err("save up to how big square images are left out");
    log::info!("square images left out up to {limit} pixels");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As wide as the Mac app draws an image at most.
    const WIDEST: u32 = 1584;

    #[test]
    fn the_log_file_has_an_images_server_not_its_url() {
        assert_eq!(
            host("https://t.example.com/open/abc?to=me%40example.com"),
            "t.example.com"
        );
        assert_eq!(
            host("http://user:pass@example.com:8080/x"),
            "example.com:8080"
        );
        assert_eq!(host("https://example.com"), "example.com");
        assert_eq!(host("https://example.com#x"), "example.com");
    }

    #[test]
    fn limits_expanded_images_and_ignores_local_svg_references() {
        assert!(check_size(8192, 8192).is_err());
        assert!(
            decode(
                br#"<svg xmlns="http://www.w3.org/2000/svg" width="100000" height="100"/>"#,
                WIDEST
            )
            .is_err()
        );
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pixel.png");
        RgbaImage::from_pixel(1, 1, image::Rgba([255; 4]))
            .save(&file)
            .unwrap();
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1">
            <image href="{}" width="1" height="1"/></svg>"#,
            file.display()
        );
        assert_eq!(
            render_svg(svg.as_bytes(), WIDEST)
                .unwrap()
                .0
                .get_pixel(0, 0)
                .0,
            [0; 4]
        );
    }

    /// A JPEG `width` × `height`, its left half red and its right half blue, and its EXIF
    /// orientation `exif` (1 upright, 6 to be turned a quarter clockwise), if any.
    fn jpeg(width: u32, height: u32, exif: Option<u16>) -> Vec<u8> {
        use image::ImageEncoder;
        // A row, repeated: built pixel by pixel, unoptimized, it takes seconds.
        let row: Vec<u8> = (0..width)
            .flat_map(|x| {
                if x < width / 2 {
                    [255, 0, 0]
                } else {
                    [0, 0, 255]
                }
            })
            .collect();
        let pixels = image::RgbImage::from_raw(width, height, row.repeat(height as usize)).unwrap();
        let mut bytes = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 60);
        if let Some(exif) = exif {
            // Big-endian TIFF: one IFD with one entry, the orientation (0x0112), a SHORT.
            let mut tiff = b"MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01".to_vec();
            tiff.extend_from_slice(&exif.to_be_bytes());
            tiff.extend_from_slice(&[0; 6]);
            encoder.set_exif_metadata(tiff).unwrap();
        }
        (encoder.write_image(&pixels, width, height, image::ExtendedColorType::Rgb8)).unwrap();
        bytes
    }

    /// What's drawn (its pixels' width and height) and the size it's laid out by.
    fn sizes(loaded: &Picture) -> ((u32, u32), (u32, u32)) {
        (loaded.pixels.dimensions(), loaded.natural)
    }

    #[test]
    fn a_phones_photo_is_drawn_as_wide_as_the_text_on_a_retina_display() {
        // A 48-megapixel camera's photo is let in, and nothing much bigger.
        assert!(check_size(8064, 6048).is_ok());
        assert!(check_size(8192, 7000).is_err());
        assert!(check_size(8193, 100).is_err());

        // A 24-megapixel phone's photo, as it came in a message (5712×4284): made 1584 across,
        // its shape kept; laid out by its own size.
        let photo = decode(&jpeg(5712, 4284, None), WIDEST).unwrap();
        assert_eq!(sizes(&photo), ((1584, 1188), (5712, 4284)));
        // Its halves where they were: red on the left, blue on the right.
        let at = |x: u32| photo.pixels.get_pixel(x, 0).0;
        assert!(at(10)[0] > 200 && at(10)[2] < 60, "red: {:?}", at(10));
        assert!(
            at(1570)[2] > 200 && at(1570)[0] < 60,
            "blue: {:?}",
            at(1570)
        );

        // Turned upright (as it was taken, held up), it's its height that's across.
        let held_up = decode(&jpeg(4000, 1000, Some(6)), WIDEST).unwrap();
        assert_eq!(sizes(&held_up), ((1000, 4000), (1000, 4000)));
        let held_up = decode(&jpeg(1000, 4000, Some(6)), WIDEST).unwrap();
        assert_eq!(sizes(&held_up), ((1584, 396), (4000, 1000)));

        // One no wider than that stays as it is; a thin strip keeps a pixel.
        let narrow = decode(&jpeg(1584, 300, None), WIDEST).unwrap();
        assert_eq!(sizes(&narrow), ((1584, 300), (1584, 300)));
        assert_eq!(narrowed(8000, 2, WIDEST), (1584, 1));

        // An SVG is drawn at that width, not drawn big and made smaller.
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="3168" height="100">
            <rect width="1584" height="100" fill="red"/></svg>"#;
        let (pixels, natural) = render_svg(svg, WIDEST).unwrap();
        assert_eq!((pixels.dimensions(), natural), ((1584, 50), (3168, 100)));
        assert_eq!(pixels.get_pixel(780, 25).0, [255, 0, 0, 255]);
        assert_eq!(pixels.get_pixel(800, 25).0[3], 0);
    }

    #[test]
    fn what_a_browser_opens_can_run_nothing() {
        let svg = "<svg xmlns='http://www.w3.org/2000/svg' width='2' height='1'>\
                   <script>fetch('https://example.com')</script>\
                   <rect width='2' height='1' fill='red' onclick='x()'/></svg>";
        let (png, extension) = inert(svg.into()).unwrap();
        assert_eq!(
            (format_of(&png), extension),
            (Some(Format::Png), "png"),
            "drawn"
        );
        let drawn = decode(&png, WIDEST).unwrap();
        assert_eq!(drawn.natural, (2, 1));
        assert_eq!(drawn.pixels.get_pixel(1, 0).0, [255, 0, 0, 255]);

        // A page with an SVG in it, as `x.html` may be drawn, is no SVG on its own.
        assert!(inert(b"<html><script>x()</script><svg></svg></html>".to_vec()).is_err());
        assert!(inert(b"<html></html>".to_vec()).is_err());

        // Anything else stays as it came.
        let photo = jpeg(4, 2, None);
        assert_eq!(inert(photo.clone()).unwrap(), (photo, "jpg"));
    }

    #[test]
    fn an_svg_that_would_take_too_much_is_not_drawn() {
        let svg = |inside: &str| {
            format!(
                "<svg xmlns='http://www.w3.org/2000/svg' width='800' height='800'>{inside}</svg>"
            )
        };
        // Each `<tag>` uses the one before it ten times.
        let doubling = |tag: &str, link: &str| -> String {
            (1..9)
                .map(|n| {
                    let link = link.replace("ID", &format!("d{}", n - 1));
                    let each = format!("<path d='M0 0h9v9z' {link}/>").repeat(10);
                    format!("<{tag} id='d{n}' width='9' height='9'>{each}</{tag}>")
                })
                .collect()
        };
        let many = |count: usize, each: &dyn Fn(usize) -> String| -> String {
            (0..count).map(each).collect()
        };
        let square = "<path d='M0 0h800v800z'/>";
        let hostile = [
            // Overflowed the stack as it was read, or as it was drawn.
            "<g opacity='.9'>".repeat(1_000) + square + &"</g>".repeat(1_000),
            "<g>".repeat(90_000) + &"</g>".repeat(90_000),
            // Never ended.
            format!(
                "<filter id='f'><feTurbulence numOctaves='4000000000'/></filter>\
                 <g filter='url(#f)'>{square}</g>"
            ),
            format!("<g style='filter: blur(99px)'>{square}</g>"),
            // A canvas each, all at once.
            "<g opacity='.9'>".repeat(400) + square + &"</g>".repeat(400),
            // One in another in another.
            doubling("mask", "mask='url(#ID)'"),
            doubling("clipPath", "clip-path='url(#ID)'"),
            doubling("pattern", "fill='url(#ID)'"),
            doubling("pattern", "style='stroke: url(\"#ID\")'"),
            many(9, &|n| {
                format!(
                    "<g id='u{}'>{}</g>",
                    n + 1,
                    format!("<use href='#u{n}'/>").repeat(10)
                )
            }),
            "<g id='a'><use href='#a'/></g>".to_string(),
            // What every element in it inherits.
            format!(
                "<pattern id='p' width='9' height='9'>{0}</pattern>\
                 <g fill='url(#p)'>{0}</g>",
                square.repeat(100)
            ),
            format!(
                "<g mask='url(#m)'>{}</g><mask id='m'>{square}</mask>",
                "<g mask='inherit'/>".repeat(1_000)
            ),
            // The first of an id is used in some places, and the last in others.
            format!(
                "<path id='u'/><g id='u'>{square}</g>\
                 <pattern id='u' width='9' height='9'>{}</pattern>{}",
                "<use href='#x'/>".repeat(400),
                "<g id='x'><path fill='url(#u)'/></g>".repeat(400)
            ),
            // By a rule for all of them, however it's written.
            format!(
                "<style>* {{ fill: url(#p) }}</style>\
                 <pattern id='p' width='9' height='9'>{square}</pattern>"
            ),
            format!(
                "<style>/* .a {{ */ .b {{ x: y; fill: url( '#p' ) }}</style>\
                 <pattern id='p' width='9' height='9'>{square}</pattern><g class='b'>{square}</g>"
            ),
            // Rules, each held against each element, or all it's in, again and again.
            format!(
                "<style>x g g g g g g g g g g {{ fill: red }}</style>{}{square}{}",
                "<g>".repeat(100),
                "</g>".repeat(100)
            ),
            format!(
                "<style>{}b {{ {} }}</style>",
                "a,".repeat(100_000),
                "x:y;".repeat(100_000)
            ),
            format!(
                "<style>{}</style>{}",
                many(20_000, &|n| format!(".a{n}{{x:y}}")),
                "<g/>".repeat(20_000)
            ),
            // A long list read again for each line in it.
            format!(
                "<g stroke-dasharray='{}'>{}</g>",
                "1 ".repeat(200_000),
                "<path stroke='red' d='M0 0h9'/>".repeat(10_000)
            ),
            format!("<g style='{}'/>", "x:y;".repeat(100_000)),
            // Attributes, each compared with all before it.
            format!("<g {}/>", many(60_000, &|n| format!("a{n}='' "))),
            // Names, each noted again on all the elements in it.
            many(20_000, &|n| format!("<g xmlns:a{n}='a{n}'>")) + &"</g>".repeat(20_000),
            // Drawn for each point of a path.
            format!(
                "<marker id='m' markerWidth='9' markerHeight='9'>{}</marker>\
                 <path marker-mid='url(#m)' d='M0 0{}'/>",
                square.repeat(100),
                "L1 1".repeat(10_000)
            ),
            // A pattern of billions of pixels, and dashes by the million.
            format!(
                "<pattern id='p' width='90000' height='90000' patternUnits='userSpaceOnUse'>\
                 {square}</pattern><path d='M0 0h9v9z' fill='url(#p)'/>"
            ),
            "<path stroke='red' stroke-dasharray='.001' d='M0 0L800 800'/>".repeat(100),
        ];
        #[allow(clippy::disallowed_methods)] // Real time: how long the work takes.
        let began = std::time::Instant::now();
        for inside in &hostile {
            let start = &inside[..inside.len().min(60)];
            assert!(decode(svg(inside).as_bytes(), WIDEST).is_err(), "{start}");
            // As a logo, some are small enough.
            let _ = svg_on_white(svg(inside).as_bytes(), 256);
        }
        #[allow(clippy::disallowed_methods)] // The same.
        let took = began.elapsed();
        assert!(took < Duration::from_secs(10), "{took:?}");

        // Text put in place of its name, a thousand times a thousand.
        let entities = format!(
            "<!DOCTYPE svg [<!ENTITY a '{}'>]>{}",
            "x".repeat(10_000),
            svg(&format!("<text>{}</text>", "&a;".repeat(10_000)))
        );
        assert!(decode(entities.as_bytes(), WIDEST).is_err());
    }

    #[test]
    fn an_svg_as_programs_write_them_is_drawn() {
        // On the smallest stack the app loads images on, Grand Central Dispatch's.
        let drawn = |svg: String| {
            std::thread::Builder::new()
                .stack_size(512 * 1024)
                .spawn(move || decode(svg.as_bytes(), WIDEST).map(|drawn| drawn.pixels))
                .unwrap()
                .join()
                .unwrap()
                .unwrap()
        };
        let red = [255, 0, 0, 255];
        // Groups that only move things, as deep as programs nest them and deeper.
        let deep = drawn(format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='800' height='10'>{}\
             <rect width='9' height='9' fill='red'/>{}</svg>",
            "<g transform='translate(1)'>".repeat(300),
            "</g>".repeat(300)
        ));
        assert_eq!(deep.get_pixel(304, 4).0, red);
        assert_eq!(deep.get_pixel(299, 4).0, [0; 4]);
        // As deep as one goes, faint, and in patterns in patterns: more than fits on that stack.
        drawn(format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'>{}{}</svg>",
            "<g opacity='.9'>".repeat(500),
            "</g>".repeat(500)
        ));
        let patterns: String = (1..10)
            .map(|n| {
                format!(
                    "<pattern id='p{n}' width='9' height='9' patternUnits='userSpaceOnUse'>\
                     {}<path d='M0 0h9v9H0z' fill='url(#p{}) red'/>{}</pattern>",
                    "<g opacity='.999'>".repeat(50),
                    n - 1,
                    "</g>".repeat(50)
                )
            })
            .collect();
        let deep = drawn(format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'>{patterns}\
             <path d='M0 0h9v9H0z' fill='url(#p9)'/></svg>"
        ));
        assert!(
            deep.get_pixel(4, 4).0[0] > 100,
            "{:?}",
            deep.get_pixel(4, 4)
        );
        // An illustrator's: entities, a style sheet, a symbol, a mask in a faint group, a clip
        // path, a gradient, and a pattern.
        let illustrated = drawn(
            r##"<?xml version="1.0"?>
            <!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/svg11.dtd" [
              <!ENTITY ns_svg "http://www.w3.org/2000/svg">
              <!ENTITY ns_xlink "http://www.w3.org/1999/xlink">
            ]>
            <svg xmlns="&ns_svg;" xmlns:xlink="&ns_xlink;" viewBox="0 0 60 10" width="60"
                height="10">
              <style type="text/css"> .st0{fill:red;} .st1{fill:url(#g);} .st2 .st0, g > .x {}
                .st3{clip-path:url(#c);}</style>
              <defs>
                <symbol id="dot"><rect class="st0" width="10" height="10"/></symbol>
                <linearGradient id="g"><stop stop-color="red"/></linearGradient>
                <clipPath id="c"><rect x="30" width="10" height="10"/></clipPath>
                <mask id="m"><rect x="20" width="10" height="10" fill="white"/></mask>
                <pattern id="p" width="2" height="2" patternUnits="userSpaceOnUse">
                  <rect class="st0" width="2" height="2"/></pattern>
              </defs>
              <use xlink:href="#dot"/>
              <rect class="st1" x="10" width="10" height="10"/>
              <g mask="url(#m)"><rect class="st0" width="60" height="10"/></g>
              <g class="st3"><rect class="st0" width="60" height="10"/></g>
              <rect x="40" width="10" height="10" fill="url('#p')"/>
            </svg>"##
                .to_string(),
        );
        for x in [5, 15, 25, 35, 45] {
            assert_eq!(illustrated.get_pixel(x, 5).0, red, "{x}");
        }
        assert_eq!(illustrated.get_pixel(55, 5).0, [0; 4]);
    }

    #[test]
    fn an_image_is_what_its_bytes_start_with() {
        assert_eq!(format_of(b"\x89PNG\r\n\x1a\n...."), Some(Format::Png));
        assert_eq!(format_of(b"\xff\xd8\xff\xe0"), Some(Format::Jpeg));
        assert_eq!(format_of(b"GIF89a\x01\0"), Some(Format::Gif));
        assert_eq!(format_of(b"RIFF\0\0\0\0WEBPVP8 "), Some(Format::Webp));
        assert_eq!(
            format_of(b"<?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\">"),
            Some(Format::Svg)
        );
        assert_eq!(format_of(b"<html><body>Not found</body></html>"), None);
        assert_eq!(format_of(b""), None);
    }

    #[test]
    fn an_image_written_into_the_html_is_its_data_url_decoded() {
        let png = decode_data_url("data:image/png;base64,iVBORw0K\n GgoA").unwrap();
        assert_eq!(png, b"\x89PNG\r\n\x1a\n\0");
        assert_eq!(format_of(&png), Some(Format::Png));
        let svg = decode_data_url("data:image/svg+xml,%3Csvg%20xmlns='x'/%3E").unwrap();
        assert_eq!(svg, b"<svg xmlns='x'/>");
        assert!(decode_data_url("data:image/png;base64,!!").is_err());
        assert!(decode_data_url("https://x.sk/a.png").is_err());
    }

    #[test]
    fn the_log_cuts_a_data_url_short() {
        let url = format!("data:image/png;base64,{}", "A".repeat(1000));
        assert_eq!(
            short(&url),
            "data:image/png;base64,AAAAAAAAAAAAAAAAAA… (1022 bytes)"
        );
        assert_eq!(short("data:,x"), "data:,x");
        let long = format!("https://x.sk/{}", "a".repeat(100));
        assert_eq!(short(&long), long);
    }

    #[test]
    fn an_image_is_saved_under_its_urls_name_or_its_files_with_an_extension_for_its_bytes() {
        let png = b"\x89PNG\r\n\x1a\n....";
        let jpeg = b"\xff\xd8\xff....";
        let web = |url: &str| ImageRequest::Web(url.to_string().into());
        assert_eq!(
            file_name(&web("https://cdn.example.com/a/hero.png?w=600#top"), png),
            "hero.png"
        );
        assert_eq!(
            file_name(&web("https://example.com/photos/My%20Photo"), jpeg),
            "My Photo.jpg"
        );
        // An image's extension is kept, whatever the bytes are (a CDN's WebP in a `.jpg`).
        assert_eq!(
            file_name(&web("https://example.com/IMG_1.JPG"), png),
            "IMG_1.JPG"
        );
        assert_eq!(
            file_name(&web("https://example.com/open.php?id=7"), png),
            "open.php.png"
        );
        assert_eq!(file_name(&web("https://example.com/"), png), "image.png");
        assert_eq!(file_name(&web("https://example.com"), png), "image.png");
        let data = ImageRequest::Data("data:image/png;base64,iVBORw0KGgo=".into());
        assert_eq!(file_name(&data, png), "image.png");
        let file = ImageRequest::File(Path::new("/tmp/1-abc/IMG_4278.jpg").into());
        assert_eq!(file_name(&file, png), "IMG_4278.jpg");
        let unknown = ImageRequest::File(Path::new("/tmp/1-abc/scan").into());
        assert_eq!(file_name(&unknown, b"????"), "scan");
    }
}
