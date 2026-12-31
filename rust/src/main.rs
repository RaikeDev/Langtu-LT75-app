mod editor;
mod image;
mod keyboard;
mod keys;
mod pages;
mod store;
mod usb;

use std::error::Error;
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const TITLE: &str = "LANGTU LT75 Pro";
const USAGE: &str = "Использование: langtu-screen [status | clock | light RRGGBB 1–5 | preview ФАЙЛ | upload ФАЙЛ | check-file ФАЙЛ]";

fn upload(path: &Path) -> Result<String> {
    usb::device()?;
    let (slot, payload) = image::prepare(path)?;
    upload_payload(slot, &payload, |_| {})
}

fn upload_payload(slot: u8, payload: &[u8], progress: impl Fn(f64)) -> Result<String> {
    image::validate(slot, payload)?;
    usb::upload(slot, payload, progress)?;
    // The upload resets the keyboard settings.
    let settings = store::load().unwrap_or_default().settings;
    if settings != usb::Settings::default() {
        usb::settings(settings)?;
    }
    Ok(format!(
        "Записано в слот {slot}. Листай экранчики колёсиком."
    ))
}

fn clock() -> Result<String> {
    usb::clock()?;
    Ok("Клавиатура приняла системное время в 24-часовом формате.".into())
}

fn color_argument(value: &str) -> Result<[u8; 3]> {
    let value = value.trim_start_matches('#');
    if value.len() != 6 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Укажи цвет в формате RRGGBB.".into());
    }
    Ok([
        u8::from_str_radix(&value[..2], 16)?,
        u8::from_str_radix(&value[2..4], 16)?,
        u8::from_str_radix(&value[4..], 16)?,
    ])
}

fn run() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if matches!(args.as_slice(), [arg] if arg == "--help" || arg == "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    if unsafe { libc::geteuid() } == 0 {
        return Err("Запусти интерфейс от обычного пользователя.".into());
    }
    match args.as_slice() {
        [] => Ok(editor::run(None)?),
        [arg, path] if arg == "preview" => Ok(editor::run(Some(path.into()))?),
        [arg] if arg == "clock" => {
            println!("{}", clock()?);
            Ok(())
        }
        [arg] if arg == "status" => {
            usb::check_access()?;
            println!("LT75 Pro подключена. Оба служебных USB-интерфейса доступны.");
            Ok(())
        }
        [arg, color, level] if arg == "light" => {
            let color = color_argument(color.to_str().ok_or("Некорректный цвет.")?)?;
            let level = level
                .to_str()
                .and_then(|level| level.parse().ok())
                .ok_or("Яркость должна быть от 1 до 5.")?;
            store::apply(&store::Section::Light(usb::Light {
                mode: 1,
                color,
                rainbow: false,
                brightness: level,
                speed: 3,
                reverse: false,
            }))?;
            println!("Клавиатура применила цвет подсветки.");
            Ok(())
        }
        [arg, path] if arg == "upload" => {
            println!("{}", upload(Path::new(path))?);
            Ok(())
        }
        [arg, path] if arg == "check-file" => {
            let (slot, payload) = image::prepare(Path::new(path))?;
            image::validate(slot, &payload)?;
            println!(
                "135×240, кадров: {}, слот: {slot}, блоков: {}",
                payload[0],
                payload.len() / image::CHUNK
            );
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("LANGTU: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::color_argument;

    #[test]
    fn colors_are_parsed_strictly() {
        assert_eq!(color_argument("#ff8000").unwrap(), [255, 128, 0]);
        assert!(color_argument("ff80").is_err());
        assert!(color_argument("ff80zz").is_err());
    }
}
