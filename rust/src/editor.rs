use crate::lang::{tr, trf};
use crate::pages::{self, Page, Submit, slider};
use crate::store::{self, Section};
use crate::{TITLE, clock, image, keyboard, upload_payload, usb};
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

struct State {
    document: Option<Arc<image::Document>>,
    view: image::View,
    drag_start: (f64, f64),
    current: usize,
    speed: f64,
    playing: bool,
    next: Instant,
    busy: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            document: None,
            view: image::View::default(),
            drag_start: (0.0, 0.0),
            current: 0,
            speed: 1.0,
            playing: false,
            next: Instant::now(),
            busy: false,
        }
    }
}

fn replaces() -> &'static str {
    tr(
        "The contents of slot 1 will be replaced. They cannot be saved: the keyboard does not give them back.",
        "Содержимое слота 1 заменится. Сохранить его нельзя: клавиатура не отдаёт записанное.",
    )
}

fn wait() -> &'static str {
    tr(
        "Wait for the current operation to finish.",
        "Дождись завершения текущей операции.",
    )
}

enum Work {
    Open(String, Result<image::Document, String>),
    Write(Result<String, String>),
    Progress(f64),
}

struct Editor {
    state: RefCell<State>,
    connected: Cell<bool>,
    tx: mpsc::Sender<Work>,
    window: adw::ApplicationWindow,
    toasts: adw::ToastOverlay,
    banner: adw::Banner,
    progress: gtk::ProgressBar,
    screen: gtk::Stack,
    preview: gtk::Picture,
    editing: gtk::Box,
    open: [gtk::Button; 2],
    save: gtk::Button,
    writers: Vec<gtk::Button>,
    fit: adw::ToggleGroup,
    zoom: gtk::Scale,
    animation: adw::PreferencesGroup,
    play: gtk::Button,
    speed: gtk::Scale,
    frame: gtk::Label,
    slots: adw::ComboRow,
    file: adw::ActionRow,
}

impl Editor {
    fn set_pixels(&self, data: Vec<u8>) {
        let bytes = glib::Bytes::from_owned(data);
        let texture = gdk::MemoryTexture::new(
            image::WIDTH as i32,
            image::HEIGHT as i32,
            gdk::MemoryFormat::R8g8b8,
            &bytes,
            image::WIDTH * 3,
        );
        self.preview.set_paintable(Some(&texture));
    }

    fn render(&self) {
        let state = self.state.borrow();
        if let Some(doc) = &state.document {
            self.set_pixels(doc.frames[state.current].render(state.view));
            self.frame
                .set_text(&format!("{} / {}", state.current + 1, doc.frames.len()));
        }
    }

    fn controls(&self) {
        let state = self.state.borrow();
        let ready = !state.busy && self.connected.get();
        self.editing
            .set_sensitive(state.document.is_some() && !state.busy);
        for open in &self.open {
            open.set_sensitive(!state.busy);
        }
        self.save.set_sensitive(ready && state.document.is_some());
        for writer in &self.writers {
            writer.set_sensitive(ready);
        }
        self.banner.set_revealed(!self.connected.get());
    }

    fn check_connection(&self) {
        let found = usb::device();
        if let Err(error) = &found {
            self.banner.set_title(&error.to_string());
        }
        if self.connected.replace(found.is_ok()) != found.is_ok() {
            self.controls();
        }
    }

    fn notify(&self, message: &str) {
        let toast = adw::Toast::new("");
        toast.set_use_markup(false);
        toast.set_title(message);
        self.toasts.add_toast(toast);
    }

    fn fail(&self, message: &str) {
        let dialog = adw::AlertDialog::new(
            Some(tr("Something went wrong", "Не получилось")),
            Some(message),
        );
        dialog.add_response("close", tr("Close", "Закрыть"));
        dialog.present(Some(&self.window));
    }

