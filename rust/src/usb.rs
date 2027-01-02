use crate::hid::{Hid, device, open};
use crate::image::CHUNK;
use crate::keys::{Action, KEYS};
use crate::lang::{tr, trf};
use crate::macros::{self, Macros};
use gtk::glib;
use std::io;
use std::sync::{Mutex, MutexGuard};
use std::thread::sleep;
use std::time::{Duration, Instant};

pub const REPORT_SIZE: usize = 64;
pub type Report = [u8; REPORT_SIZE];
const ACK_TIMEOUT: Duration = Duration::from_secs(2);
const REPORT_PAUSE: Duration = Duration::from_millis(35);
const TRAILER: [u8; 2] = [0xaa, 0x55];
const LIGHT: u8 = 0x13;
const SETTINGS: u8 = 0x17;
const MAIN_LAYER: u8 = 0x11;
const FN_LAYER: u8 = 0x27;
/// Packets of the receiver: three header bytes, the data and a checksum.
const PACKET: usize = 32;
const PACKET_DATA: usize = 28;

/// How the computer reaches the keyboard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Link {
    Cable,
    Radio,
}

impl Link {
    /// Vendor, product and the product name. Apple keyboards share the numbers of the receiver.
    pub fn usb(self) -> (u16, u16, &'static str) {
        match self {
            Self::Cable => (0x0c45, 0x8009, "LT75PR0-USB"),
            Self::Radio => (0x05ac, 0x024f, "LT75PRO-2.4G"),
        }
    }
}

/// The cable is preferred: only it can carry pictures and key colours.
pub fn link() -> io::Result<Link> {
    device(Link::Cable)
        .map(|_| Link::Cable)
        .or_else(|error| device(Link::Radio).map(|_| Link::Radio).map_err(|_| error))
}

/// One exchange with the keyboard at a time.
fn bus() -> MutexGuard<'static, ()> {
    static BUS: Mutex<()> = Mutex::new(());
    BUS.lock().unwrap_or_else(|error| error.into_inner())
}

pub fn not_connected() -> io::Error {
    failure(tr(
        "Connect the LT75 Pro with a USB‑C cable in wired mode or plug in its 2.4 GHz receiver.",
        "Подключи LT75 Pro кабелем USB‑C в проводном режиме или вставь её приёмник 2,4 ГГц.",
    ))
}

/// Refuses what the vendor program does not offer over the radio either.
pub fn require_cable() -> io::Result<()> {
    match link()? {
        Link::Cable => Ok(()),
        Link::Radio => Err(failure(tr(
            "This works only over the cable. Connect the keyboard with USB‑C in wired mode.",
            "Это работает только по кабелю. Подключи клавиатуру через USB‑C в проводном режиме.",
        ))),
    }
}

pub fn several() -> io::Error {
    failure(tr(
        "More than one LT75 Pro is connected.",
        "Подключена более чем одна LT75 Pro.",
    ))
}

pub fn failure(message: impl Into<String>) -> io::Error {
    io::Error::other(message.into())
}

pub fn check_access() -> io::Result<Link> {
    let link = link()?;
    let device = device(link)?;
    open(&device, 3)?;
    if link == Link::Cable {
        open(&device, 2)?;
    }
    Ok(link)
}

fn send(control: &Hid, report: &Report) -> io::Result<()> {
    let mut bytes = [0; REPORT_SIZE + 1];
    bytes[1..].copy_from_slice(report);
    control.send_feature(&mut bytes)
}

fn command(control: &Hid, opcode: u8, slot: u8, argument: u16) -> io::Result<()> {
    let mut report = [0; REPORT_SIZE];
    report[..3].copy_from_slice(&[4, opcode, slot]);
    report[8..10].copy_from_slice(&argument.to_le_bytes());
    send(control, &report)?;
    let deadline = Instant::now() + Duration::from_millis(800);
    while Instant::now() < deadline {
        sleep(Duration::from_millis(5));
        let mut reply = [0; REPORT_SIZE + 1];
        let n = control.get_feature(&mut reply)?;
        match command_reply(&reply[..n.min(reply.len())], opcode) {
            Some(1) => return Ok(()),
            Some(0xff) => break,
            _ => {}
        }
    }
    Err(failure(trf!(
        "The keyboard did not confirm command {opcode:02x}.",
        "Клавиатура не подтвердила команду {opcode:02x}."
    )))
}

