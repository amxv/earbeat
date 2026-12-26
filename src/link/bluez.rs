//! Linux: a BlueZ L2CAP socket. `bluetoothctl` finds and connects the AirPods.

use std::io;
use std::process::Command;
use std::thread;
use std::time::Duration;

use bluer::l2cap::{SeqPacket, SocketAddr};
use bluer::{Address, AddressType};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::timeout;

use super::{Link, LinkCommand, LinkEvent, Links, Sink};

const CONTROL_PSM: u16 = 0x1001;
const LOOK_AGAIN: Duration = Duration::from_secs(10);

pub struct BluezLinks {
    /// The AirPods to use, instead of the first paired device with "AirPods" in its name.
    pub device: Option<String>,
    pub sink: Sink,
}

struct Bluez(UnboundedSender<LinkCommand>);

impl Link for Bluez {
    fn send(&mut self, command: LinkCommand) {
        let _ = self.0.send(command);
    }
}

impl Links for BluezLinks {
    fn fresh(&mut self, number: u64) -> io::Result<Box<dyn Link>> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let (sender, commands) = unbounded_channel();
        let sink = self.sink.clone();
        let device = self.device.clone();
        thread::spawn(move || {
            let emit = |event| sink(number, event);
            if let Err(error) = runtime.block_on(serve(device, commands, &emit)) {
                emit(LinkEvent::Closed(error.to_string()));
            }
        });
        Ok(Box::new(Bluez(sender)))
    }
}

/// Runs until the link is dropped.
async fn serve(
    device: Option<String>,
    mut commands: UnboundedReceiver<LinkCommand>,
    emit: &dyn Fn(LinkEvent),
) -> io::Result<()> {
    let mut channel: Option<SeqPacket> = None;
    let mut buffer = vec![0; 8192];
    let mut away = false;
    loop {
        let command = match &channel {
            // bluetoothctl announces nothing, so while the AirPods are away, look again now and then.
            None if away => match timeout(LOOK_AGAIN, commands.recv()).await {
                Ok(command) => command,
                Err(_) => {
                    let now = status(device.as_deref())?;
                    away = is_away(&now);
                    if !away {
                        emit(now);
                    }
                    continue;
                }
            },
            None => commands.recv().await,
            Some(open) => tokio::select! {
                command = commands.recv() => command,
                received = open.recv(&mut buffer) => {
                    match received? {
                        0 => {
                            channel = None;
                            emit(LinkEvent::Closed("the AirPods closed the channel".into()));
                        }
                        size => emit(LinkEvent::Received(buffer[..size].to_vec())),
                    }
                    continue;
                }
            },
        };
        match command {
            None => return Ok(()),
            Some(LinkCommand::Status) => {
                let now = status(device.as_deref())?;
                away = is_away(&now);
                emit(now);
            }
            Some(LinkCommand::Connect) => {
                if let Some(address) = address(device.as_deref())? {
                    bluetoothctl(&["connect", &address])?;
                }
                let now = status(device.as_deref())?;
                away = is_away(&now);
                emit(now);
            }
            Some(LinkCommand::Open) => {
                let address: Address = address(device.as_deref())?
                    .and_then(|text| text.parse().ok())
                    .ok_or(io::ErrorKind::NotFound)?;
                let target = SocketAddr::new(address, AddressType::BrEdr, CONTROL_PSM);
                channel = Some(SeqPacket::connect(target).await?);
                emit(LinkEvent::Opened);
            }
            Some(LinkCommand::Send(packet)) => {
                if let Some(open) = &channel {
                    open.send(&packet).await?;
                }
            }
            Some(LinkCommand::Close) => {
                channel = None;
                emit(LinkEvent::Closed("closed".into()));
            }
        }
    }
}

fn is_away(event: &LinkEvent) -> bool {
    matches!(
        event,
        LinkEvent::Device {
            paired: true,
            connected: false
        }
    )
}

fn bluetoothctl(args: &[&str]) -> io::Result<String> {
    let output = Command::new("bluetoothctl")
        .args(args)
        .output()
        .map_err(|error| io::Error::new(error.kind(), "bluetoothctl (BlueZ) is required"))?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn address(device: Option<&str>) -> io::Result<Option<String>> {
    if let Some(device) = device {
        return Ok(Some(device.to_owned()));
    }
    Ok(find_airpods(&bluetoothctl(&["devices", "Paired"])?))
}

fn find_airpods(devices: &str) -> Option<String> {
    devices.lines().find_map(|line| {
        let (address, name) = line.trim().strip_prefix("Device ")?.split_once(' ')?;
        name.contains("AirPods").then(|| address.to_owned())
    })
}

fn status(device: Option<&str>) -> io::Result<LinkEvent> {
    let Some(address) = address(device)? else {
        return Ok(LinkEvent::Device {
            paired: false,
            connected: false,
        });
    };
    let info = bluetoothctl(&["info", &address])?;
    Ok(LinkEvent::Device {
        paired: info.contains("Paired: yes"),
        connected: info.contains("Connected: yes"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_paired_airpods() {
        let devices =
            "Device 11:22:33:44:55:66 Keyboard\nDevice AA:BB:CC:DD:EE:FF Sam's AirPods Pro\n";
        assert_eq!(find_airpods(devices).as_deref(), Some("AA:BB:CC:DD:EE:FF"));
        assert_eq!(find_airpods("Device 11:22:33:44:55:66 Keyboard\n"), None);
    }
}