    fn start(&self, message: &str, job: impl FnOnce() -> Work + Send + 'static) {
        self.state.borrow_mut().busy = true;
        self.controls();
        self.progress.set_text(Some(message));
        self.progress.set_fraction(0.0);
        self.progress.set_visible(true);
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let work = catch_unwind(AssertUnwindSafe(job)).unwrap_or_else(|_| {
                Work::Write(Err(tr(
                    "Internal program error.",
                    "Внутренняя ошибка программы.",
                )
                .into()))
            });
            let _ = tx.send(work);
        });
    }

    fn open_path(&self, path: PathBuf) {
        if self.state.borrow().busy {
            self.notify(wait());
            return;
        }
        self.start(
            tr("Opening the image…", "Открываю изображение…"),
            move || {
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                Work::Open(name, image::load(&path).map_err(|error| error.to_string()))
            },
        );
    }

    fn save(&self) {
        let (doc, view, speed) = {
            let state = self.state.borrow();
            if state.busy {
                return;
            }
            let Some(doc) = state.document.clone() else {
                return;
            };
            (doc, state.view, state.speed)
        };
        let slot = if doc.frames.len() > 1 {
            1
        } else {
            self.slots.selected() as u8 + 1
        };
        let tx = self.tx.clone();
        self.start(
            tr("Writing to the screen…", "Записываю на экранчик…"),
            move || {
                let report = |done| {
                    let _ = tx.send(Work::Progress(done));
                };
                Work::Write(
                    doc.payload(slot, view, speed)
                        .and_then(|payload| upload_payload(slot, &payload, report))
                        .map_err(|error| error.to_string()),
                )
            },
        );
    }

    fn clock(&self) {
        if self.state.borrow().busy {
            return;
        }
        self.start(
            tr("Setting the clock…", "Синхронизирую часы…"),
            || Work::Write(clock().map_err(|error| error.to_string())),
        );
    }

    fn apply(&self, section: Section) {
        if self.state.borrow().busy {
            return;
        }
        self.start(
            tr("Writing the settings…", "Записываю настройки…"),
            move || {
                Work::Write(
                    store::apply(&section)
                        .map(|()| {
                            tr(
                                "The keyboard accepted the settings.",
                                "Клавиатура приняла настройки.",
                            )
                            .into()
                        })
                        .map_err(|error| error.to_string()),
                )
            },
        );
    }

    fn is_cover(&self) -> bool {
        self.fit.active_name().as_deref() == Some("cover")
    }

    fn show_playing(&self, playing: bool) {
        let (icon, name) = if playing {
            ("media-playback-pause-symbolic", tr("Pause", "Пауза"))
        } else {
            ("media-playback-start-symbolic", tr("Play", "Воспроизвести"))
        };
        self.play.set_icon_name(icon);
        self.play.set_tooltip_text(Some(name));
    }

    fn complete(&self, work: Work) {
        if let Work::Progress(done) = work {
            self.progress.set_fraction(done);
            return;
        }
        self.state.borrow_mut().busy = false;
        self.progress.set_visible(false);
        match work {
            Work::Open(name, Ok(document)) => {
                let gif = document.frames.len() > 1;
                let animation = trf!(
                    "Animation for slot 1. {}",
                    "Анимация для слота 1. {}",
                    replaces()
                );
                let first = frame_time(document.delays[0], 1.0);
                *self.state.borrow_mut() = State {
                    document: Some(Arc::new(document)),
                    view: image::View {
                        cover: true,
                        ..image::View::default()
                    },
                    playing: gif,
                    next: Instant::now() + first,
                    ..State::default()
                };
                self.zoom.set_value(1.0);
                self.speed.set_value(1.0);
                self.fit.set_active_name(Some("cover"));
                self.animation.set_visible(gif);
                self.slots.set_visible(!gif);
                self.show_playing(true);
                self.file.set_title(&name);
                self.file.set_subtitle(if gif {
                    &animation
                } else {
                    tr("Picture", "Картинка")
                });
                self.screen.set_visible_child_name("edit");
                self.render();
            }
            Work::Open(_, Err(error)) | Work::Write(Err(error)) => self.fail(&error),
            Work::Write(Ok(message)) => self.notify(&message),
            Work::Progress(_) => {}
        }
        self.controls();
    }

    fn tick(&self) {
        let mut state = self.state.borrow_mut();
        let now = Instant::now();
        if !state.playing || now < state.next {
            return;
        }
        let Some(doc) = &state.document else {
            return;
        };
        let current = (state.current + 1) % doc.frames.len();
        let next = state.next + frame_time(doc.delays[current], state.speed);
        state.current = current;
        state.next = next.max(now);
        drop(state);
        self.render();
    }
}

