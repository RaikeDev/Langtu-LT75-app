use std::error::Error;
use std::fs::File;
use std::io::{ErrorKind, Read, Seek};
use std::path::Path;
use std::process::{Command, Stdio};

pub const WIDTH: usize = 135;
pub const HEIGHT: usize = 240;
pub const CHUNK: usize = 4096;
pub const HEADER: usize = 256;
pub const FRAME: usize = WIDTH * HEIGHT * 2;
pub const MAX_FRAMES: usize = 108;
const RGB_FRAME: usize = WIDTH * HEIGHT * 3;
const EDIT_LIMIT: usize = 720;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn decode(file: &mut File, format: &str, delays: bool) -> Result<Vec<u8>> {
    file.rewind()?;
    let mut command = Command::new("/usr/bin/timeout");
    command.args([
        "60s",
        "/usr/bin/magick",
        "-limit",
        "memory",
        "128MiB",
        "-limit",
        "map",
        "256MiB",
        "-limit",
        "disk",
        "2GiB",
        "-limit",
        "width",
        "8192",
        "-limit",
        "height",
        "8192",
        "-limit",
        "list-length",
        "109",
        // Large photos are decoded at a reduced size, twice the editing limit.
        "-define",
        "jpeg:size=1440x1440",
    ]);
    command.arg(format);
    if delays {
        command.args(["-format", "%T\n", "info:"]);
    } else {
        command.args([
            "-coalesce",
            "-auto-orient",
            "-resize",
            "720x720>",
            "-background",
            "black",
            "-alpha",
            "remove",
            "-colorspace",
            "sRGB",
            "-depth",
            "8",
            "-type",
            "TrueColor",
            "pam:-",
        ]);
    }
    let result = command.stdin(Stdio::from(file.try_clone()?)).output()?;
    if !result.status.success() {
        let details = String::from_utf8_lossy(&result.stderr);
        return Err(if result.status.code() == Some(124) {
            "Изображение обрабатывается слишком долго.".into()
        } else if details.contains("list length exceeds limit") {
            format!("Допускается до {MAX_FRAMES} кадров.").into()
        } else {
            format!("Не удалось открыть изображение: {}", details.trim()).into()
        });
    }
    Ok(result.stdout)
}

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

fn read_frames(mut data: &[u8]) -> Result<Vec<Frame>> {
    let mut frames = Vec::new();
    while !data.is_empty() {
        let header_end = data[..data.len().min(256)]
            .windows(7)
            .position(|line| line == b"ENDHDR\n")
            .ok_or("Некорректный кадр изображения.")?
            + 7;
        let header = std::str::from_utf8(&data[..header_end])?;
        let dimension = |key| -> Result<usize> {
            Ok(header
                .lines()
                .find_map(|line| line.strip_prefix(key))
                .ok_or("Отсутствует размер кадра.")?
                .parse()?)
        };
        let width = dimension("WIDTH ")?;
        let height = dimension("HEIGHT ")?;
        if !header.starts_with("P7\n")
            || dimension("DEPTH ")? != 3
            || dimension("MAXVAL ")? != 255
            || !(1..=EDIT_LIMIT).contains(&width)
            || !(1..=EDIT_LIMIT).contains(&height)
        {
            return Err("Некорректный формат кадра изображения.".into());
        }
        let end = header_end + width * height * 3;
        let pixels = data
            .get(header_end..end)
            .ok_or("Неполный кадр изображения.")?
            .to_vec();
        frames.push(Frame {
            width,
            height,
            pixels,
        });
        if frames.len() > MAX_FRAMES {
            return Err(format!("Допускается до {MAX_FRAMES} кадров.").into());
        }
        data = &data[end..];
    }
    if frames.is_empty() {
        return Err("В файле нет кадров.".into());
    }
    Ok(frames)
}

fn parse_delays(timing: &[u8], unit: u32) -> Result<Vec<u32>> {
    std::str::from_utf8(timing)?
        .lines()
        .map(|line| {
            let ms = line.trim().parse::<u32>()?.saturating_mul(unit);
            // Browsers also show frames without a usable delay for 100 ms.
            Ok(if ms <= 10 { 100 } else { ms })
        })
        .collect()
}

