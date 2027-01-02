use crate::keys::{FN, KEYS};
use crate::lang::{tr, trf};
use crate::macros::{self, BUTTONS, MIN_DELAY, Macros, Step};
use crate::pages::{Page, Request, Submit, button, page};
use crate::store::Section;
use adw::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

struct Recorder {
    macros: RefCell<Macros>,
    current: Cell<usize>,
    recording: Cell<bool>,
    /// The time of the previous event in this recording.
    last: Cell<Option<Instant>>,
    held: RefCell<Vec<u8>>,
}

impl Recorder {
    fn event(&self, code: u8, down: bool) {
        if !self.recording.get() {
            return;
        }
        let mut held = self.held.borrow_mut();
        // A held key repeats, and the recording may start with a key already down.
        if held.contains(&code) == down {
            return;
        }
        if down {
            held.push(code);
        } else {
            held.retain(|&other| other != code);
        }
        let now = Instant::now();
        let steps = &mut self.macros.borrow_mut()[self.current.get()];
        if let (Some(step), Some(last)) = (steps.last_mut(), self.last.get()) {
            let passed = now.duration_since(last).as_millis();
            step.delay = passed.clamp(MIN_DELAY.into(), u16::MAX.into()) as u16;
        }
        steps.push(Step::key(code, down, MIN_DELAY));
        self.last.set(Some(now));
    }

    /// Ends the recording. No key may stay pressed after the macro.
    fn stop(&self) {
        self.recording.set(false);
        self.last.set(None);
        let steps = &mut self.macros.borrow_mut()[self.current.get()];
        for code in self.held.take().into_iter().rev() {
            steps.push(Step::key(code, false, MIN_DELAY));
        }
    }
}

fn show_steps(list: &gtk::ListBox, recorder: &Rc<Recorder>) {
    list.remove_all();
    let steps = recorder.macros.borrow()[recorder.current.get()].clone();
    list.set_visible(!steps.is_empty());
    for (index, step) in steps.into_iter().enumerate() {
        let action = if step.is_down() {
            tr("Press", "Нажать")
        } else {
            tr("Release", "Отпустить")
        };
        let row = adw::ActionRow::builder()
            .use_markup(false)
            .title(format!("{action} {}", step.name()))
            .build();
        let delay = gtk::SpinButton::with_range(MIN_DELAY.into(), u16::MAX.into(), 10.0);
        delay.set_valign(gtk::Align::Center);
        delay.set_value(step.delay.into());
        delay.set_tooltip_text(Some(tr("Pause after the step, ms", "Пауза после шага, мс")));
        delay.connect_value_changed(glib::clone!(
            #[strong]
            recorder,
            move |delay| {
                let mut macros = recorder.macros.borrow_mut();
                if let Some(step) = macros[recorder.current.get()].get_mut(index) {
                    step.delay = delay.value() as u16;
                }
            }
        ));
        let delete = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .tooltip_text(tr("Delete the step", "Удалить шаг"))
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        delete.connect_clicked(glib::clone!(
            #[strong]
            recorder,
            #[weak]
            list,
            move |_| {
                recorder.macros.borrow_mut()[recorder.current.get()].remove(index);
                show_steps(&list, &recorder);
            }
        ));
        row.add_suffix(&delay);
        row.add_suffix(&gtk::Label::new(Some(tr("ms", "мс"))));
        row.add_suffix(&delete);
        list.append(&row);
    }
}