fn frame_time(delay: u32, speed: f64) -> Duration {
    Duration::from_millis(u64::from(image::frame_delay(delay, speed)) * 2)
}

fn click(button: &gtk::Button, editor: &Rc<Editor>, handler: impl Fn(&Rc<Editor>) + 'static) {
    let editor = Rc::downgrade(editor);
    button.connect_clicked(move |_| {
        if let Some(editor) = editor.upgrade() {
            handler(&editor);
        }
    });
}

fn choose_file(editor: &Rc<Editor>) {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("PNG, JPEG, WebP, GIF"));
    if cfg!(windows) {
        for suffix in ["png", "jpg", "jpeg", "webp", "gif"] {
            filter.add_suffix(suffix);
        }
    } else {
        for mime in ["image/png", "image/jpeg", "image/webp", "image/gif"] {
            filter.add_mime_type(mime);
        }
    }
    let chooser = gtk::FileDialog::builder()
        .title(tr("Image for the screen", "Изображение для экранчика"))
        .default_filter(&filter)
        .build();
    let weak = Rc::downgrade(editor);
    chooser.open(
        Some(&editor.window),
        None::<&gio::Cancellable>,
        move |result| {
            if let (Some(editor), Ok(file)) = (weak.upgrade(), result) {
                if let Some(path) = file.path() {
                    editor.open_path(path);
                } else {
                    editor.fail(tr(
                        "Choose a local image file.",
                        "Выбери локальный файл изображения.",
                    ));
                }
            }
        },
    );
}

fn icon_button(icon: &str, name: &str) -> gtk::Button {
    gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(name)
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build()
}