fn lock(hid: &Hid) -> io::Result<()> {
    if hid.lock()? {
        return Ok(());
    }
    Err(failure(tr(
        "Another program is using the keyboard. Close it and try again.",
        "Клавиатура занята другой программой. Закрой её и повтори.",
    )))
}

fn operation(control: &Hid, action: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    operation_from(0x18, control, action)
}

/// Runs the action between the commands that open and close a write.
fn operation_from(
    start: u8,
    control: &Hid,
    mut action: impl FnMut() -> io::Result<()>,
) -> io::Result<()> {
    lock(control)?;
    // The keyboard now and then rejects a correct write and accepts it when it is repeated.
    let mut attempt = 1;
    loop {
        let result = command(control, start, 0, 0).and_then(|()| action());
        let result = result.and(command(control, 0x02, 0, 0));
        if result.is_ok() || attempt == 3 {
            return result;
        }
        attempt += 1;
        sleep(Duration::from_millis(100));
    }
}

fn now() -> io::Result<glib::DateTime> {
    glib::DateTime::now_local().map_err(|_| {
        failure(tr(
            "Could not read the system time.",
            "Не удалось прочитать системное время.",
        ))
    })
}

fn clock_report(now: &glib::DateTime) -> Report {
    let values = [
        now.year() % 100,
        now.month(),
        now.day_of_month(),
        now.hour(),
        now.minute(),
        now.second(),
    ]
    .map(|value| value as u8);
    let mut report = [0; REPORT_SIZE];
    report[..3].copy_from_slice(&[0, 1, 0x5a]);
    report[3..9].copy_from_slice(&values);
    report[62..].copy_from_slice(&[0x55, 0xaa]);
    report
}

pub fn clock() -> io::Result<()> {
    let _bus = bus();
    if link()? == Link::Radio {
        let now = now()?;
        let mut report = clock_report(&now);
        report[10] = (now.day_of_week() % 7) as u8;
        return radio(0x0c, &short(&report));
    }
    let control = open(&device(Link::Cable)?, 3)?;
    operation(&control, || {
        command(&control, 0x28, 0, 1)?;
        send(&control, &clock_report(&now()?))?;
        sleep(Duration::from_millis(20));
        Ok(())
    })
}

/// Sends one settings block: the command that announces it, then the data in 64-byte reports.
fn store(opcode: u8, slot: u8, data: &[Report]) -> io::Result<()> {
    let _bus = bus();
    if link()? == Link::Radio {
        return match opcode {
            LIGHT => radio(0x05, &short(&data[0])),
            SETTINGS => radio(0x07, &short(&data[0])),
            MAIN_LAYER => radio(0x10, data.as_flattened()),
            FN_LAYER => radio(0x12, data.as_flattened()),
            _ => require_cable(),
        };
    }
    let control = open(&device(Link::Cable)?, 3)?;
    operation(&control, || {
        command(&control, opcode, slot, data.len() as u16)?;
        for report in data {
            send(&control, report)?;
            sleep(REPORT_PAUSE);
        }
        Ok(())
    })?;
    if opcode == SETTINGS {
        return Ok(());
    }
    // The firmware stores the applied data when it receives 04 f0.
    let mut save = [0; REPORT_SIZE];
    save[..2].copy_from_slice(&[4, 0xf0]);
    send(&control, &save)
}

/// Over the radio the same settings take 16 bytes instead of 64.
fn short(report: &Report) -> [u8; 16] {
    let mut short = [0; 16];
    short[..14].copy_from_slice(&report[..14]);
    short[14..].copy_from_slice(&TRAILER);
    short
}