pub fn macros(macros: Macros, submit: Submit) -> Page {
    let recorder = Rc::new(Recorder {
        macros: RefCell::new(macros),
        current: Cell::new(0),
        recording: Cell::new(false),
        last: Cell::new(None),
        held: RefCell::default(),
    });
    let names: Vec<_> = (0..macros::COUNT).map(macros::name).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let choice = adw::ComboRow::builder()
        .title(tr("Macro", "Макрос"))
        .model(&gtk::StringList::new(&names))
        .build();
    let record = gtk::ToggleButton::builder()
        .label(tr("Record", "Записать нажатия"))
        .valign(gtk::Align::Center)
        .build();
    let clear = button(tr("Clear", "Очистить"));
    let recording = adw::ActionRow::builder()
        .title(tr("Recording", "Запись"))
        .subtitle(tr(
            "New presses are added to the end together with the pauses",
            "Новые нажатия добавятся в конец вместе с паузами",
        ))
        .build();
    recording.add_suffix(&record);
    recording.add_suffix(&clear);

    // Mouse buttons and keys that the system intercepts cannot be recorded.
    let keys = KEYS.iter().filter(|key| key.code != FN);
    let choices: Rc<Vec<(&str, [Step; 2])>> = Rc::new(
        BUTTONS
            .iter()
            .map(|&(english, russian, code)| {
                let step = |down| Step::button(code, down, 50);
                (tr(english, russian), [step(true), step(false)])
            })
            .chain(keys.map(|key| {
                let step = |down| Step::key(key.code, down, 50);
                (key.name(), [step(true), step(false)])
            }))
            .collect(),
    );
    let names: Vec<_> = choices.iter().map(|(name, _)| *name).collect();
    let single = adw::ComboRow::builder()
        .title(tr("Single press", "Одно нажатие"))
        .model(&gtk::StringList::new(&names))
        .build();
    let add = button(tr("Add", "Добавить"));
    single.add_suffix(&add);

    let group = adw::PreferencesGroup::builder()
        .title(tr("Macros", "Макросы"))
        .description(tr(
            "A macro replays keystrokes by itself. Write the macros, then assign one to a key on the \"Keys\" page.",
            "Макрос сам повторяет нажатия. Запиши макросы в клавиатуру, потом назначь нужный на странице \"Клавиши\".",
        ))
        .build();
    group.add(&choice);
    group.add(&recording);
    group.add(&single);
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    let steps = adw::PreferencesGroup::builder()
        .title(tr("Steps", "Шаги"))
        .build();
    steps.add(&list);
    let page = page(&[&group, &steps]);

    let show = Rc::new(glib::clone!(
        #[strong]
        recorder,
        #[weak]
        steps,
        #[weak]
        list,
        move || {
            show_steps(&list, &recorder);
            steps.set_description(
                (!list.is_visible()).then_some(tr("No steps yet", "Шагов пока нет")),
            );
        }
    ));
    show();
    choice.connect_selected_notify(glib::clone!(
        #[strong]
        recorder,
        #[strong]
        show,
        move |choice| {
            recorder.current.set(choice.selected() as usize);
            show();
        }
    ));
    record.connect_toggled(glib::clone!(
        #[strong]
        recorder,
        #[strong]
        show,
        #[weak]
        choice,
        #[weak]
        single,
        #[weak]
        clear,
        #[weak]
        recording,
        #[weak(rename_to = apply)]
        page.apply,
        move |record| {
            let on = record.is_active();
            if on {
                recorder.recording.set(true);
            } else {
                recording.set_title(tr("Recording", "Запись"));
                recorder.stop();
                show();
            }
            record.set_label(if on {
                tr("Stop", "Остановить")
            } else {
                tr("Record", "Записать нажатия")
            });
            choice.set_sensitive(!on);
            single.set_sensitive(!on);
            clear.set_sensitive(!on);
            apply.set_visible(!on);
        }
    ));
    clear.connect_clicked(glib::clone!(
        #[strong]
        recorder,
        #[strong]
        show,
        move |_| {
            recorder.macros.borrow_mut()[recorder.current.get()].clear();
            show();
        }
    ));
    add.connect_clicked(glib::clone!(
        #[strong]
        recorder,
        #[strong]
        show,
        #[weak]
        single,
        move |_| {
            if let Some((_, steps)) = choices.get(single.selected() as usize) {
                recorder.macros.borrow_mut()[recorder.current.get()].extend(steps);
                show();
            }
        }
    ));

    // Takes the keys before the widgets do, so that Tab and Space are recorded too.
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[strong]
        recorder,
        #[weak]
        recording,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, _, keycode, _| {
            if !recorder.recording.get() {
                return glib::Propagation::Proceed;
            }
            if let Some(code) = macros::recorded(keycode) {
                recorder.event(code, true);
                let count = recorder.macros.borrow()[recorder.current.get()].len();
                recording.set_title(&trf!("Steps: {count}", "Шагов: {count}"));
            }
            glib::Propagation::Stop
        }
    ));
    keys.connect_key_released(glib::clone!(
        #[strong]
        recorder,
        move |_, _, keycode, _| {
            if let Some(code) = macros::recorded(keycode) {
                recorder.event(code, false);
            }
        }
    ));
    page.widget.add_controller(keys);
    page.apply.connect_clicked(move |_| {
        submit(Request::Section(Section::Macros(
            recorder.macros.borrow().clone(),
        )));
    });
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_skips_repeats_and_releases_held_keys() {
        let recorder = Recorder {
            macros: RefCell::default(),
            current: Cell::new(3),
            recording: Cell::new(false),
            last: Cell::new(None),
            held: RefCell::default(),
        };
        recorder.event(4, true);
        assert!(recorder.macros.borrow()[3].is_empty());
        recorder.recording.set(true);
        recorder.event(40, false);
        for code in [0xe1, 4, 4] {
            recorder.event(code, true);
        }
        recorder.event(4, false);
        recorder.stop();
        let steps: Vec<_> = recorder.macros.borrow()[3]
            .iter()
            .map(|step| (step.name(), step.is_down()))
            .collect();
        let expected = [("Shift", true), ("A", true), ("A", false), ("Shift", false)];
        assert_eq!(steps, expected);
    }
}
