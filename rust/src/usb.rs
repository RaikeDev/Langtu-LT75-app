use crate::image::CHUNK;
use crate::keys::{Action, KEYS};
use libc::{Ioctl, c_int};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

const REPORT_SIZE: usize = 64;
type Report = [u8; REPORT_SIZE];
// HIDIOCSFEATURE and HIDIOCGFEATURE for a 64-byte report plus its ID, and HIDIOCGRAWINFO.
const SET_FEATURE: Ioctl = libc::_IOWR::<[u8; REPORT_SIZE + 1]>(b'H' as u32, 6);
const GET_FEATURE: Ioctl = libc::_IOWR::<[u8; REPORT_SIZE + 1]>(b'H' as u32, 7);
const RAW_INFO: Ioctl = libc::_IOR::<[u8; 8]>(b'H' as u32, 3);
const ACK_TIMEOUT: Duration = Duration::from_secs(2);
const REPORT_PAUSE: Duration = Duration::from_millis(35);
const TRAILER: [u8; 2] = [0xaa, 0x55];
const SETTINGS: u8 = 0x17;

fn check_rc(result: c_int) -> io::Result<usize> {
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(result as usize)
    }
}

fn failure(message: impl Into<String>) -> io::Error {
    io::Error::other(message.into())
}

fn attr(path: &Path, name: &str, value: &str) -> bool {
    fs::read_to_string(path.join(name)).is_ok_and(|s| s.trim() == value)
}

fn node(device: &Path, interface: u8) -> io::Result<PathBuf> {
    let interface = device.join(format!(
        "{}:1.{interface}",
        device.file_name().unwrap().to_string_lossy()
    ));
    let missing = "Служебный HID-интерфейс экранчика отсутствует.";
    for child in fs::read_dir(interface).map_err(|_| failure(missing))? {
        let child = child?;
        if let Ok(devices) = fs::read_dir(child.path().join("hidraw")) {
            for raw in devices {
                let name = raw?.file_name();
                if name
                    .to_string_lossy()
                    .strip_prefix("hidraw")
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|x| x.is_ascii_digit()))
                {
                    return Ok(Path::new("/dev").join(name));
                }
            }
        }
    }
    Err(failure(missing))
}

pub fn device() -> io::Result<PathBuf> {
    let mut found = None;
    for entry in fs::read_dir("/sys/bus/usb/devices")? {
        let path = entry?.path();
        if attr(&path, "product", "LT75PR0-USB")
            && attr(&path, "idVendor", "0c45")
            && attr(&path, "idProduct", "8009")
        {
            if found.is_some() {
                return Err(failure("Подключена более чем одна LT75 Pro."));
            }
            found = Some(path);
        }
    }
    found.ok_or_else(|| failure("Подключи LT75 Pro кабелем USB‑C и выбери проводной режим."))
}

fn open(device: &Path, interface: u8) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(node(device, interface)?)
        .map_err(|error| {
            if error.kind() == io::ErrorKind::PermissionDenied {
                failure("USB-доступ к LT75 Pro недоступен. Проверь проводное подключение и активный локальный сеанс.")
            } else {
                error
            }
        })?;
    let mut info = [0u8; 8];
    // struct hidraw_devinfo layout is u32 bus, u16 vendor, u16 product.
    check_rc(unsafe { libc::ioctl(file.as_raw_fd(), RAW_INFO, info.as_mut_ptr()) })?;
    if u32::from_ne_bytes(info[..4].try_into().unwrap()) != 3
        || u16::from_ne_bytes([info[4], info[5]]) != 0x0c45
        || u16::from_ne_bytes([info[6], info[7]]) != 0x8009
    {
        return Err(failure(
            "USB-устройство сменилось. Запусти операцию заново.",
        ));
    }
    Ok(file)
}

pub fn check_access() -> io::Result<()> {
    let device = device()?;
    open(&device, 2)?;
    open(&device, 3)?;
    Ok(())
}

fn send(control: &File, report: &Report) -> io::Result<()> {
    let mut bytes = [0; REPORT_SIZE + 1];
    bytes[1..].copy_from_slice(report);
    let n = check_rc(unsafe { libc::ioctl(control.as_raw_fd(), SET_FEATURE, bytes.as_mut_ptr()) })?;
    if n == REPORT_SIZE || n == REPORT_SIZE + 1 {
        Ok(())
    } else {
        Err(failure("Неполный управляющий отчёт USB."))
    }
}