fn packet(opcode: u8, length: u8, index: u8, data: &[u8]) -> [u8; PACKET] {
    let mut packet = [0; PACKET];
    packet[..3].copy_from_slice(&[opcode, length, index]);
    packet[3..3 + data.len()].copy_from_slice(data);
    packet[PACKET - 1] = packet
        .iter()
        .fold(0, |sum: u8, byte| sum.wrapping_add(*byte));
    packet
}

/// Sends a packet and returns the reply, which starts with the same three bytes.
fn exchange(receiver: &mut Hid, packet: &[u8; PACKET]) -> io::Result<Report> {
    while receiver.next_report(Duration::ZERO)?.is_some() {}
    let mut bytes = [0; PACKET + 1];
    bytes[1..].copy_from_slice(packet);
    receiver.write(&bytes)?;
    let deadline = Instant::now() + Duration::from_millis(300);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match receiver.next_report(left)? {
            Some(reply) if reply[..3] == packet[..3] => return Ok(reply),
            Some(_) => {}
            None => {
                return Err(failure(tr(
                    "The keyboard does not answer over 2.4 GHz. Press any key to wake it up and check that it is in 2.4 GHz mode.",
                    "Клавиатура не отвечает по 2,4 ГГц. Нажми любую клавишу, чтобы её разбудить, и проверь, что включён режим 2,4 ГГц.",
                )));
            }
        }
    }
}

fn receiver() -> io::Result<Hid> {
    let receiver = open(&device(Link::Radio)?, 3)?;
    lock(&receiver)?;
    Ok(receiver)
}

fn radio(opcode: u8, data: &[u8]) -> io::Result<()> {
    let mut receiver = receiver()?;
    for (index, part) in data.chunks(PACKET_DATA).enumerate() {
        let packet = packet(opcode, part.len() as u8, index as u8, part);
        exchange(&mut receiver, &packet)?;
        sleep(Duration::from_millis(2));
    }
    Ok(())
}

/// The charge in percent. The keyboard reports it only over the radio.
pub fn battery() -> io::Result<Option<u8>> {
    let _bus = bus();
    let reply = exchange(&mut receiver()?, &packet(0x20, 1, 0, &[]))?;
    Ok((reply[3] != 0).then_some(reply[3].min(100)))
}

/// Pads the macros to whole blocks, followed by one more that ends with the trailer.
fn macro_blocks(mut table: Vec<u8>, size: usize) -> Vec<u8> {
    table.resize(table.len().next_multiple_of(size) + size, 0);
    let end = table.len() - TRAILER.len();
    table[end..].copy_from_slice(&TRAILER);
    table
}

pub fn key_macros(macros: &Macros) -> io::Result<()> {
    let table = macros::table(macros)?;
    let _bus = bus();
    if link()? == Link::Radio {
        let rest = (table.len() % PACKET_DATA) as u8;
        let blocks = macro_blocks(table, PACKET_DATA);
        let mut receiver = receiver()?;
        let last = blocks.len() / PACKET_DATA - 1;
        for (index, part) in blocks.chunks(PACKET_DATA).enumerate() {
            let length = if index == last {
                rest
            } else {
                PACKET_DATA as u8
            };
            exchange(&mut receiver, &packet(0x09, length, index as u8, part))?;
            sleep(Duration::from_millis(2));
        }
        return Ok(());
    }
    let blocks = macro_blocks(table, REPORT_SIZE);
    let reports = blocks.as_chunks::<REPORT_SIZE>().0;
    let control = open(&device(Link::Cable)?, 3)?;
    operation_from(0x19, &control, || {
        command(&control, 0x15, 0, reports.len() as u16)?;
        sleep(Duration::from_millis(30));
        for report in reports {
            send(&control, report)?;
            sleep(REPORT_PAUSE);
        }
        Ok(())
    })
}

