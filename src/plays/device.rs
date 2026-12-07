//! Which device this is: every device writes its own play log, named after a random id.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::DeviceConfig;

use super::format::is_device_id;

/// Gives this device an id unless it has a valid one from this host. The host is checked because
/// a config copied to another machine (synced dotfiles, a copied home) would make both write
/// the same log. Returns whether `device` changed.
pub fn ensure(
    device: &mut Option<DeviceConfig>,
    host: &str,
    random: impl FnOnce() -> [u8; 4],
) -> bool {
    let valid = device
        .as_ref()
        .is_some_and(|device| device.host == host && is_device_id(&device.id));
    if valid {
        return false;
    }
    let id = random().iter().map(|byte| format!("{byte:02x}")).collect();
    *device = Some(DeviceConfig {
        id,
        host: host.to_owned(),
    });
    true
}

pub fn hostname() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|name| name.trim().to_owned())
        .unwrap_or_else(|_| "unknown".to_owned())
}

pub fn random_bytes() -> [u8; 4] {
    random_u32().to_be_bytes()
}

pub fn random_u32() -> u32 {
    getrandom::u32().unwrap_or_else(|error| {
        // Ids only need to differ between devices and clips, not to be unpredictable.
        tracing::warn!("no random numbers from the OS ({error}), using the clock");
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.subsec_nanos());
        nanos ^ std::process::id().rotate_left(16)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RANDOM: [u8; 4] = [0x3f, 0x9a, 0x1c, 0x7e];

    #[test]
    fn creates_an_id_when_there_is_none() {
        let mut device = None;
        assert!(ensure(&mut device, "desktop", || RANDOM));
        assert_eq!(
            device,
            Some(DeviceConfig {
                id: "3f9a1c7e".to_owned(),
                host: "desktop".to_owned(),
            })
        );
    }

    #[test]
    fn keeps_the_id_on_the_same_host() {
        let mut device = Some(DeviceConfig {
            id: "00000001".to_owned(),
            host: "desktop".to_owned(),
        });
        let before = device.clone();
        assert!(!ensure(&mut device, "desktop", || RANDOM));
        assert_eq!(device, before);
    }

    #[test]
    fn another_host_gets_a_new_id() {
        let mut device = Some(DeviceConfig {
            id: "00000001".to_owned(),
            host: "desktop".to_owned(),
        });
        assert!(ensure(&mut device, "laptop", || RANDOM));
        let device = device.expect("device");
        assert_eq!(
            (device.id.as_str(), device.host.as_str()),
            ("3f9a1c7e", "laptop")
        );
    }

    #[test]
    fn an_invalid_id_is_replaced() {
        let mut device = Some(DeviceConfig {
            id: "../../etc".to_owned(),
            host: "desktop".to_owned(),
        });
        assert!(ensure(&mut device, "desktop", || RANDOM));
        assert_eq!(device.map(|device| device.id), Some("3f9a1c7e".to_owned()));
    }
}
