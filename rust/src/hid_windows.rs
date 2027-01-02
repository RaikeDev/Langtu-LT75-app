//! Keyboard access through the Windows HID driver.

use crate::lang::{tr, trf};
use crate::usb::{Link, REPORT_SIZE, Report, failure, not_connected, several};
use hidapi::{DeviceInfo, HidApi, HidDevice, HidError};
use std::cell::OnceCell;
use std::fs::{File, TryLockError};
use std::io;
use std::time::Duration;

pub struct Hid {
    device: HidDevice,
    lock: OnceCell<File>,
}

fn usb_error(error: HidError) -> io::Error {
    failure(trf!(
        "Keyboard communication error: {error}",
        "Ошибка связи с клавиатурой: {error}"
    ))
}

/// The service interfaces of the only connected keyboard or receiver.
pub fn device(link: Link) -> io::Result<Vec<DeviceInfo>> {
    let (vendor, id, product) = link.usb();
    let interfaces: &[_] = match link {
        Link::Cable => &[(2, 0xff68), (3, 0xff13)],
        Link::Radio => &[(3, 0xff60)],
    };
    let api = HidApi::new().map_err(usb_error)?;
    let found: Vec<_> = api
        .device_list()
        .filter(|info| {
            (info.vendor_id(), info.product_id()) == (vendor, id)
                && info.product_string() == Some(product)
                && interfaces.contains(&(info.interface_number(), info.usage_page()))
        })
        .cloned()
        .collect();
    match found.len() {
        0 => Err(not_connected()),
        count if count <= interfaces.len() => Ok(found),
        _ => Err(several()),
    }
}

pub fn open(device: &[DeviceInfo], interface: i32) -> io::Result<Hid> {
    let info = device
        .iter()
        .find(|info| info.interface_number() == interface)
        .ok_or_else(|| {
            failure(tr(
                "The service HID interface of the screen is missing.",
                "Служебный HID-интерфейс экранчика отсутствует.",
            ))
        })?;
    let api = HidApi::new().map_err(usb_error)?;
    Ok(Hid {
        device: info.open_device(&api).map_err(usb_error)?,
        lock: OnceCell::new(),
    })
}

impl Hid {
    /// Keeps other copies of this program away until the device is closed.
    pub fn lock(&self) -> io::Result<bool> {
        // Windows refuses a second lock even through the same handle.
        if self.lock.get().is_some() {
            return Ok(true);
        }
        let file = File::create(std::env::temp_dir().join("langtu-screen.lock"))?;
        match file.try_lock() {
            Ok(()) => Ok(self.lock.set(file).is_ok()),
            Err(TryLockError::WouldBlock) => Ok(false),
            Err(TryLockError::Error(error)) => Err(error),
        }
    }

    pub fn send_feature(&self, bytes: &mut [u8; REPORT_SIZE + 1]) -> io::Result<()> {
        self.device.send_feature_report(bytes).map_err(usb_error)
    }

    pub fn get_feature(&self, bytes: &mut [u8; REPORT_SIZE + 1]) -> io::Result<usize> {
        self.device.get_feature_report(bytes).map_err(usb_error)
    }

    pub fn write(&mut self, packet: &[u8]) -> io::Result<()> {
        // hidapi reports 0 bytes when the write completes at once, so the count proves nothing.
        self.device.write(packet).map(drop).map_err(usb_error)
    }

    pub fn next_report(&mut self, timeout: Duration) -> io::Result<Option<Report>> {
        let mut report = [0; REPORT_SIZE];
        let n = self
            .device
            .read_timeout(&mut report, timeout.as_millis() as i32)
            .map_err(usb_error)?;
        Ok((n > 0).then_some(report))
    }
}
