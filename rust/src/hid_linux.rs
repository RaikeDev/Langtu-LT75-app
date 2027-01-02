//! Keyboard access through hidraw.

use crate::lang::tr;
use crate::usb::{Link, REPORT_SIZE, Report, failure, not_connected, several};
use libc::{Ioctl, c_int};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

// HIDIOCSFEATURE and HIDIOCGFEATURE for a 64-byte report plus its ID, and HIDIOCGRAWINFO.
const SET_FEATURE: Ioctl = libc::_IOWR::<[u8; REPORT_SIZE + 1]>(b'H' as u32, 6);
const GET_FEATURE: Ioctl = libc::_IOWR::<[u8; REPORT_SIZE + 1]>(b'H' as u32, 7);
const RAW_INFO: Ioctl = libc::_IOR::<[u8; 8]>(b'H' as u32, 3);

pub struct Hid(File);

pub struct Device {
    link: Link,
    path: PathBuf,
}

fn check_rc(result: c_int) -> io::Result<usize> {
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(result as usize)
    }
}

fn attr(path: &Path, name: &str, value: &str) -> bool {
    fs::read_to_string(path.join(name)).is_ok_and(|s| s.trim() == value)
}

fn node(device: &Path, interface: u8) -> io::Result<PathBuf> {
    let interface = device.join(format!(
        "{}:1.{interface}",
        device.file_name().unwrap().to_string_lossy()
    ));
    let missing = tr(
        "The service HID interface of the screen is missing.",
        "Служебный HID-интерфейс экранчика отсутствует.",
    );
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

pub fn device(link: Link) -> io::Result<Device> {
    let (vendor, id, product) = link.usb();
    let mut found = None;
    for entry in fs::read_dir("/sys/bus/usb/devices")? {
        let path = entry?.path();
        if attr(&path, "product", product)
            && attr(&path, "idVendor", &format!("{vendor:04x}"))
            && attr(&path, "idProduct", &format!("{id:04x}"))
        {
            if found.is_some() {
                return Err(several());
            }
            found = Some(Device { link, path });
        }
    }
    found.ok_or_else(not_connected)
}

pub fn open(device: &Device, interface: u8) -> io::Result<Hid> {
    let (vendor, id, _) = device.link.usb();
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(node(&device.path, interface)?)
        .map_err(|error| {
            if error.kind() == io::ErrorKind::PermissionDenied {
                failure(tr("No USB access to the LT75 Pro. Check that the access rule is installed, then reconnect the cable or the receiver.", "USB-доступ к LT75 Pro недоступен. Проверь, что правило доступа установлено, и переподключи кабель или приёмник."))
            } else {
                error
            }
        })?;
    let mut info = [0u8; 8];
    // struct hidraw_devinfo layout is u32 bus, u16 vendor, u16 product.
    check_rc(unsafe { libc::ioctl(file.as_raw_fd(), RAW_INFO, info.as_mut_ptr()) })?;
    if u32::from_ne_bytes(info[..4].try_into().unwrap()) != 3
        || u16::from_ne_bytes([info[4], info[5]]) != vendor
        || u16::from_ne_bytes([info[6], info[7]]) != id
    {
        return Err(failure(tr(
            "The USB device has changed. Start the operation again.",
            "USB-устройство сменилось. Запусти операцию заново.",
        )));
    }
    Ok(Hid(file))
}

impl Hid {
    /// Keeps other programs that respect the lock away until the device is closed.
    pub fn lock(&self) -> io::Result<bool> {
        match check_rc(unsafe { libc::flock(self.0.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) }) {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(false),
            Err(error) => Err(error),
        }
    }

    pub fn send_feature(&self, bytes: &mut [u8; REPORT_SIZE + 1]) -> io::Result<()> {
        let n =
            check_rc(unsafe { libc::ioctl(self.0.as_raw_fd(), SET_FEATURE, bytes.as_mut_ptr()) })?;
        if n == REPORT_SIZE || n == REPORT_SIZE + 1 {
            Ok(())
        } else {
            Err(failure(tr(
                "Incomplete USB control report.",
                "Неполный управляющий отчёт USB.",
            )))
        }
    }

    pub fn get_feature(&self, bytes: &mut [u8; REPORT_SIZE + 1]) -> io::Result<usize> {
        check_rc(unsafe { libc::ioctl(self.0.as_raw_fd(), GET_FEATURE, bytes.as_mut_ptr()) })
    }

    pub fn write(&mut self, packet: &[u8]) -> io::Result<()> {
        let written = self.0.write(packet)?;
        // The kernel may leave out the zero report ID.
        if written != packet.len() - 1 && written != packet.len() {
            return Err(failure(tr(
                "Incomplete data block over USB.",
                "Неполный блок данных по USB.",
            )));
        }
        Ok(())
    }

    pub fn next_report(&mut self, timeout: Duration) -> io::Result<Option<Report>> {
        let mut watch = libc::pollfd {
            fd: self.0.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let ready = check_rc(unsafe { libc::poll(&mut watch, 1, timeout.as_millis() as c_int) })?;
        if ready == 0 {
            return Ok(None);
        }
        if watch.revents & libc::POLLIN == 0 {
            return Err(failure(tr(
                "The connection to the keyboard was lost.",
                "Связь с клавиатурой прервана.",
            )));
        }
        let mut report = [0; REPORT_SIZE];
        if self.0.read(&mut report)? == 0 {
            return Err(failure(tr(
                "The connection to the keyboard was lost.",
                "Связь с клавиатурой прервана.",
            )));
        }
        Ok(Some(report))
    }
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
}