fn command(control: &File, opcode: u8, slot: u8, argument: u16) -> io::Result<()> {
    let mut report = [0; REPORT_SIZE];
    report[..3].copy_from_slice(&[4, opcode, slot]);
    report[8..10].copy_from_slice(&argument.to_le_bytes());
    send(control, &report)?;
    let deadline = Instant::now() + Duration::from_millis(800);
    while Instant::now() < deadline {
        sleep(Duration::from_millis(5));
        let mut reply = [0; REPORT_SIZE + 1];
        let n =
            check_rc(unsafe { libc::ioctl(control.as_raw_fd(), GET_FEATURE, reply.as_mut_ptr()) })?;
        if is_command_ack(&reply[..n.min(reply.len())], opcode) {
            return Ok(());
        }
    }
    Err(failure(format!(
        "Клавиатура не подтвердила команду {opcode:02x}."
    )))
}

fn operation(control: &File, action: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    check_rc(unsafe { libc::flock(control.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) }).map_err(
        |error| {
            if error.kind() == io::ErrorKind::WouldBlock {
                failure("Клавиатура занята другой программой. Закрой её и повтори.")
            } else {
                error
            }
        },
    )?;
    let result = command(control, 0x18, 0, 0).and_then(|()| action());
    let finish = command(control, 0x02, 0, 0);
    result.and(finish)
}

pub fn clock() -> io::Result<()> {
    let control = open(&device()?, 3)?;
    operation(&control, || {
        command(&control, 0x28, 0, 1)?;
        let clock = Command::new("/usr/bin/date")
            .env("LC_ALL", "C")
            .arg("+%y %m %d %H %M %S")
            .output()?;
        let values: Vec<u8> = String::from_utf8_lossy(&clock.stdout)
            .split_ascii_whitespace()
            .map(str::parse)
            .collect::<Result<_, _>>()
            .map_err(|_| failure("Не удалось прочитать системное время."))?;
        if !clock.status.success() || values.len() != 6 {
            return Err(failure("Не удалось прочитать системное время."));
        }
        let mut report = [0; REPORT_SIZE];
        report[..3].copy_from_slice(&[0, 1, 0x5a]);
        report[3..9].copy_from_slice(&values);
        report[62..].copy_from_slice(&[0x55, 0xaa]);
        send(&control, &report)?;
        sleep(Duration::from_millis(20));
        Ok(())
    })
}

