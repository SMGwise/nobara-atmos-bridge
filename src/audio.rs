use std::io;
use std::process::{Child, Command, ExitStatus};

pub const SINK_NAME: &str = "Atmos_Bridge";
const CHANNELS: &str = "[FL,FR,FC,LFE,RL,RR,SL,SR]";

#[derive(Debug, PartialEq)]
pub struct Device {
    pub name: String,
    pub description: String,
}

pub fn output_devices() -> Result<Vec<Device>, String> {
    let output = Command::new("pactl")
        .args(["list", "sinks"])
        .env("LC_ALL", "C.UTF-8")
        .output()
        .map_err(|e| format!("could not run pactl: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    Ok(parse_sinks(&String::from_utf8_lossy(&output.stdout)))
}

/// Leaves out the bridge itself, which would feed back if used as its own output.
fn parse_sinks(text: &str) -> Vec<Device> {
    let mut devices: Vec<Device> = Vec::new();
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("\tName: ") {
            devices.push(Device {
                name: name.to_owned(),
                description: name.to_owned(),
            });
        } else if let Some(description) = line.strip_prefix("\tDescription: ") {
            if let Some(device) = devices.last_mut() {
                device.description = description.to_owned();
            }
        }
    }
    devices.retain(|d| d.name != SINK_NAME);
    devices
}

/// A running `pw-loopback`; dropping it removes the virtual device.
pub struct Bridge(Child);

impl Bridge {
    pub fn start(output: Option<&str>) -> io::Result<Self> {
        let mut command = Command::new("pw-loopback");
        command
            .arg("--capture-props")
            .arg(format!(
                "{{ node.name={SINK_NAME} node.description=\"Atmos Bridge (7.1 Surround)\" \
                 media.class=Audio/Sink audio.position={CHANNELS} }}"
            ))
            .arg("--playback-props")
            .arg(format!(
                "{{ node.name={SINK_NAME}_output node.passive=true audio.position={CHANNELS} }}"
            ))
            .args(["--channels", "8"]);
        if let Some(name) = output {
            command.args(["--playback", name]);
        }
        command.spawn().map(Self)
    }

    pub fn exited(&mut self) -> Option<ExitStatus> {
        self.0.try_wait().ok().flatten()
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sinks_without_the_bridge() {
        let text = "Sink #1\n\tName: usb_out\n\tDescription: USB Interface\n\t\tName: nested\n\
                    Sink #2\n\tName: Atmos_Bridge\n\tDescription: Atmos Bridge (7.1 Surround)\n";
        assert_eq!(
            parse_sinks(text),
            [Device {
                name: "usb_out".into(),
                description: "USB Interface".into()
            }]
        );
    }
}