#[cfg(not(windows))]
/// Shows key colours without storing them until `frame` returns nothing.
pub fn stream(mut frame: impl FnMut() -> io::Result<Option<Colors>>) -> io::Result<()> {
    let _bus = bus();
    require_cable()?;
    let control = open(&device(Link::Cable)?, 3)?;
    lock(&control)?;
    let mut rejected = 0;
    while let Some(colors) = frame()? {
        let reports = stream_reports(&colors);
        let result = command(&control, 0x20, 0, reports.len() as u16).and_then(|()| {
            for report in &reports {
                send(&control, report)?;
                sleep(Duration::from_millis(3));
            }
            Ok(())
        });
        // The next frame replaces a rejected one, see `operation_from`.
        match result.and(command(&control, 0x02, 0, 0)) {
            Ok(()) => rejected = 0,
            Err(error) if rejected == 2 => return Err(error),
            Err(_) => rejected += 1,
        }
    }
    Ok(())
}

#[cfg(not(windows))]
/// Unlike the stored colours, the streamed ones follow each other without gaps.
fn stream_reports(colors: &Colors) -> [Report; 9] {
    let mut reports = [[0; REPORT_SIZE]; 9];
    let entries = reports.as_flattened_mut().as_chunks_mut::<4>().0;
    for ((entry, key), &[r, g, b]) in entries.iter_mut().zip(&KEYS).zip(colors) {
        *entry = [key.index, r, g, b];
    }
    reports
}

/// Which of its parameters a lighting effect uses.
#[derive(Clone, Copy, PartialEq)]
pub enum Motion {
    Still,
    Speed,
    Horizontal,
    Vertical,
}

pub struct Effect {
    pub english: &'static str,
    pub russian: &'static str,
    pub mode: u8,
    pub colored: bool,
    pub motion: Motion,
}

const fn effect(
    english: &'static str,
    russian: &'static str,
    mode: u8,
    colored: bool,
    motion: Motion,
) -> Effect {
    Effect {
        english,
        russian,
        mode,
        colored,
        motion,
    }
}

pub type Colors = [[u8; 3]; KEYS.len()];
pub type Actions = [Action; KEYS.len()];

pub const PER_KEY: u8 = 0x80;
pub const EFFECTS: [Effect; 21] = [
    effect("Static", "Постоянный свет", 1, true, Motion::Still),
    effect(
        "Light up on press",
        "Вспышка нажатия",
        2,
        true,
        Motion::Speed,
    ),
    effect(
        "Fade out on press",
        "Затухание нажатия",
        3,
        true,
        Motion::Speed,
    ),
    effect("Glitter", "Мерцание", 4, true, Motion::Speed),
    effect("Falling", "Падение", 5, true, Motion::Speed),
    effect(
        "Colourful",
        "Разноцветные переливы",
        6,
        false,
        Motion::Speed,
    ),
    effect("Breathing", "Дыхание", 7, true, Motion::Speed),
    effect("Spectrum", "Смена спектра", 8, false, Motion::Speed),
    effect("Outward", "Волна от центра", 9, true, Motion::Speed),
    effect("Scrolling", "Прокрутка", 10, true, Motion::Vertical),
    effect("Rolling", "Бегущая волна", 11, true, Motion::Horizontal),
    effect("Rotating", "Вращение", 12, true, Motion::Horizontal),
    effect("Explosion", "Взрыв", 13, true, Motion::Speed),
    effect("Launch", "Запуск", 14, true, Motion::Speed),
    effect("Ripples", "Круги на воде", 15, true, Motion::Speed),
    effect("Flowing", "Поток", 16, true, Motion::Horizontal),
    effect("Pulsating", "Пульсация", 17, true, Motion::Speed),
    effect(
        "Tilted wave",
        "Наклонная волна",
        18,
        true,
        Motion::Horizontal,
    ),
    effect("Shuttle", "Челнок", 19, true, Motion::Speed),
    effect(
        "Per-key colours",
        "Свой цвет клавиш",
        PER_KEY,
        false,
        Motion::Still,
    ),
    effect("Off", "Выключено", 0, false, Motion::Still),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub mode: u8,
    pub color: [u8; 3],
    pub rainbow: bool,
    pub brightness: u8,
    pub speed: u8,
    pub reverse: bool,
}

