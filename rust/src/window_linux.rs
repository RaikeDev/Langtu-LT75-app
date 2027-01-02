//! The window in the GNOME style: the pages are switched in the header bar.

use crate::editor::Parts;
use adw::prelude::*;

pub const STYLE: &str = "";

pub fn arrange(parts: &Parts) {
    let switcher = adw::ViewSwitcher::builder()
        .stack(parts.stack)
        .policy(adw::ViewSwitcherPolicy::Wide)
        .build();
    let header = adw::HeaderBar::builder().title_widget(&switcher).build();
    header.pack_start(parts.status);
    let bar = adw::ViewSwitcherBar::builder().stack(parts.stack).build();
    let layout = adw::ToolbarView::new();
    layout.add_top_bar(&header);
    layout.add_top_bar(parts.banner);
    layout.add_bottom_bar(parts.progress);
    layout.add_bottom_bar(&bar);
    layout.set_content(Some(parts.content));
    parts.window.set_content(Some(&layout));

    for narrow in parts.narrow {
        narrow.add_setter(&bar, "reveal", Some(&true.to_value()));
        narrow.add_setter(
            &header,
            "title-widget",
            Some(&None::<gtk::Widget>.to_value()),
        );
    }
}
