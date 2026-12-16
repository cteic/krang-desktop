//! Which devices there are, and starting one that exists.

use std::collections::BTreeMap;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::Stdio;

use serde::Deserialize;

use super::tools::{self, Tools};
use super::{Device, Platform, Power};

#[derive(Deserialize)]
struct Listed {
    devices: BTreeMap<String, Vec<Simulator>>,
}

#[derive(Deserialize)]
struct Simulator {
    udid: String,
    name: String,
    state: String,
}

/// The iPhones and iPads in `simctl list devices available --json`.
pub fn simulators(json: &str) -> Result<Vec<Device>, String> {
    let listed: Listed = serde_json::from_str(json)
        .map_err(|_| String::from("simctl sent a list this cannot read"))?;
    let mut found = Vec::new();
    for (runtime, simulators) in listed.devices {
        // com.apple.CoreSimulator.SimRuntime.iOS-26-5
        let Some((_, version)) = runtime.rsplit_once(".iOS-") else {
            continue;
        };
        let system = format!("iOS {}", version.replace('-', "."));
        found.extend(simulators.into_iter().map(|simulator| Device {
            platform: Platform::Ios,
            id: simulator.udid,
            name: simulator.name,
            system: system.clone(),
            power: match simulator.state.as_str() {
                "Booted" => Power::On,
                "Booting" => Power::Starting,
                _ => Power::Off,
            },
        }));
    }
    Ok(found)
}

/// The emulators in `adb devices`, with whether each answers. A phone on a
/// cable is left out: this pane is for devices that are not real.
pub fn serials(listed: &str) -> Vec<(String, bool)> {
    listed
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let serial = words.next().filter(|word| word.starts_with("emulator-"))?;
            Some((serial.to_string(), words.next() == Some("device")))
        })
        .collect()
}

/// The names `emulator -list-avds` prints, without its log lines.
pub fn virtual_devices(listed: &str) -> Vec<String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    listed
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && line.chars().all(plain))
        .map(String::from)
        .collect()
}

async fn emulators(tools: &Tools) -> Result<Vec<Device>, String> {
    let Some(adb) = &tools.adb else {
        return Ok(Vec::new());
    };
    let mut found = Vec::new();
    for (serial, answers) in serials(&tools::ask(adb, &["devices"]).await?) {
        // Two read-only questions: the virtual device's name, and Android's
        // version.
        let facts = "getprop ro.boot.qemu.avd_name; getprop ro.build.version.release";
        let said = match answers {
            true => tools::ask(adb, &["-s", &serial, "shell", facts]).await,
            false => Ok(String::new()),
        }
        .unwrap_or_default();
        let mut lines = said.lines().map(str::trim);
        let name = lines.next().filter(|name| !name.is_empty());
        let version = lines.next().filter(|version| !version.is_empty());
        found.push(Device {
            platform: Platform::Android,
            name: name.unwrap_or(&serial).to_string(),
            system: version.map_or_else(String::new, |version| format!("Android {version}")),
            id: serial,
            power: if answers { Power::On } else { Power::Starting },
        });
    }
    if let Some(emulator) = &tools.emulator {
        let listed = tools::ask(emulator, &["-list-avds"]).await?;
        for name in virtual_devices(&listed) {
            if found.iter().all(|device| device.name != name) {
                found.push(Device {
                    platform: Platform::Android,
                    id: name.clone(),
                    name,
                    system: String::from("Android"),
                    power: Power::Off,
                });
            }
        }
    }
    Ok(found)
}

/// Every device, the ones that run first, and why a list could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub devices: Vec<Device>,
    pub problems: Vec<String>,
}

pub async fn list(tools: &Tools) -> Found {
    let ios = async {
        match &tools.xcrun {
            Some(xcrun) => {
                let args = ["simctl", "list", "devices", "available", "--json"];
                simulators(&tools::ask(xcrun, &args).await?)
            }
            None => Ok(Vec::new()),
        }
    };
    let mut found = Found::default();
    for read in [ios.await, emulators(tools).await] {
        match read {
            Ok(devices) => found.devices.extend(devices),
            Err(problem) => found.problems.push(problem),
        }
    }
    found
        .devices
        .sort_by_key(|device| device.power != Power::On);
    found
}

