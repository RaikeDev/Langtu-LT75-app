use crate::keys::KEYS;
use gtk::prelude::*;
use std::fmt::Write;

const STYLE: &str = "
.key { min-width: 0; min-height: 38px; padding: 0; margin: 2px; font-size: 0.85em; }
.key.changed { background: var(--accent-bg-color); color: var(--accent-fg-color); }
.key.changed:checked { outline: 3px solid var(--accent-color); outline-offset: 1px; }
.screen { border-radius: 18px; }
";

pub fn install_style() {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&format!("{STYLE}{}", crate::window::STYLE));
    add_provider(&provider);
}

pub fn add_provider(provider: &gtk::CssProvider) {
    gtk::style_context_add_provider_for_display(
        &gtk::gdk::Display::default().expect("the window is already on a display"),
        provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

/// Places one button for each key. A narrow window scrolls the layout sideways.
pub fn layout(buttons: &[impl IsA<gtk::Widget>]) -> gtk::ScrolledWindow {
    let grid = gtk::Grid::builder()
        .column_homogeneous(true)
        .halign(gtk::Align::Center)
        .width_request(780)
        .margin_top(12)
        .margin_bottom(12)
        .build();
    for (key, button) in KEYS.iter().zip(buttons) {
        button.add_css_class("key");
        grid.attach(
            button,
            key.column.into(),
            key.row.into(),
            key.width.into(),
            1,
        );
    }
    gtk::ScrolledWindow::builder()
        .vscrollbar_policy(gtk::PolicyType::Never)
        .child(&grid)
        .build()
}

/// Paints the keys of the lighting page.
pub struct Palette(gtk::CssProvider);

impl Palette {
    pub fn new(buttons: &[gtk::Button]) -> Self {
        for (key, button) in KEYS.iter().zip(buttons) {
            button.add_css_class(&format!("light-{}", key.index));
        }
        let provider = gtk::CssProvider::new();
        add_provider(&provider);
        Self(provider)
    }

    pub fn show(&self, colors: &[[u8; 3]; KEYS.len()]) {
        let mut style = String::new();
        for (key, &[r, g, b]) in KEYS.iter().zip(colors) {
            if [r, g, b] == [0; 3] {
                continue;
            }
            let bright = 299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b) > 128_000;
            let text = if bright { "black" } else { "white" };
            writeln!(
                style,
                ".light-{} {{ background: rgb({r}, {g}, {b}); color: {text}; }}",
                key.index
            )
            .unwrap();
        }
        self.0.load_from_string(&style);
    }
}
