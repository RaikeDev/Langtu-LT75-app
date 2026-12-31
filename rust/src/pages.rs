use crate::keyboard::{self, Palette};
use crate::keys::{self, Action, FN, KEYS};
use crate::lang::{tr, trf};
use crate::store::{self, Actions, Colors, Section};
use crate::usb::{self, EFFECTS, Light, Motion, PER_KEY, Settings};
use adw::prelude::*;
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A settings page and the button that writes it to the keyboard.
pub struct Page {
    pub widget: gtk::ScrolledWindow,
    pub apply: gtk::Button,
}

pub type Submit = Rc<dyn Fn(Section)>;

pub fn slider(title: &str, min: f64, max: f64, step: f64) -> (adw::ActionRow, gtk::Scale) {
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, min, max, step);
    scale.set_draw_value(true);
    scale.set_value_pos(gtk::PositionType::Left);
    scale.set_width_request(200);
    scale.set_valign(gtk::Align::Center);
    let row = adw::ActionRow::builder().title(title).build();
    row.add_suffix(&scale);
    scale.update_property(&[gtk::accessible::Property::Label(title)]);
    (row, scale)
}

fn button(label: &str) -> gtk::Button {
    gtk::Button::builder()
        .label(label)
        .valign(gtk::Align::Center)
        .build()
}

fn page(groups: &[&adw::PreferencesGroup]) -> Page {
    let apply = gtk::Button::builder()
        .label(tr("Write to the keyboard", "Записать в клавиатуру"))
        .halign(gtk::Align::Center)
        .css_classes(["pill", "suggested-action"])
        .build();
    // PreferencesPage is narrower than the keyboard layout.
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(24)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(12)
        .margin_end(12)
        .build();
    for group in groups {
        content.append(*group);
    }
    content.append(&apply);
    let clamp = adw::Clamp::builder()
        .maximum_size(820)
        .tightening_threshold(820)
        .child(&content)
        .build();
    let widget = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&clamp)
        .build();
    Page { widget, apply }
}

fn color_row(title: &str, [r, g, b]: [u8; 3]) -> (adw::ActionRow, gtk::ColorDialogButton) {
    let dialog = gtk::ColorDialog::builder().with_alpha(false).build();
    let button = gtk::ColorDialogButton::new(Some(dialog));
    button.set_valign(gtk::Align::Center);
    let channel = |value: u8| f32::from(value) / 255.0;
    button.set_rgba(&gdk::RGBA::new(channel(r), channel(g), channel(b), 1.0));
    let row = adw::ActionRow::builder()
        .title(title)
        .activatable_widget(&button)
        .build();
    row.add_suffix(&button);
    (row, button)
}

fn rgb(button: &gtk::ColorDialogButton) -> [u8; 3] {
    let color = button.rgba();
    [color.red(), color.green(), color.blue()].map(|channel| (channel * 255.0).round() as u8)
}