/// Starts a device that exists and is off. The person asked for it: the
/// app never starts one itself. It goes on running when the app quits.
pub async fn start(tools: &Tools, device: &Device) -> Result<(), String> {
    match device.platform {
        Platform::Ios => {
            let xcrun = tools.xcrun.as_ref().ok_or("Xcode was not found")?;
            tools::ask(xcrun, &["simctl", "boot", &device.id]).await?;
        }
        Platform::Android => {
            let emulator = tools.emulator.as_ref().ok_or("No Android emulator")?;
            // In a group of its own, so a signal to the app does not end it.
            std::process::Command::new(emulator)
                .args(["-avd", &device.id])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .process_group(0)
                .spawn()
                .map_err(|error| format!("The emulator did not start: {error}"))?;
        }
    }
    Ok(())
}

/// The app that shows a running simulator in a window of its own. Xcode 27
/// has Device Hub where older ones have Simulator.
pub fn window_app(tools: &Tools) -> Option<PathBuf> {
    let developer = tools.developer.as_ref()?;
    [
        developer.join("Applications/Simulator.app"),
        developer.parent()?.join("Applications/DeviceHub.app"),
    ]
    .into_iter()
    .find(|app| app.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIMCTL: &str = r#"{"devices":{
        "com.apple.CoreSimulator.SimRuntime.watchOS-11-0":[{"udid":"W","name":"Watch","state":"Booted"}],
        "com.apple.CoreSimulator.SimRuntime.iOS-18-5":[{"udid":"A","name":"iPhone 16","state":"Shutdown","isAvailable":true}],
        "com.apple.CoreSimulator.SimRuntime.iOS-26-5":[{"udid":"B","name":"iPhone 17","state":"Booted"}]}}"#;

    #[test]
    fn simulators_are_phones_with_their_system_and_power() {
        let found = simulators(SIMCTL).unwrap_or_default();
        let told: Vec<(&str, &str, Power)> = found
            .iter()
            .map(|device| (device.id.as_str(), device.system.as_str(), device.power))
            .collect();
        assert_eq!(
            told,
            [("A", "iOS 18.5", Power::Off), ("B", "iOS 26.5", Power::On)]
        );
        assert!(simulators("Install Started").is_err());
    }

    #[test]
    fn a_phone_on_a_cable_is_not_an_emulator() {
        let listed = "List of devices attached\nemulator-5554\tdevice\n0A1B2C\tdevice\nemulator-5556\toffline\n";
        assert_eq!(
            serials(listed),
            [
                (String::from("emulator-5554"), true),
                (String::from("emulator-5556"), false)
            ]
        );
        let names = "INFO    | Storing crashdata in: /tmp/x\nDemo_Phone\n\n";
        assert_eq!(virtual_devices(names), ["Demo_Phone"]);
    }

    #[tokio::test]
    async fn the_stand_ins_list_one_of_each_running_and_the_rest_off() {
        let script = |name: &str| {
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            Some(root.join("scripts").join(name))
        };
        let tools = Tools {
            xcrun: script("fake-xcrun"),
            developer: None,
            adb: script("fake-adb"),
            emulator: script("fake-emulator"),
        };
        let found = list(&tools).await;
        assert!(found.problems.is_empty(), "{:?}", found.problems);
        let told: Vec<(&str, Power)> = found
            .devices
            .iter()
            .map(|device| (device.name.as_str(), device.power))
            .collect();
        assert_eq!(
            told,
            [
                ("iPhone 17", Power::On),
                ("Demo_Phone", Power::On),
                ("iPhone 16 Pro", Power::Off),
                ("iPad Air 11-inch", Power::Off),
                ("Demo_Tablet", Power::Off),
            ]
        );
        for device in found.devices.iter().rev().take(2) {
            assert_eq!(start(&tools, device).await, Ok(()));
        }
    }
}
