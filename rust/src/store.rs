use crate::Result;
use crate::keys::{Action, KEYS, MACRO};
use crate::lang::{tr, trf};
use crate::macros::{self, Macros};
use crate::usb::{self, Light, Settings};
pub use crate::usb::{Actions, Colors};
use gtk::glib;
use std::path::{Path, PathBuf};

/// A group of settings that is written to the keyboard as a whole.
pub enum Section {
    Light(Light),
    Colors(Colors),
    Actions(Actions),
    FnActions(Actions),
    Macros(Macros),
    Settings(Settings),
}

/// The keyboard does not report its settings, so the last written ones are kept in a file.
pub struct Saved {
    pub light: Light,
    pub colors: Colors,
    pub actions: Actions,
    pub fn_actions: Actions,
    pub macros: Macros,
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

fn profiles_path() -> PathBuf {
    path().with_file_name("profiles.ini")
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
    let actions = |group: &str| {
        KEYS.each_ref().map(|key| {
            file.string(group, &key.code.to_string())
                .ok()
                .and_then(|value| parse_action(&value))
                .unwrap_or_default()
        })
    };
    Saved {
        light: Light {
            // The defaults come from the layout file of the vendor program.
            mode: number("light", "mode", &known, 11),
            color: bytes("light", "color").unwrap_or([255, 241, 218]),
            rainbow: file.boolean("light", "rainbow").unwrap_or(true),
            brightness: number("light", "brightness", &level, 5),
            speed: number("light", "speed", &level, 3),
            reverse: flag("light", "reverse"),
        },
        colors: KEYS
            .each_ref()
            .map(|key| bytes("colors", &key.code.to_string()).unwrap_or_default()),
        actions: actions("keys"),
        fn_actions: actions("fn-keys"),
        macros: std::array::from_fn(|index| {
            file.string("macros", &index.to_string())
                .ok()
                .and_then(|text| macros::parse(&text))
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

fn parse_action(value: &str) -> Option<Action> {
    // Only macros need the fourth byte.
    let bytes = if value.len() == 8 {
        u32::from_str_radix(value, 16).ok()?.to_be_bytes()
    } else {
        let [kind, first, second] = crate::color_argument(value).ok()?;
        [kind, first, second, 0]
    };
    Action::from_bytes(bytes)
}

fn update_actions(file: &glib::KeyFile, group: &str, actions: &Actions) {
    // Fails only when there is no such group yet.
    let _ = file.remove_group(group);
    for (key, action) in KEYS.iter().zip(actions) {
        if let Some(bytes) = action.0 {
            let text = match bytes {
                [MACRO, ..] => format!("{:08x}", u32::from_be_bytes(bytes)),
                [kind, first, second, _] => hex([kind, first, second]),
            };
            file.set_string(group, &key.code.to_string(), &text);
        }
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
        Section::Actions(actions) => update_actions(file, "keys", actions),
        Section::FnActions(actions) => update_actions(file, "fn-keys", actions),
        Section::Macros(macros) => {
            for (index, steps) in macros.iter().enumerate() {
                file.set_string("macros", &index.to_string(), &macros::format(steps));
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
        Section::FnActions(actions) => usb::fn_actions(actions)?,
        Section::Macros(macros) => usb::key_macros(macros)?,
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

/// Writes every setting to the keyboard and remembers it.
fn apply_all(saved: Saved) -> Result<()> {
    let own_colors = saved.light.mode == usb::PER_KEY;
    if own_colors {
        usb::require_cable()?;
    }
    for section in [
        Section::Macros(saved.macros),
        Section::Actions(saved.actions),
        Section::FnActions(saved.fn_actions),
        Section::Settings(saved.settings),
    ] {
        apply(&section)?;
    }
    if own_colors {
        return apply(&Section::Colors(saved.colors));
    }
    // Key colours stay ready for use even when another effect is on.
    let path = path();
    let file = read(&path)?;
    update(&file, &Section::Colors(saved.colors));
    save(&file, &path)?;
    apply(&Section::Light(saved.light))
}

/// Brings back the lighting after colours that were not stored.
#[cfg(not(windows))]
pub fn restore_lighting() -> Result<()> {
    let saved = load()?;
    if saved.light.mode == usb::PER_KEY {
        usb::key_colors(&saved.colors)?;
    } else {
        usb::lighting(saved.light)?;
    }
    Ok(())
}

pub fn apply_defaults() -> Result<()> {
    apply_all(Saved::default())
}

/// The group of a profile in the file: its number, since a name may hold any characters.
fn profile_group(file: &glib::KeyFile, name: &str) -> Option<String> {
    file.groups()
        .iter()
        .map(|group| group.to_string())
        .find(|group| file.string(group, "name").is_ok_and(|other| other == name))
}

pub fn profiles() -> Result<Vec<String>> {
    let file = read(&profiles_path())?;
    Ok(file
        .groups()
        .iter()
        .filter_map(|group| file.string(group, "name").ok())
        .map(Into::into)
        .collect())
}

fn add_profile(file: &glib::KeyFile, name: &str, current: &glib::KeyFile) {
    let group = profile_group(file, name).unwrap_or_else(|| {
        (1..)
            .map(|number: u32| number.to_string())
            .find(|group| !file.has_group(group))
            .unwrap()
    });
    // The language belongs to the program. Fails only when it has not been chosen.
    let _ = current.remove_group("app");
    file.set_string(&group, "name", name);
    file.set_string(&group, "data", &current.to_data());
}

fn profile(file: &glib::KeyFile, name: &str) -> Option<Saved> {
    let data = file.string(&profile_group(file, name)?, "data").ok()?;
    let settings = glib::KeyFile::new();
    settings
        .load_from_data(&data, glib::KeyFileFlags::NONE)
        .ok()?;
    Some(parse(&settings))
}

/// Keeps the last written settings under a name. A profile with this name is replaced.
pub fn save_profile(name: &str) -> Result<()> {
    let path = profiles_path();
    let file = read(&path)?;
    add_profile(&file, name, &read(&self::path())?);
    save(&file, &path).map_err(Into::into)
}

pub fn delete_profile(name: &str) -> Result<()> {
    let path = profiles_path();
    let file = read(&path)?;
    if let Some(group) = profile_group(&file, name) {
        file.remove_group(&group)?;
    }
    save(&file, &path).map_err(Into::into)
}

pub fn apply_profile(name: &str) -> Result<()> {
    let saved = profile(&read(&profiles_path())?, name).ok_or(tr(
        "The profile is missing or damaged.",
        "Профиль отсутствует или повреждён.",
    ))?;
    apply_all(saved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::macros::Step;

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
        actions[3] = Action(Some([2, 1, 6, 0]));
        let mut fn_actions = actions;
        fn_actions[20] = Action(Some([6, 2, 1, 5]));
        let mut macros = Macros::default();
        macros[2] = vec![Step::key(4, true, 30), Step::key(4, false, 40)];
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
        update(&file, &Section::FnActions(fn_actions));
        update(&file, &Section::Macros(macros.clone()));
        update(&file, &Section::Settings(settings));
        update(&file, &Section::Light(light));
        let saved = parse(&file);
        assert_eq!(saved.light, light);
        assert_eq!(saved.actions, actions);
        assert_eq!(saved.fn_actions, fn_actions);
        assert_eq!(saved.macros, macros);
        assert_eq!(saved.settings, settings);
        update(&file, &Section::Colors(colors));
        let saved = parse(&file);
        assert_eq!((saved.light.mode, saved.colors), (usb::PER_KEY, colors));
        actions[3] = Action(None);
        update(&file, &Section::Actions(actions));
        assert_eq!(parse(&file).actions, actions);
    }

    #[test]
    fn profiles_keep_settings_under_any_name() {
        let file = glib::KeyFile::new();
        let current = |speed| {
            let file = glib::KeyFile::new();
            file.set_string("app", "language", "ru");
            file.set_integer("light", "speed", speed);
            file
        };
        add_profile(&file, "Игры [1]\n=", &current(5));
        add_profile(&file, "Работа", &current(1));
        add_profile(&file, "Работа", &current(2));
        assert_eq!(file.groups().len(), 2);
        let reloaded = glib::KeyFile::new();
        reloaded
            .load_from_data(&file.to_data(), glib::KeyFileFlags::NONE)
            .unwrap();
        assert_eq!(profile(&reloaded, "Игры [1]\n=").unwrap().light.speed, 5);
        assert_eq!(profile(&reloaded, "Работа").unwrap().light.speed, 2);
        assert!(profile(&reloaded, "Нет").is_none());
        assert!(!reloaded.to_data().contains("language"));
    }

    #[test]
    fn invalid_values_fall_back_to_defaults() {
        let file = glib::KeyFile::new();
        file.set_integer("light", "mode", 77);
        file.set_integer("settings", "sleep", 9);
        file.set_string("keys", &KEYS[0].code.to_string(), "060001");
        let saved = parse(&file);
        assert_eq!((saved.light.mode, saved.settings.sleep), (11, 2));
        assert!(saved.light.rainbow);
        assert_eq!(saved.actions[0], Action(None));
    }
}
