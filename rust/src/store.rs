use crate::Result;
use crate::keys::{Action, KEYS};
use crate::lang::trf;
use crate::usb::{self, Light, Settings};
use gtk::glib;
use std::path::{Path, PathBuf};

pub type Colors = [[u8; 3]; KEYS.len()];
pub type Actions = [Action; KEYS.len()];

/// A group of settings that is written to the keyboard as a whole.
pub enum Section {
    Light(Light),
    Colors(Colors),
    Actions(Actions),
    Settings(Settings),
}

/// The keyboard does not report its settings, so the last written ones are kept in a file.
pub struct Saved {
    pub light: Light,
    pub colors: Colors,
    pub actions: Actions,
    pub settings: Settings,
}

impl Default for Saved {
    fn default() -> Self {
        parse(&glib::KeyFile::new())
    }
}

fn path() -> PathBuf {
    glib::user_config_dir().join("langtu-screen/keyboard.ini")
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("{r:02x}{g:02x}{b:02x}")
}

fn read(path: &Path) -> Result<glib::KeyFile> {
    let file = glib::KeyFile::new();
    match file.load_from_file(path, glib::KeyFileFlags::NONE) {
        Err(error) if !error.matches(glib::FileError::Noent) => Err(trf!(
            "Could not read {}: {error}",
            "Не удалось прочитать {}: {error}",
            path.display()
        )
        .into()),
        _ => Ok(file),
    }
}

fn parse(file: &glib::KeyFile) -> Saved {
    let bytes = |group: &str, key: &str| {
        file.string(group, key)
            .ok()
            .and_then(|value| crate::color_argument(&value).ok())
    };
    let number = |group: &str, key: &str, valid: &dyn Fn(u8) -> bool, default: u8| {
        file.integer(group, key)
            .ok()
            .and_then(|value| u8::try_from(value).ok())
            .filter(|&value| valid(value))
            .unwrap_or(default)
    };
    let flag = |group: &str, key: &str| file.boolean(group, key).unwrap_or(false);
    let level = |value| (1..=5).contains(&value);
    let known = |mode| usb::EFFECTS.iter().any(|effect| effect.mode == mode);
    Saved {
        light: Light {
            mode: number("light", "mode", &known, 1),
            color: bytes("light", "color").unwrap_or([255, 241, 218]),
            rainbow: flag("light", "rainbow"),
            brightness: number("light", "brightness", &level, 3),
            speed: number("light", "speed", &level, 3),
            reverse: flag("light", "reverse"),
        },
        colors: KEYS
            .each_ref()
            .map(|key| bytes("colors", &key.code.to_string()).unwrap_or_default()),
        actions: KEYS.each_ref().map(|key| {
            bytes("keys", &key.code.to_string())
                .and_then(Action::from_bytes)
                .unwrap_or_default()
        }),
        settings: Settings {
            sleep: number(
                "settings",
                "sleep",
                &|value| value <= 3,
                usb::Settings::default().sleep,
            ),
            response: number(
                "settings",
                "response",
                &level,
                usb::Settings::default().response,
            ),
            block_alt_tab: flag("settings", "block-alt-tab"),
            block_alt_f4: flag("settings", "block-alt-f4"),
            block_win: flag("settings", "block-win"),
        },
    }
}

fn update(file: &glib::KeyFile, section: &Section) {
    match section {
        Section::Light(light) => {
            file.set_integer("light", "mode", light.mode.into());
            file.set_string("light", "color", &hex(light.color));
            file.set_boolean("light", "rainbow", light.rainbow);
            file.set_integer("light", "brightness", light.brightness.into());
            file.set_integer("light", "speed", light.speed.into());
            file.set_boolean("light", "reverse", light.reverse);
        }
        Section::Colors(colors) => {
            file.set_integer("light", "mode", usb::PER_KEY.into());
            for (key, color) in KEYS.iter().zip(colors) {
                file.set_string("colors", &key.code.to_string(), &hex(*color));
            }
        }
        Section::Actions(actions) => {
            // Fails only when there is no such group yet.
            let _ = file.remove_group("keys");
            for (key, action) in KEYS.iter().zip(actions) {
                if let Some(bytes) = action.0 {
                    file.set_string("keys", &key.code.to_string(), &hex(bytes));
                }
            }
        }
        Section::Settings(settings) => {
            file.set_integer("settings", "sleep", settings.sleep.into());
            file.set_integer("settings", "response", settings.response.into());
            file.set_boolean("settings", "block-alt-tab", settings.block_alt_tab);
            file.set_boolean("settings", "block-alt-f4", settings.block_alt_f4);
            file.set_boolean("settings", "block-win", settings.block_win);
        }
    }
}

