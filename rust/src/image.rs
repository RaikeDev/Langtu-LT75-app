use crate::lang::{tr, trf};
use ::image::codecs::gif::{GifDecoder, GifEncoder, Repeat};
use ::image::codecs::webp::WebPDecoder;
use ::image::metadata::Orientation;
use ::image::{
    AnimationDecoder, Delay, DynamicImage, Frames, ImageDecoder, ImageFormat, ImageReader, Limits,
    Rgba, RgbaImage, imageops::FilterType,
};
use std::error::Error;
use std::fs::File;
use std::io::{Cursor, Read};
use std::path::Path;
use std::time::{Duration, Instant};

pub const WIDTH: usize = 135;
pub const HEIGHT: usize = 240;
pub const CHUNK: usize = 4096;
pub const HEADER: usize = 256;
pub const FRAME: usize = WIDTH * HEIGHT * 2;
pub const MAX_FRAMES: usize = 108;
const RGB_FRAME: usize = WIDTH * HEIGHT * 3;
const EDIT_LIMIT: u32 = 720;
const FILE_LIMIT: u64 = 32 * 1024 * 1024;
const DECODE_TIMEOUT: Duration = Duration::from_secs(60);

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub struct Frame {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

pub struct Document {
    pub frames: Vec<Frame>,
    pub delays: Vec<u32>,
}

#[derive(Clone, Copy)]
pub struct View {
    pub cover: bool,
    pub zoom: f64,
    pub x: f64,
    pub y: f64,
    pub turns: u8,
}

impl Default for View {
    fn default() -> Self {
        Self {
            cover: false,
            zoom: 1.0,
            x: 0.0,
            y: 0.0,
            turns: 0,
        }
    }
}

/// Shrinks the image to the editing size and puts it on a black background.
fn frame(mut image: DynamicImage, orientation: Orientation) -> Frame {
    // Colours under transparent pixels must not leak into their neighbours.
    if image.color().has_alpha() {
        let mut rgba = image.into_rgba8();
        for pixel in rgba.pixels_mut() {
            let [r, g, b, a] = pixel.0;
            let blend = |value| (u16::from(value) * u16::from(a) / 255) as u8;
            pixel.0 = [blend(r), blend(g), blend(b), 255];
        }
        image = rgba.into();
    }
    if image.width().max(image.height()) > EDIT_LIMIT {
        image = image.resize(EDIT_LIMIT, EDIT_LIMIT, FilterType::Lanczos3);
    }
    image.apply_orientation(orientation);
    let image = image.into_rgb8();
    Frame {
        width: image.width() as usize,
        height: image.height() as usize,
        pixels: image.into_raw(),
    }
}

fn animation(source: Frames) -> Result<Document> {
    let deadline = Instant::now() + DECODE_TIMEOUT;
    let (mut frames, mut delays) = (Vec::new(), Vec::new());
    for source in source {
        let source = source?;
        if frames.len() == MAX_FRAMES {
            return Err(trf!(
                "At most {MAX_FRAMES} frames are allowed.",
                "Допускается до {MAX_FRAMES} кадров."
            )
            .into());
        }
        if Instant::now() > deadline {
            return Err(tr(
                "The image takes too long to process.",
                "Изображение обрабатывается слишком долго.",
            )
            .into());
        }
        let (numerator, denominator) = source.delay().numer_denom_ms();
        let ms = numerator / denominator;
        // Browsers also show frames without a usable delay for 100 ms.
        delays.push(if ms <= 10 { 100 } else { ms });
        frames.push(frame(
            source.into_buffer().into(),
            Orientation::NoTransforms,
        ));
    }
    if frames.is_empty() {
        return Err(tr("The file has no frames.", "В файле нет кадров.").into());
    }
    Ok(Document { frames, delays })
}

fn decode(data: &[u8]) -> Result<Document> {
    let format = ::image::guess_format(data)
        .ok()
        .filter(|format| {
            matches!(
                format,
                ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Gif
            )
        })
        .ok_or(tr(
            "PNG, JPEG, WebP and GIF are supported.",
            "Поддерживаются PNG, JPEG, WebP и GIF.",
        ))?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    let source = Cursor::new(data);
    if format == ImageFormat::Gif {
        let mut decoder = GifDecoder::new(source)?;
        decoder.set_limits(limits)?;
        return animation(decoder.into_frames());
    }
    if format == ImageFormat::WebP {
        let mut decoder = WebPDecoder::new(source.clone())?;
        if decoder.has_animation() {
            decoder.set_limits(limits)?;
            return animation(decoder.into_frames());
        }
    }
    let mut reader = ImageReader::with_format(source, format);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    let orientation = decoder.orientation()?;
    Ok(Document {
        frames: vec![frame(DynamicImage::from_decoder(decoder)?, orientation)],
        delays: vec![100],
    })
}

pub fn load(path: &Path) -> Result<Document> {
    // Checked before opening, which would wait forever on a pipe.
    if !std::fs::metadata(path)?.is_file() {
        return Err(tr(
            "Choose a regular image file.",
            "Выбери обычный файл изображения.",
        )
        .into());
    }
    let mut data = Vec::new();
    File::open(path)?
        .take(FILE_LIMIT + 1)
        .read_to_end(&mut data)?;
    if data.len() as u64 > FILE_LIMIT {
        return Err(tr(
            "Choose a regular file of up to 32 MB.",
            "Выбери обычный файл размером до 32 МБ.",
        )
        .into());
    }
    decode(&data).map_err(|error| {
        if error.is::<::image::ImageError>() {
            trf!(
                "Could not open the image: {error}",
                "Не удалось открыть изображение: {error}"
            )
            .into()
        } else {
            error
        }
    })
}

// Source pixels under a span and their weights. A span one pixel wide gives linear interpolation.
fn coverage(center: f64, half: f64, limit: usize) -> impl Iterator<Item = (usize, f64)> {
    let start = (center - half).max(0.0);
    let end = (center + half).min(limit as f64);
    (start as usize..end.ceil() as usize).map(move |index| {
        let covered = end.min(index as f64 + 1.0) - start.max(index as f64);
        (index, covered / (end - start))
    })
}

impl Frame {
    fn geometry(&self, view: View) -> (f64, f64, f64) {
        let (width, height) = if view.turns.is_multiple_of(2) {
            (self.width as f64, self.height as f64)
        } else {
            (self.height as f64, self.width as f64)
        };
        let (sx, sy) = (WIDTH as f64 / width, HEIGHT as f64 / height);
        let scale = if view.cover { sx.max(sy) } else { sx.min(sy) } * view.zoom;
        (width * scale, height * scale, scale)
    }

    pub fn clamp(&self, view: &mut View) {
        let (width, height, _) = self.geometry(*view);
        let x = ((width - WIDTH as f64) / 2.0).max(0.0);
        let y = ((height - HEIGHT as f64) / 2.0).max(0.0);
        view.x = view.x.clamp(-x, x);
        view.y = view.y.clamp(-y, y);
    }

    pub fn render(&self, mut view: View) -> Vec<u8> {
        self.clamp(&mut view);
        let (width, height, scale) = self.geometry(view);
        let left = (WIDTH as f64 - width) / 2.0 + view.x;
        let top = (HEIGHT as f64 - height) / 2.0 + view.y;
        let half = 0.5 / scale.min(1.0);
        let mut output = vec![0; RGB_FRAME];
        for row in 0..HEIGHT {
            let y = (row as f64 + 0.5 - top) / scale;
            if y < 0.0 || y >= height / scale {
                continue;
            }
            for column in 0..WIDTH {
                let x = (column as f64 + 0.5 - left) / scale;
                if x < 0.0 || x >= width / scale {
                    continue;
                }
                let (u, v) = match view.turns % 4 {
                    0 => (x, y),
                    1 => (y, self.height as f64 - x),
                    2 => (self.width as f64 - x, self.height as f64 - y),
                    _ => (self.width as f64 - y, x),
                };
                let mut sum = [0.0; 3];
                for (b, wy) in coverage(v, half, self.height) {
                    for (a, wx) in coverage(u, half, self.width) {
                        let at = (b * self.width + a) * 3;
                        for (total, &value) in sum.iter_mut().zip(&self.pixels[at..at + 3]) {
                            *total += f64::from(value) * wx * wy;
                        }
                    }
                }
                let at = (row * WIDTH + column) * 3;
                output[at..at + 3].copy_from_slice(&sum.map(|value| value.round() as u8));
            }
        }
        output
    }
}

impl Document {
    /// A frame as the screen shows it. The text is a premultiplied RGBA picture of the whole
    /// screen or nothing.
    pub fn render(&self, index: usize, view: View, text: &[u8]) -> Vec<u8> {
        let mut pixels = self.frames[index].render(view);
        let layers = pixels.as_chunks_mut::<3>().0.iter_mut();
        for (pixel, [r, g, b, alpha]) in layers.zip(text.as_chunks::<4>().0) {
            for (below, above) in pixel.iter_mut().zip([r, g, b]) {
                let rest = u16::from(*below) * u16::from(255 - alpha) / 255;
                *below = above.saturating_add(rest as u8);
            }
        }
        pixels
    }

    /// The edited animation as a GIF file.
    pub fn export(&self, view: View, speed: f64, text: &[u8]) -> Result<Vec<u8>> {
        let mut data = Vec::new();
        let mut encoder = GifEncoder::new_with_speed(&mut data, 10);
        encoder.set_repeat(Repeat::Infinite)?;
        for (index, &delay) in self.delays.iter().enumerate() {
            let pixels = self.render(index, view, text);
            let image = RgbaImage::from_fn(WIDTH as u32, HEIGHT as u32, |x, y| {
                let at = (y as usize * WIDTH + x as usize) * 3;
                Rgba([pixels[at], pixels[at + 1], pixels[at + 2], 255])
            });
            // GIF counts time in steps of 10 ms, and browsers slow down shorter delays than 20.
            let ms = (u32::from(frame_delay(delay, speed)) * 2).next_multiple_of(10);
            let delay = Delay::from_numer_denom_ms(ms.max(20), 1);
            encoder.encode_frame(::image::Frame::from_parts(image, 0, 0, delay))?;
        }
        drop(encoder);
        Ok(data)
    }

    pub fn payload(&self, slot: u8, view: View, speed: f64, text: &[u8]) -> Result<Vec<u8>> {
        let mut payload = vec![0xff; HEADER];
        payload[0] = self.frames.len() as u8;
        for (index, &delay) in self.delays.iter().enumerate() {
            payload[index + 1] = frame_delay(delay, speed);
            push_pixels(&mut payload, self.render(index, view, text));
        }
        payload.resize(payload.len().next_multiple_of(CHUNK), 0xff);
        validate(slot, &payload)?;
        Ok(payload)
    }
}

/// The keyboard counts frame time in steps of 2 ms.
pub fn frame_delay(ms: u32, speed: f64) -> u8 {
    (ms as f64 / speed / 2.0).round().clamp(1.0, 255.0) as u8
}

fn push_pixels(payload: &mut Vec<u8>, rgb: Vec<u8>) {
    for pixel in rgb.as_chunks::<3>().0 {
        let red = u16::from(pixel[0] >> 3);
        let green = u16::from(pixel[1] >> 2);
        let blue = u16::from(pixel[2] >> 3);
        payload.extend_from_slice(&((red << 11) | (green << 5) | blue).to_le_bytes());
    }
}

pub fn prepare(path: &Path) -> Result<(u8, Vec<u8>)> {
    let document = load(path)?;
    let slot = if document.frames.len() == 1 { 2 } else { 1 };
    Ok((slot, document.payload(slot, View::default(), 1.0, &[])?))
}

pub fn validate(slot: u8, payload: &[u8]) -> Result<()> {
    let count = usize::from(*payload.first().ok_or(tr(
        "The data for the screen is empty.",
        "Пустой файл для экранчика.",
    ))?);
    if !((matches!(slot, 2 | 3) && count == 1) || (slot == 1 && (1..=MAX_FRAMES).contains(&count)))
        || (HEADER + count * FRAME).next_multiple_of(CHUNK) != payload.len()
        || payload[1..1 + count].contains(&0)
    {
        return Err(tr(
            "Invalid screen frame or slot.",
            "Недопустимый кадр или слот экранчика.",
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn striped_frame() -> Frame {
        let mut pixels = Vec::new();
        for _ in 0..135 {
            for column in 0..135 {
                pixels.extend_from_slice(if column < 67 {
                    &[255, 0, 0]
                } else {
                    &[0, 0, 255]
                });
            }
        }
        Frame {
            width: 135,
            height: 135,
            pixels,
        }
    }

    #[test]
    fn fill_covers_preview_and_pan_selects_the_crop() {
        let frame = striped_frame();
        assert_eq!(&frame.render(View::default())[..3], &[0, 0, 0]);
        let mut view = View {
            cover: true,
            x: 1000.0,
            ..View::default()
        };
        let at = (WIDTH / 2) * 3;
        assert_eq!(&frame.render(view)[at..at + 3], &[255, 0, 0]);
        view.x = -1000.0;
        assert_eq!(&frame.render(view)[at..at + 3], &[0, 0, 255]);
        view.turns = 1;
        view.x = 0.0;
        assert_eq!(&frame.render(view)[at..at + 3], &[255, 0, 0]);
    }

    #[test]
    fn same_edit_is_encoded_for_every_gif_frame() {
        let doc = Document {
            frames: vec![striped_frame(), striped_frame()],
            delays: vec![100, 200],
        };
        let view = View {
            cover: true,
            x: 20.0,
            ..View::default()
        };
        let data = doc.payload(1, view, 0.5, &[]).unwrap();
        assert_eq!(&data[..3], &[2, 100, 200]);
        assert_eq!(
            &data[HEADER..HEADER + FRAME],
            &data[HEADER + FRAME..HEADER + 2 * FRAME]
        );
        assert!(validate(3, &data).is_err());
        let still = Document {
            frames: vec![striped_frame()],
            delays: vec![100],
        };
        for slot in 1..=3 {
            assert!(still.payload(slot, view, 1.0, &[]).is_ok());
        }
        assert!(still.payload(4, view, 1.0, &[]).is_err());
    }

    #[test]
    fn half_turn_reverses_the_picture() {
        let frame = striped_frame();
        let view = View {
            cover: true,
            ..View::default()
        };
        let upright = frame.render(view);
        let turned = frame.render(View { turns: 2, ..view });
        let last = RGB_FRAME - 3;
        assert_eq!(upright[..3], turned[last..]);
        assert_eq!(upright[last..], turned[..3]);
    }

    #[test]
    fn downscaling_keeps_thin_lines() {
        let mut pixels = Vec::new();
        for row in 0..720 {
            let value = if row % 16 < 2 { 255 } else { 0 };
            pixels.resize(pixels.len() + 720 * 3, value);
        }
        let frame = Frame {
            width: 720,
            height: 720,
            pixels,
        };
        let output = frame.render(View::default());
        let mean =
            output.iter().map(|&value| f64::from(value)).sum::<f64>() / (WIDTH * WIDTH * 3) as f64;
        assert!((mean - 255.0 / 8.0).abs() < 1.0, "mean brightness {mean}");
    }

    #[test]
    fn frame_delay_is_limited_after_speed() {
        assert_eq!(frame_delay(40, 1.0), 20);
        assert_eq!(frame_delay(1000, 1.0), 255);
        assert_eq!(frame_delay(200, 2.0), 50);
    }

    #[test]
    fn gif_frames_keep_their_order_and_delays() {
        let gif = |count: usize| {
            let mut data = Vec::new();
            let frames = (0..count).map(|index| {
                let color = if index == 0 {
                    [255, 0, 0, 255]
                } else {
                    [0, 0, 255, 255]
                };
                ::image::Frame::from_parts(
                    RgbaImage::from_pixel(2, 1, Rgba(color)),
                    0,
                    0,
                    Delay::from_numer_denom_ms(if index == 0 { 0 } else { 250 }, 1),
                )
            });
            GifEncoder::new(&mut data).encode_frames(frames).unwrap();
            data
        };
        let document = decode(&gif(2)).unwrap();
        assert_eq!(document.delays, [100, 250]);
        assert_eq!(document.frames[0].pixels, [255, 0, 0, 255, 0, 0]);
        assert_eq!(document.frames[1].pixels, [0, 0, 255, 0, 0, 255]);
        assert_eq!(decode(&gif(MAX_FRAMES)).unwrap().frames.len(), MAX_FRAMES);
        assert!(decode(&gif(MAX_FRAMES + 1)).is_err());
    }

    #[test]
    fn text_is_drawn_over_every_exported_frame() {
        let document = Document {
            frames: vec![striped_frame(), striped_frame()],
            delays: vec![100, 200],
        };
        let view = View {
            cover: true,
            ..View::default()
        };
        let mut text = vec![0; WIDTH * HEIGHT * 4];
        text[..4].copy_from_slice(&[0, 255, 0, 255]);
        text[4..8].copy_from_slice(&[0, 100, 0, 127]);
        let pixels = document.render(0, view, &text);
        assert_eq!(pixels[..9], [0, 255, 0, 128, 100, 0, 255, 0, 0]);
        let exported = decode(&document.export(view, 2.0, &text).unwrap()).unwrap();
        assert_eq!(exported.delays, [50, 100]);
        for frame in &exported.frames {
            assert_eq!((frame.width, frame.height), (WIDTH, HEIGHT));
            assert!(frame.pixels[1] > 200 && frame.pixels[0] < 50);
        }
    }

    #[test]
    fn large_transparent_png_is_shrunk_onto_black() {
        let mut data = Cursor::new(Vec::new());
        RgbaImage::from_pixel(1440, 720, Rgba([255, 255, 255, 0]))
            .write_to(&mut data, ImageFormat::Png)
            .unwrap();
        let data = data.into_inner();
        let document = decode(&data).unwrap();
        let frame = &document.frames[0];
        assert_eq!((frame.width, frame.height), (720, 360));
        assert!(frame.pixels.iter().all(|&value| value == 0));
        assert!(decode(&data[..data.len() / 2]).is_err());
        assert!(decode(b"BM not supported").is_err());
    }
}