fn light_report(light: Light) -> io::Result<Report> {
    let effect = EFFECTS
        .iter()
        .find(|effect| effect.mode == light.mode)
        .ok_or_else(|| {
            failure(tr(
                "Unknown lighting effect.",
                "Неизвестный эффект подсветки.",
            ))
        })?;
    if !(1..=5).contains(&light.brightness) || !(1..=5).contains(&light.speed) {
        return Err(failure(tr(
            "Brightness and speed must be from 1 to 5.",
            "Яркость и скорость должны быть от 1 до 5.",
        )));
    }
    let mut report = [0; REPORT_SIZE];
    report[0] = light.mode;
    if light.mode == PER_KEY {
        report[9] = 5;
    } else if light.mode != 0 {
        // Right, left, up and down are 0, 1, 2 and 3.
        let direction = match effect.motion {
            Motion::Vertical => 2 + u8::from(light.reverse),
            Motion::Horizontal => u8::from(light.reverse),
            _ => 0,
        };
        report[1..4].copy_from_slice(&light.color);
        report[8..12].copy_from_slice(&[
            u8::from(light.rainbow || !effect.colored),
            light.brightness,
            light.speed,
            direction,
        ]);
    }
    report[14..16].copy_from_slice(&TRAILER);
    Ok(report)
}

pub fn lighting(light: Light) -> io::Result<()> {
    store(LIGHT, 0, &[light_report(light)?])
}

/// Four bytes for each key index, with the trailer in the last two bytes.
fn key_table(entries: impl Iterator<Item = (u8, [u8; 4])>) -> [Report; 9] {
    let mut table = [[0; REPORT_SIZE]; 9];
    for (index, entry) in entries {
        let at = usize::from(index) * 4;
        table[at / REPORT_SIZE][at % REPORT_SIZE..][..4].copy_from_slice(&entry);
    }
    table[8][62..].copy_from_slice(&TRAILER);
    table
}

pub fn key_colors(colors: &Colors) -> io::Result<()> {
    require_cable()?;
    lighting(Light {
        mode: PER_KEY,
        color: [0; 3],
        rainbow: false,
        brightness: 5,
        speed: 3,
        reverse: false,
    })?;
    let entries = KEYS.iter().zip(colors);
    store(
        0x23,
        0,
        &key_table(entries.map(|(key, &[r, g, b])| (key.index, [key.index, r, g, b]))),
    )
}

/// Replaces the whole Fn layer. The main layer is not touched.
pub fn fn_actions(actions: &Actions) -> io::Result<()> {
    let entries = KEYS.iter().zip(actions);
    store(
        FN_LAYER,
        0,
        &key_table(entries.map(|(key, action)| (key.index, action.fn_entry(key)))),
    )
}

/// Replaces the whole main layer. The Fn layer is not touched.
pub fn key_actions(actions: &Actions) -> io::Result<()> {
    let entries = KEYS.iter().zip(actions);
    store(
        MAIN_LAYER,
        0,
        &key_table(entries.map(|(key, action)| (key.index, action.entry(key)))),
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub sleep: u8,
    pub response: u8,
    pub block_alt_tab: bool,
    pub block_alt_f4: bool,
    pub block_win: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sleep: 2,
            response: 2,
            block_alt_tab: false,
            block_alt_f4: false,
            block_win: false,
        }
    }
}