pub fn load() -> Result<Saved> {
    Ok(parse(&read(&path())?))
}

/// The interface language chosen in the settings: "ru", "en" or nothing for the system one.
pub fn language() -> Option<String> {
    // Not `read`: its error message would need the language that is being looked up.
    let file = glib::KeyFile::new();
    file.load_from_file(path(), glib::KeyFileFlags::NONE).ok()?;
    Some(file.string("app", "language").ok()?.into())
}

pub fn set_language(language: &str) -> Result<()> {
    let path = path();
    let file = read(&path)?;
    file.set_string("app", "language", language);
    save(&file, &path).map_err(Into::into)
}

fn save(file: &glib::KeyFile, path: &Path) -> std::result::Result<(), String> {
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|error| error.to_string())?;
    file.save_to_file(path).map_err(|error| error.to_string())
}

/// Writes the settings to the keyboard and remembers them.
pub fn apply(section: &Section) -> Result<()> {
    let path = path();
    // An unreadable file must stop the write before it reaches the keyboard.
    read(&path)?;
    match section {
        Section::Light(light) => usb::lighting(*light)?,
        Section::Colors(colors) => usb::key_colors(colors)?,
        Section::Actions(actions) => usb::key_actions(actions)?,
        Section::Settings(settings) => usb::settings(*settings)?,
    }
    // Read again: the language may have been changed during the write.
    let file = read(&path)?;
    update(&file, section);
    save(&file, &path)
        .map_err(|error| {
            trf!("The keyboard accepted the settings, but they could not be saved on the computer: {error}", "Клавиатура приняла настройки, но сохранить их на компьютере не удалось: {error}"
            )
            .into()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_survive_a_round_trip() {
        let file = glib::KeyFile::new();
        let light = Light {
            mode: 18,
            color: [1, 2, 3],
            rainbow: true,
            brightness: 4,
            speed: 5,
            reverse: true,
        };
        let mut actions = [Action(None); KEYS.len()];
        actions[3] = Action(Some([2, 1, 6]));
        let mut colors = [[0; 3]; KEYS.len()];
        colors[5] = [255, 0, 128];
        let settings = Settings {
            sleep: 0,
            response: 5,
            block_alt_tab: true,
            block_alt_f4: false,
            block_win: true,
        };
        update(&file, &Section::Actions(actions));
        update(&file, &Section::Settings(settings));
        update(&file, &Section::Light(light));
        let saved = parse(&file);
        assert_eq!(saved.light, light);
        assert_eq!(saved.actions, actions);
        assert_eq!(saved.settings, settings);
        update(&file, &Section::Colors(colors));
        let saved = parse(&file);
        assert_eq!((saved.light.mode, saved.colors), (usb::PER_KEY, colors));
        actions[3] = Action(None);
        update(&file, &Section::Actions(actions));
        assert_eq!(parse(&file).actions, actions);
    }

    #[test]
    fn invalid_values_fall_back_to_defaults() {
        let file = glib::KeyFile::new();
        file.set_integer("light", "mode", 77);
        file.set_integer("settings", "sleep", 9);
        file.set_string("keys", &KEYS[0].code.to_string(), "060001");
        let saved = parse(&file);
        assert_eq!((saved.light.mode, saved.settings.sleep), (1, 2));
        assert_eq!(saved.actions[0], Action(None));
    }
}