pub fn lighting(light: Light, colors: Colors, submit: Submit) -> Page {
    let names = EFFECTS
        .each_ref()
        .map(|effect| tr(effect.english, effect.russian));
    let effect = adw::ComboRow::builder()
        .title(tr("Effect", "Эффект"))
        .model(&gtk::StringList::new(&names))
        .build();
    let rainbow = adw::SwitchRow::builder()
        .title(tr("Rainbow", "Разноцветный"))
        .active(light.rainbow)
        .build();
    let (color_row, color) = color_row(tr("Colour", "Цвет"), light.color);
    let (brightness_row, brightness) = slider(tr("Brightness", "Яркость"), 1.0, 5.0, 1.0);
    let (speed_row, speed) = slider(tr("Speed", "Скорость"), 1.0, 5.0, 1.0);
    brightness.set_value(light.brightness.into());
    speed.set_value(light.speed.into());
    let direction = adw::ComboRow::builder()
        .title(tr("Direction", "Направление"))
        .build();
    let group = adw::PreferencesGroup::new();
    group.add(&effect);
    group.add(&rainbow);
    group.add(&color_row);
    group.add(&brightness_row);
    group.add(&speed_row);
    group.add(&direction);

    let keys = KEYS
        .each_ref()
        .map(|key| gtk::Button::with_label(key.name()));
    let palette = Rc::new(Palette::new(&keys));
    palette.show(&colors);
    let colors = Rc::new(RefCell::new(colors));
    let (brush_row, brush) = self::color_row(tr("Brush colour", "Цвет кисти"), [255, 128, 0]);
    let fill = button(tr("Paint", "Закрасить"));
    let clear = button(tr("Turn off", "Погасить"));
    let all = adw::ActionRow::builder()
        .title(tr("All keys", "Все клавиши"))
        .build();
    all.add_suffix(&fill);
    all.add_suffix(&clear);
    let painting = adw::PreferencesGroup::builder()
        .title(tr("Key colours", "Цвет клавиш"))
        .description(tr(
            "Choose a brush colour and click the keys. A second click turns the key off.",
            "Выбери цвет кисти и нажимай на клавиши. Повторное нажатие гасит клавишу.",
        ))
        .build();
    painting.add(&brush_row);
    painting.add(&all);
    painting.add(&keyboard::layout(&keys));
    for (index, key) in keys.iter().enumerate() {
        key.connect_clicked(glib::clone!(
            #[strong]
            colors,
            #[strong]
            palette,
            #[weak]
            brush,
            move |_| {
                let mut colors = colors.borrow_mut();
                let color = rgb(&brush);
                colors[index] = if colors[index] == color {
                    [0; 3]
                } else {
                    color
                };
                palette.show(&colors);
            }
        ));
    }
    fill.connect_clicked(glib::clone!(
        #[strong]
        colors,
        #[strong]
        palette,
        #[weak]
        brush,
        move |_| {
            *colors.borrow_mut() = [rgb(&brush); KEYS.len()];
            palette.show(&colors.borrow());
        }
    ));
    clear.connect_clicked(glib::clone!(
        #[strong]
        colors,
        move |_| {
            *colors.borrow_mut() = [[0; 3]; KEYS.len()];
            palette.show(&colors.borrow());
        }
    ));

    let page = page(&[&group, &painting]);
    let refresh = glib::clone!(
        #[weak]
        effect,
        #[weak]
        rainbow,
        #[weak]
        color_row,
        #[weak]
        brightness_row,
        #[weak]
        speed_row,
        #[weak]
        direction,
        #[weak]
        painting,
        move || {
            let selected = &EFFECTS[effect.selected() as usize];
            let lit = selected.mode != 0 && selected.mode != PER_KEY;
            rainbow.set_visible(selected.colored);
            color_row.set_visible(selected.colored && !rainbow.is_active());
            brightness_row.set_visible(lit);
            speed_row.set_visible(selected.motion != Motion::Still);
            let names: Option<&[&str]> = match selected.motion {
                Motion::Horizontal => Some(&[tr("Right", "Вправо"), tr("Left", "Влево")]),
                Motion::Vertical => Some(&[tr("Up", "Вверх"), tr("Down", "Вниз")]),
                _ => None,
            };
            direction.set_visible(names.is_some());
            if let Some(names) = names {
                let current = direction.selected();
                direction.set_model(Some(&gtk::StringList::new(names)));
                if current != gtk::INVALID_LIST_POSITION {
                    direction.set_selected(current);
                }
            }
            painting.set_visible(selected.mode == PER_KEY);
        }
    );
    let position = EFFECTS.iter().position(|item| item.mode == light.mode);
    effect.set_selected(position.unwrap_or(0) as u32);
    refresh();
    if direction.is_visible() {
        direction.set_selected(light.reverse.into());
    }
    effect.connect_selected_notify(glib::clone!(
        #[strong]
        refresh,
        move |_| refresh()
    ));
    rainbow.connect_active_notify(move |_| refresh());
    page.apply.connect_clicked(move |_| {
        let mode = EFFECTS[effect.selected() as usize].mode;
        submit(if mode == PER_KEY {
            Section::Colors(*colors.borrow())
        } else {
            Section::Light(Light {
                mode,
                color: rgb(&color),
                rainbow: rainbow.is_active(),
                brightness: brightness.value() as u8,
                speed: speed.value() as u8,
                reverse: direction.is_visible() && direction.selected() == 1,
            })
        });
    });
    page
}

const MODIFIERS: [(&str, u8); 4] = [("Ctrl", 1), ("Shift", 2), ("Alt", 4), ("Win", 8)];

