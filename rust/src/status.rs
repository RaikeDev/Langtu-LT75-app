use crate::lang::{tr, trf};
use crate::usb::Link;
use gtk::glib;
use gtk::prelude::*;
use std::cell::Cell;
use std::f64::consts::{FRAC_PI_2, PI};
use std::rc::Rc;

/// Shows how the keyboard is connected and how much charge it has.
pub struct Status {
    pub widget: gtk::Box,
    link: gtk::Label,
    battery: gtk::Box,
    picture: gtk::DrawingArea,
    percent: gtk::Label,
    charge: Rc<Cell<u8>>,
}

fn rectangle(context: &gtk::cairo::Context, [x, y, width, height]: [f64; 4], radius: f64) {
    context.new_sub_path();
    for (corner, (x, y)) in [
        (x + width - radius, y + radius),
        (x + width - radius, y + height - radius),
        (x + radius, y + height - radius),
        (x + radius, y + radius),
    ]
    .into_iter()
    .enumerate()
    {
        let start = (corner as f64 - 1.0) * FRAC_PI_2;
        context.arc(x, y, radius, start, start + FRAC_PI_2);
    }
    context.close_path();
}

/// Draws a battery filled as far as it is charged, in the colour of the text.
fn draw(
    area: &gtk::DrawingArea,
    context: &gtk::cairo::Context,
    charge: u8,
) -> Result<(), gtk::cairo::Error> {
    let text = area.color();
    let paint = |color: gtk::gdk::RGBA| {
        let [red, green, blue, alpha] =
            [color.red(), color.green(), color.blue(), color.alpha()].map(f64::from);
        context.set_source_rgba(red, green, blue, alpha);
    };
    paint(text);
    context.set_line_width(1.5);
    rectangle(context, [0.75, 0.75, 22.5, 11.5], 3.5);
    context.stroke()?;
    context.arc(24.5, 6.5, 2.0, -PI / 2.0, PI / 2.0);
    context.fill()?;
    paint(match charge {
        0..=20 => gtk::gdk::RGBA::new(0.88, 0.11, 0.14, 1.0),
        21..=40 => gtk::gdk::RGBA::new(0.90, 0.58, 0.0, 1.0),
        _ => gtk::gdk::RGBA::new(0.18, 0.68, 0.35, 1.0),
    });
    // Even the last percent stays visible.
    let width = (18.0 * f64::from(charge) / 100.0).max(2.0);
    rectangle(context, [3.0, 3.0, width, 7.0], 1.0);
    context.fill()
}

impl Status {
    pub fn new() -> Self {
        let caption = gtk::Label::builder()
            .label(tr("Connection", "Подключение"))
            .halign(gtk::Align::Start)
            .css_classes(["caption", "dimmed"])
            .build();
        let link = gtk::Label::builder()
            .halign(gtk::Align::Start)
            .css_classes(["caption-heading", "numeric"])
            .build();
        let connection = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .valign(gtk::Align::Center)
            .build();
        connection.append(&caption);
        connection.append(&link);

        let charge = Rc::new(Cell::new(0));
        let picture = gtk::DrawingArea::builder()
            .content_width(27)
            .content_height(13)
            .valign(gtk::Align::Center)
            .build();
        picture.set_draw_func(glib::clone!(
            #[strong]
            charge,
            move |area, context, _, _| {
                // A failed drawing leaves only the percentage next to it.
                let _ = draw(area, context, charge.get());
            }
        ));
        let percent = gtk::Label::builder()
            .css_classes(["caption-heading", "numeric"])
            .build();
        let battery = gtk::Box::builder().spacing(5).build();
        battery.append(&picture);
        battery.append(&percent);

        let widget = gtk::Box::builder()
            .spacing(12)
            .margin_start(6)
            .visible(false)
            .build();
        widget.append(&connection);
        widget.append(&battery);
        Self {
            widget,
            link,
            battery,
            picture,
            percent,
            charge,
        }
    }

    pub fn show(&self, link: Option<Link>, charge: Option<u8>) {
        self.widget.set_visible(link.is_some());
        let Some(link) = link else {
            return;
        };
        let charge = charge.filter(|_| link == Link::Radio);
        self.link.set_text(match link {
            Link::Cable => tr("Cable", "Кабель"),
            Link::Radio => tr("2.4 GHz", "2,4 ГГц"),
        });
        self.battery.set_visible(charge.is_some());
        if let Some(charge) = charge {
            self.charge.set(charge);
            self.percent.set_text(&trf!("{charge}%", "{charge} %"));
            self.picture.queue_draw();
        }
        self.widget.set_tooltip_text(Some(&match (link, charge) {
            (Link::Cable, _) => tr(
                "Connected with a cable. The keyboard reports its charge only over 2.4 GHz",
                "Подключена кабелем. Заряд клавиатура сообщает только по 2,4 ГГц",
            )
            .to_owned(),
            (Link::Radio, None) => tr(
                "Connected over 2.4 GHz. The charge is not known yet",
                "Подключена по 2,4 ГГц. Заряд пока неизвестен",
            )
            .to_owned(),
            (Link::Radio, Some(charge)) => trf!(
                "Connected over 2.4 GHz. Battery: {charge}%",
                "Подключена по 2,4 ГГц. Заряд батареи: {charge} %"
            ),
        }));
    }
}
