//! The window in the Windows 11 style: a title bar and the pages in a pane on the left.

use crate::TITLE;
use crate::editor::Parts;
use crate::keyboard::add_provider;
use adw::prelude::*;
use gtk::glib;

pub const STYLE: &str = "
window, button, entry, label { font-family: 'Segoe UI Variable', 'Segoe UI'; }
button, button.pill, spinbutton, toggle-group, toggle-group toggle, .key { border-radius: 4px; }
button, toggle { font-weight: normal; }
button.pill { padding: 6px 24px; }
.boxed-list, .card, .screen { border-radius: 8px; }
.boxed-list { box-shadow: 0 0 0 1px alpha(currentColor, 0.08); }
popover > contents { border-radius: 8px; }
.pane { padding: 4px; }
.pane row { border-radius: 4px; min-height: 36px; padding: 0 12px; margin: 2px 0; }
.pane row:selected { background: alpha(currentColor, 0.06);
  box-shadow: inset 3px 0 0 -0.5px var(--accent-bg-color); }
.page-title { font-size: 1.9em; font-weight: 600; }
headerbar { min-height: 36px; padding: 0; }
headerbar windowcontrols { border-spacing: 0; margin: 0; }
headerbar windowcontrols > button { min-width: 46px; min-height: 36px; margin: 0; padding: 0; border-radius: 0; }
headerbar windowcontrols > button > image { background: none; border-radius: 0; }
headerbar windowcontrols > button:hover { background: alpha(currentColor, 0.08); }
headerbar windowcontrols > button.close:hover { background: #c42b1c; color: white; }
";

const LIGHT: &str = ":root {
  --window-bg-color: #f3f3f3; --window-fg-color: #1b1b1b;
  --headerbar-bg-color: #f3f3f3; --card-bg-color: #fdfdfd; --card-shade-color: #e9e9e9;
  --popover-bg-color: #fbfbfb; --dialog-bg-color: #fbfbfb;
}";
const DARK: &str = ":root {
  --window-bg-color: #202020; --window-fg-color: #ffffff;
  --headerbar-bg-color: #202020; --card-bg-color: #2b2b2b; --card-shade-color: #1d1d1d;
  --popover-bg-color: #2c2c2c; --dialog-bg-color: #2b2b2b;
}";

/// Follows the light or dark mode of the system.
fn install_colors() {
    let provider = gtk::CssProvider::new();
    add_provider(&provider);
    let manager = adw::StyleManager::default();
    let load = move |manager: &adw::StyleManager| {
        provider.load_from_string(if manager.is_dark() { DARK } else { LIGHT });
    };
    load(&manager);
    manager.connect_dark_notify(load);
}

pub fn arrange(parts: &Parts) {
    install_colors();
    parts.window.set_default_width(1120);
    let title = gtk::Label::builder()
        .label(TITLE)
        .margin_start(16)
        .css_classes(["caption"])
        .build();
    let header = adw::HeaderBar::builder().show_title(false).build();
    header.pack_start(&title);

    let list = gtk::ListBox::builder()
        .css_classes(["navigation-sidebar", "pane"])
        .vexpand(true)
        .build();
    let heading = gtk::Label::builder()
        .halign(gtk::Align::Start)
        .margin_start(12)
        .margin_top(8)
        .css_classes(["page-title"])
        .build();
    let pages: Vec<adw::ViewStackPage> = parts.stack.pages().iter().flatten().collect();
    for page in &pages {
        let name = page.title().unwrap_or_default();
        let row = gtk::Box::builder().spacing(14).build();
        row.append(&gtk::Image::from_icon_name(
            &page.icon_name().unwrap_or_default(),
        ));
        let label = gtk::Label::new(Some(&name));
        row.append(&label);
        row.set_tooltip_text(Some(&name));
        // A narrow window leaves only the icons.
        for narrow in parts.narrow {
            narrow.add_setter(&label, "visible", Some(&false.to_value()));
        }
        list.append(&row);
    }
    list.connect_row_selected(glib::clone!(
        #[weak(rename_to = stack)]
        parts.stack,
        #[weak]
        heading,
        move |_, row| {
            if let Some(page) = row.and_then(|row| pages.get(row.index() as usize)) {
                heading.set_label(&page.title().unwrap_or_default());
                stack.set_visible_child(&page.child());
            }
        }
    ));
    list.select_row(list.row_at_index(0).as_ref());

    let pane = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .build();
    pane.append(&list);
    parts.status.set_margin_start(18);
    parts.status.set_margin_bottom(14);
    parts.status.set_halign(gtk::Align::Start);
    pane.append(parts.status);
    pane.set_width_request(220);
    for narrow in parts.narrow {
        narrow.add_setter(&pane, "width-request", Some(&48.to_value()));
        narrow.add_setter(
            parts.status,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
    }

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .hexpand(true)
        .build();
    // As wide as the pages, so that their left edges meet.
    let clamp = adw::Clamp::builder()
        .maximum_size(820)
        .tightening_threshold(820)
        .child(&heading)
        .build();
    content.append(&clamp);
    parts.content.set_vexpand(true);
    content.append(parts.content);
    let columns = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    columns.append(&pane);
    columns.append(&content);

    let layout = adw::ToolbarView::new();
    layout.add_top_bar(&header);
    layout.add_top_bar(parts.banner);
    layout.add_bottom_bar(parts.progress);
    layout.set_content(Some(&columns));
    parts.window.set_content(Some(&layout));
}