pub fn keymap(actions: Actions, submit: Submit) -> Page {
    let actions = Rc::new(RefCell::new(actions));
    let selected = Rc::new(Cell::new(0));
    // Set while the rows are being filled, so that they do not edit the key they show.
    let filling = Rc::new(Cell::new(false));
    let (names, choices): (Vec<_>, Vec<_>) = keys::choices().into_iter().unzip();

    let buttons = KEYS
        .each_ref()
        .map(|key| gtk::ToggleButton::with_label(key.name()));
    for (key, button) in KEYS.iter().zip(&buttons) {
        if key.code == FN {
            button.set_sensitive(false);
            button.set_tooltip_text(Some(tr(
                "The Fn key cannot be remapped",
                "Клавишу Fn переназначить нельзя",
            )));
        }
    }
    for button in &buttons[1..] {
        button.set_group(Some(&buttons[0]));
    }
    let map = adw::PreferencesGroup::builder()
        .title(tr("Main layer", "Основной слой"))
        .description(tr(
            "Writing replaces the assignments of all keys, including those made in another \
                 program. Fn combinations stay the same.",
            "Запись заменяет назначения всех клавиш, в том числе сделанные в другой программе. \
                 Сочетания с Fn не меняются.",
        ))
        .build();
    let reset = button(tr("Restore defaults", "Вернуть исходные"));
    map.set_header_suffix(Some(&reset));
    map.add(&keyboard::layout(&buttons));

    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let action = adw::ComboRow::builder()
        .title(tr("Action", "Действие"))
        .model(&gtk::StringList::new(&names))
        .expression(gtk::PropertyExpression::new(
            gtk::StringObject::static_type(),
            None::<gtk::Expression>,
            "string",
        ))
        .search_match_mode(gtk::StringFilterMatchMode::Substring)
        .enable_search(true)
        .build();
    let toggles = MODIFIERS.map(|(name, _)| gtk::ToggleButton::with_label(name));
    let linked = gtk::Box::builder()
        .valign(gtk::Align::Center)
        .css_classes(["linked"])
        .build();
    for toggle in &toggles {
        linked.append(toggle);
    }
    let modifiers = adw::ActionRow::builder()
        .title(tr("Together with", "Вместе с"))
        .build();
    modifiers.add_suffix(&linked);
    let assignment = adw::PreferencesGroup::new();
    assignment.add(&action);
    assignment.add(&modifiers);

    let page = page(&[&map, &assignment]);
    let choices = Rc::new(choices);
    let show = Rc::new(glib::clone!(
        #[strong]
        actions,
        #[strong]
        selected,
        #[strong]
        filling,
        #[strong]
        choices,
        #[strong]
        buttons,
        #[strong]
        toggles,
        #[weak]
        action,
        #[weak]
        modifiers,
        #[weak]
        assignment,
        move || {
            let actions = actions.borrow();
            for (button, action) in buttons.iter().zip(actions.iter()) {
                if action.0.is_some() {
                    button.add_css_class("changed");
                } else {
                    button.remove_css_class("changed");
                }
            }
            let (plain, mask) = actions[selected.get()].split();
            let position = choices.iter().position(|choice| *choice == plain);
            filling.set(true);
            assignment.set_title(&glib::markup_escape_text(&trf!(
                "Key {}",
                "Клавиша {}",
                KEYS[selected.get()].name()
            )));
            action.set_selected(position.unwrap_or(0) as u32);
            for (toggle, (_, bit)) in toggles.iter().zip(MODIFIERS) {
                toggle.set_active(mask & bit != 0);
            }
            modifiers.set_visible(matches!(plain.0, Some([2, 0, code]) if code != 0));
            filling.set(false);
        }
    ));
    let edit = Rc::new(glib::clone!(
        #[strong]
        actions,
        #[strong]
        selected,
        #[strong]
        filling,
        #[strong]
        show,
        #[strong]
        toggles,
        #[weak]
        action,
        move || {
            if filling.get() {
                return;
            }
            let plain = choices
                .get(action.selected() as usize)
                .copied()
                .unwrap_or_default();
            let mask = toggles
                .iter()
                .zip(MODIFIERS)
                .filter(|(toggle, _)| toggle.is_active())
                .fold(0, |mask, (_, (_, bit))| mask | bit);
            let combined = matches!(plain.0, Some([2, 0, code]) if code != 0);
            actions.borrow_mut()[selected.get()] = if combined {
                plain.with_modifiers(mask)
            } else {
                plain
            };
            show();
        }
    ));
    for (index, button) in buttons.iter().enumerate() {
        button.connect_toggled(glib::clone!(
            #[strong]
            selected,
            #[strong]
            show,
            move |button| {
                if button.is_active() {
                    selected.set(index);
                    show();
                }
            }
        ));
    }
    buttons[0].set_active(true);
    action.connect_selected_notify(glib::clone!(
        #[strong]
        edit,
        move |_| edit()
    ));
    for toggle in &toggles {
        toggle.connect_toggled(glib::clone!(
            #[strong]
            edit,
            move |_| edit()
        ));
    }
    reset.connect_clicked(glib::clone!(
        #[strong]
        actions,
        move |_| {
            *actions.borrow_mut() = [Action(None); KEYS.len()];
            show();
        }
    ));
    page.apply
        .connect_clicked(move |_| submit(Section::Actions(*actions.borrow())));
    page
}

