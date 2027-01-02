// The window needs no console on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod editor;
#[cfg_attr(windows, path = "hid_windows.rs")]
#[cfg_attr(not(windows), path = "hid_linux.rs")]
mod hid;
mod image;
mod keyboard;
mod keys;
mod lang;
mod macro_page;
mod macros;
mod music;
mod pages;
#[cfg_attr(windows, path = "sound_windows.rs")]
#[cfg_attr(not(windows), path = "sound_linux.rs")]
mod sound;
mod status;
mod store;
mod usb;
#[cfg_attr(windows, path = "window_windows.rs")]
#[cfg_attr(not(windows), path = "window_linux.rs")]
mod window;

use lang::{tr, trf};
use std::error::Error;
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const TITLE: &str = "LANGTU LT75 Pro";

fn usage() -> &'static str {
    tr(
        "Usage: langtu-screen [status | clock | light RRGGBB 1–5 | preview FILE | upload FILE | check-file FILE]",
        "Использование: langtu-screen [status | clock | light RRGGBB 1–5 | preview ФАЙЛ | upload ФАЙЛ | check-file ФАЙЛ]",
    )
}

fn upload(path: &Path) -> Result<String> {
    usb::require_cable()?;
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
    Ok(trf!(
        "Written to slot {slot}. Turn the knob to switch between screens.",
        "Записано в слот {slot}. Листай экранчики колёсиком."
    ))
}

fn clock() -> Result<String> {
    usb::clock()?;
    Ok(tr(
        "The keyboard accepted the system time in 24-hour format.",
        "Клавиатура приняла системное время в 24-часовом формате.",
    )
    .into())
}

fn color_argument(value: &str) -> Result<[u8; 3]> {
    let value = value.trim_start_matches('#');
    if value.len() != 6 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(tr(
            "Enter the colour as RRGGBB.",
            "Укажи цвет в формате RRGGBB.",
        )
        .into());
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
        println!("{}", usage());
        return Ok(());
    }
    #[cfg(unix)]
    if unsafe { libc::geteuid() } == 0 {
        return Err(tr(
            "Run the program as a regular user.",
            "Запусти интерфейс от обычного пользователя.",
        )
        .into());
    }
    match args.as_slice() {
        [] => Ok(editor::run(None)?),
        [arg, path] if arg == "preview" => Ok(editor::run(Some(path.into()))?),
        [arg] if arg == "clock" => {
            println!("{}", clock()?);
            Ok(())
        }
        [arg] if arg == "status" => {
            let text = match usb::check_access()? {
                usb::Link::Cable => tr(
                    "LT75 Pro is connected. Both of its service USB interfaces are available.",
                    "LT75 Pro подключена. Оба служебных USB-интерфейса доступны.",
                ),
                usb::Link::Radio => tr(
                    "The 2.4 GHz receiver of the LT75 Pro is available.",
                    "Приёмник 2,4 ГГц от LT75 Pro доступен.",
                ),
            };
            println!("{text}");
            if let Ok(Some(charge)) = usb::battery() {
                println!("{}", trf!("Battery: {charge}%", "Заряд: {charge} %"));
            }
            Ok(())
        }
        [arg, color, level] if arg == "light" => {
            let color = color_argument(
                color
                    .to_str()
                    .ok_or(tr("Invalid colour.", "Некорректный цвет."))?,
            )?;
            let level = level
                .to_str()
                .and_then(|level| level.parse().ok())
                .ok_or(tr(
                    "Brightness must be from 1 to 5.",
                    "Яркость должна быть от 1 до 5.",
                ))?;
            store::apply(&store::Section::Light(usb::Light {
                mode: 1,
                color,
                rainbow: false,
                brightness: level,
                speed: 3,
                reverse: false,
            }))?;
            println!(
                "{}",
                tr(
                    "The keyboard applied the lighting colour.",
                    "Клавиатура применила цвет подсветки."
                )
            );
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
                "{}",
                trf!(
                    "135×240, frames: {}, slot: {slot}, blocks: {}",
                    "135×240, кадров: {}, слот: {slot}, блоков: {}",
                    payload[0],
                    payload.len() / image::CHUNK
                )
            );
            Ok(())
        }
        _ => Err(usage().into()),
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn AttachConsole(process: u32) -> i32;
}

fn main() {
    // Commands typed in a terminal still print there. The call fails harmlessly without one.
    #[cfg(windows)]
    unsafe {
        AttachConsole(u32::MAX);
    }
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