/// Sends one settings block: the command that announces it, then the data in 64-byte reports.
fn store(opcode: u8, slot: u8, data: &[Report]) -> io::Result<()> {
    let control = open(&device()?, 3)?;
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

/// Which of its parameters a lighting effect uses.
#[derive(Clone, Copy, PartialEq)]
pub enum Motion {
    Still,
    Speed,
    Horizontal,
    Vertical,
}

pub struct Effect {
    pub name: &'static str,
    pub mode: u8,
    pub colored: bool,
    pub motion: Motion,
}

const fn effect(name: &'static str, mode: u8, colored: bool, motion: Motion) -> Effect {
    Effect {
        name,
        mode,
        colored,
        motion,
    }
}

pub const PER_KEY: u8 = 0x80;
pub const EFFECTS: [Effect; 21] = [
    effect("Постоянный свет", 1, true, Motion::Still),
    effect("Вспышка нажатия", 2, true, Motion::Speed),
    effect("Затухание нажатия", 3, true, Motion::Speed),
    effect("Мерцание", 4, true, Motion::Speed),
    effect("Падение", 5, true, Motion::Speed),
    effect("Разноцветные переливы", 6, false, Motion::Speed),
    effect("Дыхание", 7, true, Motion::Speed),
    effect("Смена спектра", 8, false, Motion::Speed),
    effect("Волна от центра", 9, true, Motion::Speed),
    effect("Прокрутка", 10, true, Motion::Vertical),
    effect("Бегущая волна", 11, true, Motion::Horizontal),
    effect("Вращение", 12, true, Motion::Horizontal),
    effect("Взрыв", 13, true, Motion::Speed),
    effect("Запуск", 14, true, Motion::Speed),
    effect("Круги на воде", 15, true, Motion::Speed),
    effect("Поток", 16, true, Motion::Horizontal),
    effect("Пульсация", 17, true, Motion::Speed),
    effect("Наклонная волна", 18, true, Motion::Horizontal),
    effect("Челнок", 19, true, Motion::Speed),
    effect("Свой цвет клавиш", PER_KEY, false, Motion::Still),
    effect("Выключено", 0, false, Motion::Still),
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
        .ok_or_else(|| failure("Неизвестный эффект подсветки."))?;
    if !(1..=5).contains(&light.brightness) || !(1..=5).contains(&light.speed) {
        return Err(failure("Яркость и скорость должны быть от 1 до 5."));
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
    store(0x13, 0, &[light_report(light)?])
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

pub fn key_colors(colors: &[[u8; 3]; KEYS.len()]) -> io::Result<()> {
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

/// Replaces the whole main layer. The Fn layer is not touched.
pub fn key_actions(actions: &[Action; KEYS.len()]) -> io::Result<()> {
    let entries = KEYS.iter().zip(actions);
    store(
        0x11,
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
        return Err(failure("Недопустимые параметры клавиатуры."));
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
    let device = device()?;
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
        while next_report(&mut display, Duration::ZERO)?.is_some() {}
        let parts = payload.as_chunks::<CHUNK>().0;
        for (index, part) in parts.iter().enumerate() {
            packet[1..].copy_from_slice(part);
            let written = display.write(&packet)?;
            if written != CHUNK && written != CHUNK + 1 {
                return Err(failure("Неполный блок изображения по USB."));
            }
            let deadline = Instant::now() + ACK_TIMEOUT;
            loop {
                let left = deadline.saturating_duration_since(Instant::now());
                match next_report(&mut display, left)? {
                    Some(reply) if is_chunk_ack(&reply) => break,
                    Some(_) => {}
                    None => {
                        return Err(failure(format!(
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

fn next_report(display: &mut File, timeout: Duration) -> io::Result<Option<Report>> {
    let mut watch = libc::pollfd {
        fd: display.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    let ready = check_rc(unsafe { libc::poll(&mut watch, 1, timeout.as_millis() as c_int) })?;
    if ready == 0 {
        return Ok(None);
    }
    if watch.revents & libc::POLLIN == 0 {
        return Err(failure("Связь с клавиатурой прервана."));
    }
    let mut report = [0; REPORT_SIZE];
    if display.read(&mut report)? == 0 {
        return Err(failure("Связь с клавиатурой прервана."));
    }
    Ok(Some(report))
}

fn is_chunk_ack(report: &Report) -> bool {
    report.starts_with(&[1, 0x5a, 2])
}

fn is_command_ack(reply: &[u8], opcode: u8) -> bool {
    // The report may be preceded by its zero ID.
    let reply = reply.strip_prefix(&[0]).unwrap_or(reply);
    reply.len() >= 4 && reply[..2] == [4, opcode] && reply[3] == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ioctl_numbers_match_hidraw() {
        if cfg!(any(target_arch = "x86_64", target_arch = "aarch64")) {
            assert_eq!(SET_FEATURE as u32, 0xC0414806);
            assert_eq!(GET_FEATURE as u32, 0xC0414807);
            assert_eq!(RAW_INFO as u32, 0x80084803);
        }
    }

    #[test]
    fn only_successful_replies_confirm_a_command() {
        assert!(is_command_ack(&[4, 0x18, 0, 1], 0x18));
        assert!(is_command_ack(&[0, 4, 0x18, 0, 1], 0x18));
        assert!(!is_command_ack(&[0, 4, 0x18, 0, 0], 0x18));
        assert!(!is_command_ack(&[0, 4, 0x02, 0, 1], 0x18));
        assert!(!is_command_ack(&[0, 4, 0x18], 0x18));
    }

    const LIGHT: Light = Light {
        mode: 11,
        color: [1, 2, 3],
        rainbow: false,
        brightness: 5,
        speed: 2,
        reverse: true,
    };

    #[test]
    fn light_report_layout() {
        let report = light_report(LIGHT).unwrap();
        assert_eq!(report[..4], [11, 1, 2, 3]);
        assert_eq!(report[8..12], [0, 5, 2, 1]);
        assert_eq!(report[14..16], TRAILER);
        let scrolling = light_report(Light { mode: 10, ..LIGHT }).unwrap();
        assert_eq!(scrolling[11], 3);
        let spectrum = light_report(Light { mode: 8, ..LIGHT }).unwrap();
        assert_eq!(spectrum[8..12], [1, 5, 2, 0]);
        let off = light_report(Light { mode: 0, ..LIGHT }).unwrap();
        assert_eq!(off[..14], [0; 14]);
        assert!(light_report(Light { mode: 20, ..LIGHT }).is_err());
        assert!(
            light_report(Light {
                brightness: 6,
                ..LIGHT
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