fn settings_report(settings: Settings) -> io::Result<Report> {
    if settings.sleep > 3 || !(1..=5).contains(&settings.response) {
        return Err(failure(tr(
            "Invalid keyboard settings.",
            "Недопустимые параметры клавиатуры.",
        )));
    }
    let mut report = [0; REPORT_SIZE];
    report[1..5].copy_from_slice(&[
        1,
        settings.block_alt_tab.into(),
        settings.block_alt_f4.into(),
        settings.block_win.into(),
    ]);
    report[6] = settings.sleep;
    report[8] = settings.response;
    report[62..].copy_from_slice(&TRAILER);
    Ok(report)
}

pub fn settings(settings: Settings) -> io::Result<()> {
    store(SETTINGS, 1, &[settings_report(settings)?])
}

/// The two reports that choose the slot for the next upload. The second one also resets the
/// keyboard settings to `Settings::default()`.
fn slot_reports(slot: u8) -> [(u8, Report); 2] {
    let mut select = [0; REPORT_SIZE];
    select[..2].copy_from_slice(&[0x5a, slot]);
    select[62..].copy_from_slice(&TRAILER);
    let mut screens = [0; REPORT_SIZE];
    screens[6..9].copy_from_slice(&[2, 7, 2]);
    screens[62..].copy_from_slice(&TRAILER);
    [(0x28, select), (SETTINGS, screens)]
}

pub fn upload(slot: u8, payload: &[u8], progress: impl Fn(f64)) -> io::Result<()> {
    let _bus = bus();
    require_cable()?;
    let device = device(Link::Cable)?;
    let control = open(&device, 3)?;
    let mut display = open(&device, 2)?;
    // Without this the keyboard confirms the data but does not show it.
    for (opcode, report) in slot_reports(slot) {
        operation(&control, || {
            command(&control, opcode, 0, 1)?;
            send(&control, &report)?;
            sleep(Duration::from_millis(80));
            Ok(())
        })?;
    }
    let mut packet = [0; CHUNK + 1];
    operation(&control, || {
        command(&control, 0x72, slot, (payload.len() / CHUNK) as u16)?;
        while display.next_report(Duration::ZERO)?.is_some() {}
        let parts = payload.as_chunks::<CHUNK>().0;
        for (index, part) in parts.iter().enumerate() {
            packet[1..].copy_from_slice(part);
            display.write(&packet)?;
            let deadline = Instant::now() + ACK_TIMEOUT;
            loop {
                let left = deadline.saturating_duration_since(Instant::now());
                match display.next_report(left)? {
                    Some(reply) if is_chunk_ack(&reply) => break,
                    Some(_) => {}
                    None => {
                        return Err(failure(trf!(
                            "The keyboard did not confirm block {}.",
                            "Клавиатура не подтвердила блок {}.",
                            index + 1
                        )));
                    }
                }
            }
            progress((index + 1) as f64 / parts.len() as f64);
            sleep(Duration::from_millis(10));
        }
        Ok(())
    })
}

fn is_chunk_ack(report: &Report) -> bool {
    report.starts_with(&[1, 0x5a, 2])
}

