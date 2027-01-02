use crate::lang::{tr, trf};
use crate::pages::{self, Page, Request, Submit, slider};
use crate::store::{self, Saved};
use crate::{TITLE, clock, image, keyboard, macro_page, upload_payload, usb};
use adw::prelude::*;
use gtk::{cairo, gdk, gio, glib, graphene, pango};
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
#[cfg(not(windows))]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

struct State {
    document: Option<Arc<image::Document>>,
    view: image::View,
    /// The caption drawn over the picture, see `image::Document::render`.
    text: Arc<Vec<u8>>,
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
            text: Arc::default(),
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
    /// Every setting has changed, so the pages must show the new ones.
    Replace(Result<String, String>),
    Battery(Option<u8>),
    Progress(f64),
}

struct Editor {
    state: RefCell<State>,
    link: Cell<Option<usb::Link>>,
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
    writers: RefCell<Vec<gtk::Button>>,
    pages: [adw::Bin; 4],
    /// How the keyboard is connected and its charge.
    status: gtk::Label,
    charge: Cell<Option<u8>>,
    asked: Cell<Option<Instant>>,
    music: adw::SwitchRow,
    #[cfg(not(windows))]
    stop_music: RefCell<Option<Arc<AtomicBool>>>,
    closing: Cell<bool>,
    text: adw::EntryRow,
    text_color: gtk::ColorDialogButton,
    text_size: gtk::Scale,
    text_place: adw::ComboRow,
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
            self.set_pixels(doc.render(state.current, state.view, &state.text));
            self.frame
                .set_text(&format!("{} / {}", state.current + 1, doc.frames.len()));
        }
    }

    fn controls(&self) {
        let state = self.state.borrow();
        let ready = !state.busy && self.link.get().is_some();
        self.editing
            .set_sensitive(state.document.is_some() && !state.busy);
        for open in &self.open {
            open.set_sensitive(!state.busy);
        }
        let cable = self.link.get() == Some(usb::Link::Cable);
        self.save
            .set_sensitive(ready && cable && state.document.is_some());
        self.save.set_tooltip_text((!cable).then_some(tr(
            "Pictures are written only over the cable",
            "Картинки записываются только по кабелю",
        )));
        for writer in self.writers.borrow().iter() {
            writer.set_sensitive(ready);
        }
        self.music
            .set_sensitive(self.music.is_active() || (ready && cable));
        self.banner.set_revealed(self.link.get().is_none());
    }

    fn check_connection(&self) {
        let found = usb::link();
        if let Err(error) = &found {
            self.banner.set_title(&error.to_string());
        }
        let link = found.ok();
        if self.link.replace(link) != link {
            self.charge.set(None);
            self.controls();
            self.show_status();
        }
        self.check_battery();
    }

    /// The vendor program asks every 15 seconds too.
    fn check_battery(&self) {
        if self.link.get() != Some(usb::Link::Radio) {
            self.asked.set(None);
            return;
        }
        let recent = |asked: Instant| asked.elapsed() < Duration::from_secs(15);
        if self.asked.get().is_some_and(recent) {
            return;
        }
        self.asked.set(Some(Instant::now()));
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Work::Battery(usb::battery().ok().flatten()));
        });
    }

    fn show_battery(&self, charge: Option<u8>) {
        // A sleeping keyboard does not answer. Its last known charge stays visible.
        if charge.is_some() {
            self.charge.set(charge);
            self.show_status();
        }
    }

    fn show_status(&self) {
        let (text, hint) = match (self.link.get(), self.charge.get()) {
            (None, _) => (String::new(), String::new()),
            (Some(usb::Link::Cable), _) => (
                tr("Cable", "Кабель").into(),
                tr(
                    "Connected with a cable. The keyboard reports its charge only over 2.4 GHz",
                    "Подключена кабелем. Заряд клавиатура сообщает только по 2,4 ГГц",
                )
                .into(),
            ),
            (Some(usb::Link::Radio), None) => (
                tr("2.4 GHz", "2,4 ГГц").into(),
                tr(
                    "Connected over 2.4 GHz. The charge is not known yet",
                    "Подключена по 2,4 ГГц. Заряд пока неизвестен",
                )
                .into(),
            ),
            (Some(usb::Link::Radio), Some(charge)) => (
                trf!("2.4 GHz · {charge}%", "2,4 ГГц · {charge} %"),
                trf!(
                    "Connected over 2.4 GHz. Battery: {charge}%",
                    "Подключена по 2,4 ГГц. Заряд батареи: {charge} %"
                ),
            ),
        };
        self.status.set_visible(!text.is_empty());
        self.status.set_text(&text);
        self.status.set_tooltip_text(Some(&hint));
    }

    /// Creates the pages anew from the saved settings.
    fn show_pages(&self, saved: Saved, clock: &gtk::Button, submit: &Submit) {
        // These two outlive the pages they are on.
        if let Some(row) = clock.ancestor(adw::ActionRow::static_type()) {
            row.downcast::<adw::ActionRow>().unwrap().remove(clock);
        }
        if let Some(list) = self.music.parent().and_downcast::<gtk::ListBox>() {
            list.remove(&self.music);
        }
        let pages = [
            pages::lighting(saved.light, saved.colors, &self.music, submit.clone()),
            pages::keymap(saved.actions, saved.fn_actions, submit.clone()),
            macro_page::macros(saved.macros, submit.clone()),
            pages::settings(saved.settings, clock, submit.clone()),
        ];
        let mut writers = vec![clock.clone()];
        for (Page { widget, apply }, bin) in pages.into_iter().zip(&self.pages) {
            bin.set_child(Some(&widget));
            writers.push(apply);
        }
        *self.writers.borrow_mut() = writers;
    }

    /// Draws the caption the same way as the system draws text, with any script and emoji.
    fn draw_text(&self) {
        let text = self.text.text();
        let pixels = if text.trim().is_empty() {
            Vec::new()
        } else {
            self.caption(&text).unwrap_or_else(|error| {
                self.fail(&error.to_string());
                Vec::new()
            })
        };
        self.state.borrow_mut().text = Arc::new(pixels);
        self.render();
    }

    fn caption(&self, text: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        const MARGIN: i32 = 6;
        let (width, height) = (image::WIDTH as i32, image::HEIGHT as i32);
        let layout = self.preview.create_pango_layout(Some(text));
        let mut font = pango::FontDescription::new();
        font.set_family("Sans");
        font.set_weight(pango::Weight::Bold);
        font.set_absolute_size(self.text_size.value() * f64::from(pango::SCALE));
        layout.set_font_description(Some(&font));
        layout.set_width((width - 2 * MARGIN) * pango::SCALE);
        layout.set_wrap(pango::WrapMode::WordChar);
        layout.set_alignment(pango::Alignment::Center);
        let free = height - layout.pixel_size().1 - 2 * MARGIN;
        let top = MARGIN + free.max(0) * self.text_place.selected() as i32 / 2;
        let snapshot = gtk::Snapshot::new();
        snapshot.translate(&graphene::Point::new(MARGIN as f32, top as f32));
        snapshot.append_layout(&layout, &self.text_color.rgba());
        let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height)?;
        if let Some(node) = snapshot.to_node() {
            node.draw(&cairo::Context::new(&surface)?);
        }
        let stride = surface.stride() as usize;
        let data = surface.data()?;
        let pixels = data.chunks(stride).flat_map(|row| {
            let pixels = row[..image::WIDTH * 4].as_chunks::<4>().0.iter();
            pixels.flat_map(|&pixel| {
                let [alpha, red, green, blue] = u32::from_ne_bytes(pixel).to_be_bytes();
                [red, green, blue, alpha]
            })
        });
        Ok(pixels.collect())
    }

    /// Saves the edited animation as a GIF file.
    fn export(self: &Rc<Self>) {
        let chooser = gtk::FileDialog::builder()
            .title(tr("Save the animation", "Сохранить анимацию"))
            .initial_name("langtu-screen.gif")
            .build();
        let weak = Rc::downgrade(self);
        chooser.save(
            Some(&self.window),
            None::<&gio::Cancellable>,
            move |result| {
                let path = result.ok().and_then(|file| file.path());
                let (Some(editor), Some(path)) = (weak.upgrade(), path) else {
                    return;
                };
                let state = editor.state.borrow();
                let (Some(doc), false) = (state.document.clone(), state.busy) else {
                    return;
                };
                let (view, speed, text) = (state.view, state.speed, state.text.clone());
                drop(state);
                editor.start(
                    tr("Saving the GIF…", "Сохраняю GIF…"),
                    move || {
                        Work::Write(
                            doc.export(view, speed, &text)
                                .and_then(|data| Ok(std::fs::write(&path, data)?))
                                .map(|()| tr("The GIF is saved.", "GIF сохранён.").into())
                                .map_err(|error| error.to_string()),
                        )
                    },
                );
            },
        );
    }

    #[cfg(not(windows))]
    fn play_music(&self, on: bool) {
        if !on {
            if let Some(stop) = self.stop_music.take() {
                stop.store(true, Ordering::Relaxed);
            }
            return;
        }
        if self.state.borrow().busy {
            self.music.set_active(false);
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        *self.stop_music.borrow_mut() = Some(stop.clone());
        self.start(
            tr(
                "The lighting follows the sound of the computer",
                "Подсветка повторяет звук компьютера",
            ),
            move || {
                Work::Write(
                    crate::music::play(&stop)
                        .map(|()| {
                            tr(
                                "The usual lighting is back.",
                                "Обычная подсветка возвращена.",
                            )
                            .into()
                        })
                        .map_err(|error| error.to_string()),
                )
            },
        );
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
        let (doc, view, speed, text) = {
            let state = self.state.borrow();
            if state.busy {
                return;
            }
            let Some(doc) = state.document.clone() else {
                return;
            };
            (doc, state.view, state.speed, state.text.clone())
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
                    doc.payload(slot, view, speed, &text)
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

    fn apply(&self, request: Request) {
        #[cfg(not(windows))]
        if let Request::Music(on) = request {
            return self.play_music(on);
        }
        if self.state.borrow().busy {
            self.notify(wait());
            return;
        }
        let message = |()| {
            tr(
                "The keyboard accepted the settings.",
                "Клавиатура приняла настройки.",
            )
            .to_owned()
        };
        self.start(
            tr("Writing the settings…", "Записываю настройки…"),
            move || {
                let (result, all) = match request {
                    Request::Section(section) => (store::apply(&section), false),
                    Request::Profile(name) => (store::apply_profile(&name), true),
                    Request::Defaults => (store::apply_defaults(), true),
                    #[cfg(not(windows))]
                    Request::Music(_) => unreachable!("handled above"),
                };
                let result = result.map(message).map_err(|error| error.to_string());
                if all {
                    Work::Replace(result)
                } else {
                    Work::Write(result)
                }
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
        match work {
            Work::Progress(done) => return self.progress.set_fraction(done),
            Work::Battery(charge) => return self.show_battery(charge),
            _ => {}
        }
        self.state.borrow_mut().busy = false;
        self.progress.set_visible(false);
        self.music.set_active(false);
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
                self.text.set_text("");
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
            Work::Open(_, Err(error)) | Work::Write(Err(error)) | Work::Replace(Err(error)) => {
                self.fail(&error);
            }
            Work::Write(Ok(message)) | Work::Replace(Ok(message)) => self.notify(&message),
            Work::Progress(_) | Work::Battery(_) => {}
        }
        self.controls();
        if self.closing.get() {
            self.window.close();
        }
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

    let text = adw::EntryRow::builder()
        .title(tr("Text over the picture", "Текст поверх картинки"))
        .build();
    let (color_row, text_color) = pages::color_row(tr("Text colour", "Цвет текста"), [255; 3]);
    let (size_row, text_size) = slider(tr("Text size", "Размер текста"), 10.0, 60.0, 1.0);
    text_size.set_value(24.0);
    let text_place = adw::ComboRow::builder()
        .title(tr("Text position", "Место текста"))
        .model(&gtk::StringList::new(&[
            tr("Top", "Сверху"),
            tr("Middle", "Посередине"),
            tr("Bottom", "Снизу"),
        ]))
        .selected(2)
        .build();
    let caption = adw::PreferencesGroup::new();
    caption.add(&text);
    for row in [
        color_row.upcast_ref(),
        size_row.upcast_ref(),
        text_place.upcast_ref(),
    ] {
        let row: &gtk::Widget = row;
        caption.add(row);
        text.bind_property("text-length", row, "visible")
            .sync_create()
            .build();
    }
    editing.append(&caption);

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
    let export = gtk::Button::builder()
        .label(tr("Save as GIF", "Сохранить GIF"))
        .valign(gtk::Align::Center)
        .build();
    animation.set_header_suffix(Some(&export));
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
    let submit: Submit = Rc::new(move |request| {
        if let Some(editor) = target.borrow().upgrade() {
            editor.apply(request);
        }
    });
    let loaded = store::load();
    let load_error = loaded.as_ref().err().map(ToString::to_string);
    let saved = loaded.unwrap_or_default();
    let clock = gtk::Button::with_label(tr("Set", "Синхронизировать"));
    let music = adw::SwitchRow::builder()
        .title(tr("Follow the music", "Подсветка под музыку"))
        .subtitle(tr(
            "While it is on, the keys show the sound of the computer. Works over the cable",
            "Пока включено, клавиши показывают звук компьютера. Работает по кабелю",
        ))
        .build();
    #[cfg(not(windows))]
    music.connect_active_notify(glib::clone!(
        #[strong]
        submit,
        move |music| submit(Request::Music(music.is_active()))
    ));
    let pages: [adw::Bin; 4] = Default::default();

    let stack = adw::ViewStack::new();
    stack.add_titled_with_icon(
        &screen,
        Some("screen"),
        tr("Screen", "Экранчик"),
        "image-x-generic-symbolic",
    );
    for (page, (name, title, icon)) in pages.iter().zip([
        (
            "lighting",
            tr("Lighting", "Подсветка"),
            "weather-clear-symbolic",
        ),
        ("keys", tr("Keys", "Клавиши"), "input-keyboard-symbolic"),
        (
            "macros",
            tr("Macros", "Макросы"),
            "media-playlist-repeat-symbolic",
        ),
        (
            "settings",
            tr("Settings", "Настройки"),
            "emblem-system-symbolic",
        ),
    ]) {
        stack.add_titled_with_icon(page, Some(name), title, icon);
    }

    let switcher = adw::ViewSwitcher::builder()
        .stack(&stack)
        .policy(adw::ViewSwitcherPolicy::Wide)
        .build();
    let header = adw::HeaderBar::builder().title_widget(&switcher).build();
    let status = gtk::Label::builder()
        .css_classes(["numeric"])
        .margin_start(6)
        .visible(false)
        .build();
    header.pack_start(&status);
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
        link: Cell::new(None),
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
        writers: RefCell::default(),
        pages,
        status,
        charge: Cell::new(None),
        asked: Cell::new(None),
        music,
        #[cfg(not(windows))]
        stop_music: RefCell::default(),
        closing: Cell::new(false),
        text,
        text_color,
        text_size,
        text_place,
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
    editor.show_pages(saved, &clock, &submit);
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
    click(&export, &editor, |editor| editor.export());
    let weak = Rc::downgrade(&editor);
    let draw = move || {
        if let Some(editor) = weak.upgrade() {
            editor.draw_text();
        }
    };
    editor.text.connect_changed(glib::clone!(
        #[strong]
        draw,
        move |_| draw()
    ));
    editor.text_color.connect_rgba_notify(glib::clone!(
        #[strong]
        draw,
        move |_| draw()
    ));
    editor.text_size.connect_value_changed(glib::clone!(
        #[strong]
        draw,
        move |_| draw()
    ));
    editor.text_place.connect_selected_notify(move |_| draw());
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
            let replace = matches!(work, Work::Replace(_));
            if replace {
                // A failure halfway leaves a part of the new settings.
                editor.show_pages(store::load().unwrap_or_default(), &clock, &submit);
            }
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
            #[cfg(not(windows))]
            if owner.music.is_active() {
                owner.closing.set(true);
                owner.play_music(false);
                return glib::Propagation::Stop;
            }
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