pub fn load(path: &Path) -> Result<Document> {
    let source = std::fs::metadata(path)?;
    if !source.is_file() {
        return Err("Выбери обычный файл изображения.".into());
    }
    let mut file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > 32 * 1024 * 1024 {
        return Err("Выбери обычный файл размером до 32 МБ.".into());
    }
    let mut magic = [0; 12];
    match file.read_exact(&mut magic) {
        Err(error) if error.kind() != ErrorKind::UnexpectedEof => return Err(error.into()),
        _ => {}
    }
    let format = if magic.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png:-"
    } else if magic.starts_with(b"\xff\xd8\xff") {
        "jpeg:-"
    } else if magic.starts_with(b"GIF87a") || magic.starts_with(b"GIF89a") {
        "gif:-"
    } else if magic.starts_with(b"RIFF") && &magic[8..] == b"WEBP" {
        "webp:-"
    } else {
        return Err("Поддерживаются PNG, JPEG, WebP и GIF.".into());
    };

    let frames = read_frames(&decode(&mut file, format, false)?)?;
    let count = frames.len();
    if count > 1 && !matches!(format, "gif:-" | "webp:-") {
        return Err("Для анимации используй GIF или WebP.".into());
    }
    let delays = if count > 1 {
        let timing = decode(&mut file, format, true)?;
        // ImageMagick reports GIF delays in centiseconds and WebP delays in milliseconds.
        let delays = parse_delays(&timing, if format == "gif:-" { 10 } else { 1 })?;
        if delays.len() != count {
            return Err("Число задержек не совпадает с числом кадров.".into());
        }
        delays
    } else {
        vec![100]
    };
    Ok(Document { frames, delays })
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
    pub fn payload(&self, slot: u8, view: View, speed: f64) -> Result<Vec<u8>> {
        let mut payload = vec![0xff; HEADER];
        payload[0] = self.frames.len() as u8;
        for (index, frame) in self.frames.iter().enumerate() {
            payload[index + 1] = frame_delay(self.delays[index], speed);
            push_pixels(&mut payload, frame.render(view));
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
    Ok((slot, document.payload(slot, View::default(), 1.0)?))
}

pub fn validate(slot: u8, payload: &[u8]) -> Result<()> {
    let count = usize::from(*payload.first().ok_or("Пустой файл для экранчика.")?);
    if !((matches!(slot, 2 | 3) && count == 1) || (slot == 1 && (1..=MAX_FRAMES).contains(&count)))
        || (HEADER + count * FRAME).next_multiple_of(CHUNK) != payload.len()
        || payload[1..1 + count].contains(&0)
    {
        return Err("Недопустимый кадр или слот экранчика.".into());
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
        let data = doc.payload(1, view, 0.5).unwrap();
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
            assert!(still.payload(slot, view, 1.0).is_ok());
        }
        assert!(still.payload(4, view, 1.0).is_err());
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
    fn delays_are_limited_after_speed() {
        assert_eq!(
            parse_delays(b"0\n1\n2\n100\n", 10).unwrap(),
            [100, 100, 20, 1000]
        );
        assert_eq!(parse_delays(b"250\n", 1).unwrap(), [250]);
        assert!(parse_delays(b"x\n", 10).is_err());
        assert_eq!(frame_delay(40, 1.0), 20);
        assert_eq!(frame_delay(1000, 1.0), 255);
        assert_eq!(frame_delay(200, 2.0), 50);
    }

    #[test]
    fn pam_frames_are_parsed_and_checked() {
        let header = b"P7\nWIDTH 2\nHEIGHT 1\nDEPTH 3\nMAXVAL 255\nTUPLTYPE RGB\nENDHDR\n";
        let mut data = [header.as_slice(), &[1, 2, 3, 4, 5, 6]].concat();
        data.extend_from_within(..);
        let frames = read_frames(&data).unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[1].pixels, [1, 2, 3, 4, 5, 6]);
        assert!(read_frames(&data[..data.len() - 1]).is_err());
        assert!(read_frames(&[]).is_err());
    }
}