/// The keyboard's answer to the command: 1 is accepted, 0xff is rejected.
fn command_reply(reply: &[u8], opcode: u8) -> Option<u8> {
    // The report may be preceded by its zero ID.
    let reply = reply.strip_prefix(&[0]).unwrap_or(reply);
    (reply.len() >= 4 && reply[..2] == [4, opcode]).then(|| reply[3])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_is_matched_to_its_command() {
        assert_eq!(command_reply(&[4, 0x18, 0, 1], 0x18), Some(1));
        assert_eq!(command_reply(&[0, 4, 0x18, 0, 1], 0x18), Some(1));
        assert_eq!(command_reply(&[0, 4, 0x18, 0, 0], 0x18), Some(0));
        assert_eq!(command_reply(&[0, 4, 0x02, 0, 0xff], 0x02), Some(0xff));
        assert_eq!(command_reply(&[0, 4, 0x02, 0, 1], 0x18), None);
        assert_eq!(command_reply(&[0, 4, 0x18], 0x18), None);
    }

    const SAMPLE: Light = Light {
        mode: 11,
        color: [1, 2, 3],
        rainbow: false,
        brightness: 5,
        speed: 2,
        reverse: true,
    };

    #[test]
    fn light_report_layout() {
        let report = light_report(SAMPLE).unwrap();
        assert_eq!(report[..4], [11, 1, 2, 3]);
        assert_eq!(report[8..12], [0, 5, 2, 1]);
        assert_eq!(report[14..16], TRAILER);
        let scrolling = light_report(Light { mode: 10, ..SAMPLE }).unwrap();
        assert_eq!(scrolling[11], 3);
        let spectrum = light_report(Light { mode: 8, ..SAMPLE }).unwrap();
        assert_eq!(spectrum[8..12], [1, 5, 2, 0]);
        let off = light_report(Light { mode: 0, ..SAMPLE }).unwrap();
        assert_eq!(off[..14], [0; 14]);
        assert!(light_report(Light { mode: 20, ..SAMPLE }).is_err());
        assert!(
            light_report(Light {
                brightness: 6,
                ..SAMPLE
            })
            .is_err()
        );
    }

    #[test]
    fn key_table_layout() {
        let table = key_table([(1, [1, 2, 3, 4]), (121, [5, 6, 7, 8])].into_iter());
        let bytes = table.as_flattened();
        assert_eq!(bytes[..8], [0, 0, 0, 0, 1, 2, 3, 4]);
        assert_eq!(bytes[484..488], [5, 6, 7, 8]);
        assert_eq!(bytes[574..], TRAILER);
    }

    #[test]
    fn radio_packets_end_with_a_checksum() {
        let light = packet(5, 16, 0, &short(&light_report(SAMPLE).unwrap()));
        assert_eq!(light[..7], [5, 16, 0, 11, 1, 2, 3]);
        assert_eq!(light[11..19], [0, 5, 2, 1, 0, 0, 0xaa, 0x55]);
        let sum: u32 = light[..31].iter().map(|&byte| u32::from(byte)).sum();
        assert_eq!(u32::from(light[31]), sum % 256);
        assert_eq!(packet(0x20, 1, 0, &[])[31], 0x21);
    }

    #[test]
    fn macro_blocks_have_room_for_the_trailer() {
        for (length, blocks) in [(400, 8), (448, 8), (449, 9)] {
            let data = macro_blocks(vec![1; length], REPORT_SIZE);
            assert_eq!(data.len(), blocks * REPORT_SIZE);
            assert_eq!(data[data.len() - 2..], TRAILER);
            assert_eq!(data[length - 1..length + 1], [1, 0]);
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn streamed_colors_are_dense() {
        let mut colors = [[0; 3]; KEYS.len()];
        colors[1] = [7, 8, 9];
        let reports = stream_reports(&colors);
        assert_eq!(reports.as_flattened()[..8], [1, 0, 0, 0, 2, 7, 8, 9]);
        assert_eq!(reports.as_flattened()[320..], [0; 256]);
    }

    #[test]
    fn slot_reports_layout() {
        let [(select, slot), (settings, screens)] = slot_reports(3);
        assert_eq!((select, settings), (0x28, SETTINGS));
        assert_eq!(slot[..3], [0x5a, 3, 0]);
        assert_eq!(screens[..9], [0, 0, 0, 0, 0, 0, 2, 7, 2]);
        assert_eq!((&slot[62..], &screens[62..]), (&TRAILER[..], &TRAILER[..]));
    }

    #[test]
    fn settings_report_layout() {
        let settings = Settings {
            sleep: 3,
            response: 2,
            block_alt_tab: false,
            block_alt_f4: true,
            block_win: false,
        };
        let report = settings_report(settings).unwrap();
        assert_eq!(report[..9], [0, 1, 0, 1, 0, 0, 3, 0, 2]);
        assert_eq!(report[62..], TRAILER);
        assert!(
            settings_report(Settings {
                sleep: 4,
                ..settings
            })
            .is_err()
        );
    }
}