pub fn settings(settings: Settings, clock: &gtk::Button, submit: Submit) -> Page {
    let time = adw::PreferencesGroup::builder()
        .title(tr("Screen", "Экранчик"))
        .build();
    let clock_row = adw::ActionRow::builder()
        .title(tr("Clock", "Часы"))
        .subtitle(tr(
            "Send the system time in 24-hour format",
            "Передать системное время в 24-часовом формате",
        ))
        .activatable_widget(clock)
        .build();
    clock.set_valign(gtk::Align::Center);
    clock_row.add_suffix(clock);
    time.add(&clock_row);

    const LANGUAGES: [&str; 3] = ["", "en", "ru"];
    let current = store::language().unwrap_or_default();
    let language = adw::ComboRow::builder()
        .title(tr("Language", "Язык"))
        .subtitle(tr(
            "Changes after the program is restarted",
            "Сменится после перезапуска программы",
        ))
        .model(&gtk::StringList::new(&[
            tr("As in the system", "Как в системе"),
            "English",
            "Русский",
        ]))
        .selected(
            LANGUAGES
                .iter()
                .position(|&code| code == current)
                .unwrap_or(0) as u32,
        )
        .build();
    language.connect_selected_notify(|language| {
        if let Err(error) = store::set_language(LANGUAGES[language.selected() as usize]) {
            language.set_subtitle(&glib::markup_escape_text(&error.to_string()));
        }
    });
    let program = adw::PreferencesGroup::builder()
        .title(tr("Program", "Программа"))
        .build();
    program.add(&language);

    let sleep = adw::ComboRow::builder()
        .title(tr("Sleep when idle", "Засыпать без нажатий"))
        .model(&gtk::StringList::new(&[
            tr("Never", "Никогда"),
            tr("After 5 minutes", "Через 5 минут"),
            tr("After 15 minutes", "Через 15 минут"),
            tr("After 30 minutes", "Через 30 минут"),
        ]))
        .selected(settings.sleep.into())
        .build();
    let (response_row, response) =
        slider(tr("Key response delay", "Задержка нажатия"), 1.0, 5.0, 1.0);
    response_row.set_subtitle(tr(
        "1 is the fastest. Raise it if keys register twice",
        "1 быстрее всего. Если клавиши срабатывают дважды, увеличь значение",
    ));
    response.set_value(settings.response.into());
    let work = adw::PreferencesGroup::builder()
        .title(tr("Keyboard behaviour", "Работа клавиатуры"))
        .build();
    work.add(&sleep);
    work.add(&response_row);

    let switch = |title: &str, active: bool| {
        adw::SwitchRow::builder()
            .title(title)
            .active(active)
            .build()
    };
    let win = switch(tr("Win key", "Клавиша Win"), settings.block_win);
    let alt_tab = switch("Alt + Tab", settings.block_alt_tab);
    let alt_f4 = switch("Alt + F4", settings.block_alt_f4);
    let block = adw::PreferencesGroup::builder()
        .title(tr("Blocking", "Блокировка"))
        .description(tr(
            "The keyboard stops sending the selected keys and combinations.",
            "Клавиатура перестаёт отправлять отмеченные клавиши и сочетания.",
        ))
        .build();
    block.add(&win);
    block.add(&alt_tab);
    block.add(&alt_f4);

    let page = page(&[&time, &program, &work, &block]);
    page.apply.connect_clicked(move |_| {
        submit(Section::Settings(usb::Settings {
            sleep: sleep.selected() as u8,
            response: response.value() as u8,
            block_alt_tab: alt_tab.is_active(),
            block_alt_f4: alt_f4.is_active(),
            block_win: win.is_active(),
        }));
    });
    page
}