fn build(app: &adw::Application) -> Rc<Editor> {
    keyboard::install_style();
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(TITLE)
        .default_width(900)
        .default_height(720)
        .width_request(360)
        .height_request(420)
        .build();

    let open = gtk::Button::builder()
        .label(tr("Open file", "Открыть файл"))
        .halign(gtk::Align::Center)
        .css_classes(["pill", "suggested-action"])
        .build();
    let empty = adw::StatusPage::builder()
        .icon_name("image-x-generic-symbolic")
        .title(tr("Picture for the screen", "Картинка для экранчика"))
        .description(tr(
            "Drop a PNG, JPEG, WebP or GIF here, or choose a file.",
            "Перетащи сюда PNG, JPEG, WebP или GIF либо выбери файл.",
        ))
        .child(&open)
        .build();

    let preview = gtk::Picture::builder()
        .width_request(270)
        .height_request(480)
        .can_shrink(false)
        .content_fit(gtk::ContentFit::Contain)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Start)
        .overflow(gtk::Overflow::Hidden)
        .css_classes(["screen"])
        .alternative_text(tr("Screen preview", "Предпросмотр экранчика"))
        .tooltip_text(tr(
            "Drag the frame to choose the area",
            "Перетаскивай кадр, чтобы выбрать область",
        ))
        .build();
    let editing = gtk::Box::new(gtk::Orientation::Vertical, 18);
    editing.set_hexpand(true);

    let file = adw::ActionRow::builder()
        .use_markup(false)
        .title_lines(1)
        .build();
    let replace = gtk::Button::builder()
        .label(tr("Replace", "Заменить"))
        .valign(gtk::Align::Center)
        .build();
    file.add_suffix(&replace);
    let fit = adw::ToggleGroup::builder()
        .valign(gtk::Align::Center)
        .build();
    for (name, label) in [
        ("contain", tr("Fit", "Целиком")),
        ("cover", tr("Fill", "Заполнить")),
    ] {
        fit.add(adw::Toggle::builder().name(name).label(label).build());
    }
    let fit_row = adw::ActionRow::builder()
        .title(tr("Size", "Размер"))
        .build();
    fit_row.add_suffix(&fit);
    let (zoom_row, zoom) = slider(tr("Zoom", "Масштаб"), 1.0, 6.0, 0.05);
    zoom.set_digits(2);
    let rotate = icon_button(
        "object-rotate-right-symbolic",
        tr("Rotate by 90°", "Повернуть на 90°"),
    );
    let reset = icon_button(
        "edit-undo-symbolic",
        tr("Reset cropping", "Сбросить кадрирование"),
    );
    let position = adw::ActionRow::builder()
        .title(tr("Rotate and reset", "Поворот и сброс"))
        .build();
    position.add_suffix(&rotate);
    position.add_suffix(&reset);
    let slots = adw::ComboRow::builder()
        .title(tr("Write to", "Куда записать"))
        .model(&gtk::StringList::new(&[
            tr("Slot 1", "Слот 1"),
            tr("Slot 2", "Слот 2"),
            tr("Slot 3", "Слот 3"),
        ]))
        .selected(1)
        .build();
    slots.connect_selected_notify(|slots| {
        slots.set_subtitle(if slots.selected() == 0 {
            replaces()
        } else {
            ""
        });
    });
    let picture = adw::PreferencesGroup::new();
    picture.add(&file);
    picture.add(&fit_row);
    picture.add(&zoom_row);
    picture.add(&position);
    picture.add(&slots);
    editing.append(&picture);

    let animation = adw::PreferencesGroup::builder()
        .title(tr("Animation", "Анимация"))
        .build();
    let (speed_row, speed) = slider(tr("Speed", "Скорость"), 0.5, 2.0, 0.1);
    speed.set_value(1.0);
    let previous = icon_button(
        "go-previous-symbolic",
        tr("Previous frame", "Предыдущий кадр"),
    );
    let play = icon_button("media-playback-pause-symbolic", tr("Pause", "Пауза"));
    let next = icon_button("go-next-symbolic", tr("Next frame", "Следующий кадр"));
    let frame = gtk::Label::builder().css_classes(["numeric"]).build();
    let playback = adw::ActionRow::builder().title(tr("Frame", "Кадр")).build();
    playback.add_suffix(&frame);
    for button in [&previous, &play, &next] {
        playback.add_suffix(button);
    }
    animation.add(&speed_row);
    animation.add(&playback);
    editing.append(&animation);
    let save = gtk::Button::builder()
        .label(tr("Write to the screen", "Записать на экранчик"))
        .halign(gtk::Align::Center)
        .css_classes(["pill", "suggested-action"])
        .build();
    editing.append(&save);

    let columns = gtk::Box::builder()
        .spacing(24)
        .valign(gtk::Align::Start)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(18)
        .margin_end(18)
        .build();
    columns.append(&preview);
    columns.append(&editing);
    let clamp = adw::Clamp::builder()
        .maximum_size(860)
        .child(&columns)
        .build();
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&clamp)
        .build();
    let screen = gtk::Stack::new();
    screen.add_named(&empty, Some("empty"));
    screen.add_named(&scrolled, Some("edit"));

    let (tx, rx) = mpsc::channel();
    // The pages are built before the editor that carries out their requests.
    let current: Rc<RefCell<Weak<Editor>>> = Rc::default();
    let target = current.clone();
    let submit: Submit = Rc::new(move |section| {
        if let Some(editor) = target.borrow().upgrade() {
            editor.apply(section);
        }
    });
    let loaded = store::load();
    let load_error = loaded.as_ref().err().map(ToString::to_string);
    let saved = loaded.unwrap_or_default();
    let clock = gtk::Button::with_label(tr("Set", "Синхронизировать"));
    let lighting = pages::lighting(saved.light, saved.colors, submit.clone());
    let keymap = pages::keymap(saved.actions, submit.clone());
    let settings = pages::settings(saved.settings, &clock, submit);

    let stack = adw::ViewStack::new();
    stack.add_titled_with_icon(
        &screen,
        Some("screen"),
        tr("Screen", "Экранчик"),
        "image-x-generic-symbolic",
    );
    let mut writers = vec![clock.clone()];
    for (Page { widget, apply }, name, title, icon) in [
        (
            lighting,
            "lighting",
            tr("Lighting", "Подсветка"),
            "weather-clear-symbolic",
        ),
        (
            keymap,
            "keys",
            tr("Keys", "Клавиши"),
            "input-keyboard-symbolic",
        ),
        (
            settings,
            "settings",
            tr("Settings", "Настройки"),
            "emblem-system-symbolic",
        ),
    ] {
        stack.add_titled_with_icon(&widget, Some(name), title, icon);
        writers.push(apply);
    }

    let switcher = adw::ViewSwitcher::builder()
        .stack(&stack)
        .policy(adw::ViewSwitcherPolicy::Wide)
        .build();
    let header = adw::HeaderBar::builder().title_widget(&switcher).build();
    let banner = adw::Banner::new("");
    let progress = gtk::ProgressBar::builder()
        .show_text(true)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(18)
        .margin_end(18)
        .visible(false)
        .build();
    let bar = adw::ViewSwitcherBar::builder().stack(&stack).build();
    let toasts = adw::ToastOverlay::new();
    toasts.set_child(Some(&stack));
    let layout = adw::ToolbarView::new();
    layout.add_top_bar(&header);
    layout.add_top_bar(&banner);
    layout.add_bottom_bar(&progress);
    layout.add_bottom_bar(&bar);
    layout.set_content(Some(&toasts));
    window.set_content(Some(&layout));

    let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        700.0,
        adw::LengthUnit::Sp,
    ));
    narrow.add_setter(
        &columns,
        "orientation",
        Some(&gtk::Orientation::Vertical.to_value()),
    );
    narrow.add_setter(&bar, "reveal", Some(&true.to_value()));
    narrow.add_setter(
        &header,
        "title-widget",
        Some(&None::<gtk::Widget>.to_value()),
    );
    window.add_breakpoint(narrow);

    let editor = Rc::new(Editor {
        state: RefCell::new(State::default()),
        connected: Cell::new(false),
        tx,
        window: window.clone(),
        toasts,
        banner,
        progress,
        screen,
        preview,
        editing,
        open: [open, replace],
        save,
        writers,
        fit,
        zoom,
        animation,
        play,
        speed,
        frame,
        slots,
        file,
    });
    *current.borrow_mut() = Rc::downgrade(&editor);
    editor.check_connection();
    editor.controls();
    for button in &editor.open {
        click(button, &editor, choose_file);
    }
    let target = gtk::DropTarget::new(gio::File::static_type(), gdk::DragAction::COPY);
    let weak = Rc::downgrade(&editor);
    target.connect_drop(move |_, value, _, _| {
        let path = value.get::<gio::File>().ok().and_then(|file| file.path());
        match (weak.upgrade(), path) {
            (Some(editor), Some(path)) => {
                editor.open_path(path);
                true
            }
            _ => false,
        }
    });
    editor.screen.add_controller(target);
    click(&editor.save, &editor, |editor| editor.save());
    click(&clock, &editor, |editor| editor.clock());
    click(&rotate, &editor, |editor| {
        let mut state = editor.state.borrow_mut();
        state.view.turns = (state.view.turns + 1) % 4;
        state.view.x = 0.0;
        state.view.y = 0.0;
        drop(state);
        editor.render();
    });
    click(&reset, &editor, |editor| {
        editor.state.borrow_mut().view = image::View {
            cover: true,
            ..image::View::default()
        };
        editor.fit.set_active_name(Some("cover"));
        editor.zoom.set_value(1.0);
        editor.render();
    });
    click(&editor.play, &editor, |editor| {
        let mut state = editor.state.borrow_mut();
        state.playing = !state.playing;
        state.next = Instant::now();
        editor.show_playing(state.playing);
    });
    for (button, offset) in [(&previous, -1isize), (&next, 1)] {
        click(button, &editor, move |editor| {
            let mut state = editor.state.borrow_mut();
            if let Some(doc) = &state.document {
                state.current = (state.current as isize + offset)
                    .rem_euclid(doc.frames.len() as isize) as usize;
                state.playing = false;
                editor.show_playing(false);
            }
            drop(state);
            editor.render();
        });
    }

    let weak = Rc::downgrade(&editor);
    editor.fit.connect_active_name_notify(move |_| {
        if let Some(editor) = weak.upgrade() {
            let mut state = editor.state.borrow_mut();
            state.view.cover = editor.is_cover();
            state.view.x = 0.0;
            state.view.y = 0.0;
            drop(state);
            editor.render();
        }
    });
    let weak = Rc::downgrade(&editor);
    editor.zoom.connect_value_changed(move |slider| {
        if let Some(editor) = weak.upgrade() {
            let mut state = editor.state.borrow_mut();
            // Keep the point at the centre of the screen in place.
            let ratio = slider.value() / state.view.zoom;
            state.view.zoom = slider.value();
            state.view.x *= ratio;
            state.view.y *= ratio;
            drop(state);
            editor.render();
        }
    });
    let weak = Rc::downgrade(&editor);
    editor.speed.connect_value_changed(move |slider| {
        if let Some(editor) = weak.upgrade() {
            editor.state.borrow_mut().speed = slider.value();
        }
    });
    let drag = gtk::GestureDrag::new();
    let weak = Rc::downgrade(&editor);
    drag.connect_drag_begin(move |_, _, _| {
        if let Some(editor) = weak.upgrade() {
            let mut state = editor.state.borrow_mut();
            let mut view = state.view;
            if let Some(doc) = &state.document {
                doc.frames[state.current].clamp(&mut view);
            }
            state.drag_start = (view.x, view.y);
        }
    });
    let weak = Rc::downgrade(&editor);
    drag.connect_drag_update(move |_, x, y| {
        if let Some(editor) = weak.upgrade() {
            let mut state = editor.state.borrow_mut();
            if state.busy {
                return;
            }
            let scale = (f64::from(editor.preview.width()) / image::WIDTH as f64)
                .min(f64::from(editor.preview.height()) / image::HEIGHT as f64)
                .max(0.1);
            let mut view = state.view;
            view.x = state.drag_start.0 + x / scale;
            view.y = state.drag_start.1 + y / scale;
            if let Some(doc) = &state.document {
                doc.frames[state.current].clamp(&mut view);
            }
            state.view = view;
            drop(state);
            editor.render();
        }
    });
    editor.preview.add_controller(drag);

    let weak = Rc::downgrade(&editor);
    glib::timeout_add_local(Duration::from_millis(16), move || {
        let Some(editor) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        while let Ok(work) = rx.try_recv() {
            editor.complete(work);
        }
        editor.tick();
        glib::ControlFlow::Continue
    });
    let weak = Rc::downgrade(&editor);
    glib::timeout_add_seconds_local(2, move || {
        let Some(editor) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        // On Windows the check itself talks to the keyboard and must not disturb a write.
        if !editor.state.borrow().busy {
            editor.check_connection();
        }
        glib::ControlFlow::Continue
    });
    window.present();
    if let Some(error) = load_error {
        editor.fail(&error);
    }
    let owner = editor.clone();
    window.connect_close_request(move |_| {
        if owner.state.borrow().busy {
            owner.notify(wait());
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    editor
}

fn present(app: &adw::Application, current: &RefCell<Weak<Editor>>) -> Rc<Editor> {
    let existing = current.borrow().upgrade();
    if let (Some(editor), Some(window)) = (existing, app.active_window()) {
        window.present();
        return editor;
    }
    let editor = build(app);
    *current.borrow_mut() = Rc::downgrade(&editor);
    editor
}

pub fn run(initial: Option<PathBuf>) -> Result<(), String> {
    let app = adw::Application::builder()
        .application_id("local.langtu.Display")
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();
    let current = Rc::new(RefCell::new(Weak::new()));
    let shared = current.clone();
    app.connect_activate(move |app| {
        present(app, &shared);
    });
    app.connect_open(move |app, files, _| {
        let editor = present(app, &current);
        if let Some(path) = files.first().and_then(|file| file.path()) {
            editor.open_path(path);
        }
    });
    let mut args = vec!["langtu-screen".to_owned()];
    // A URI also carries file names that are not valid UTF-8.
    args.extend(initial.map(|path| gio::File::for_path(path).uri().to_string()));
    let status = app.run_with_args(&args);
    if status == glib::ExitCode::SUCCESS {
        Ok(())
    } else {
        Err(tr(
            "Could not open the GTK window.",
            "Не удалось открыть редактор GTK.",
        )
        .into())
    }
}
