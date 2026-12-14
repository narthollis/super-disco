#![no_std]

use embassy_sync::channel::DynamicSender;

use crate::io::{TemperatureEvents, ZoneLedState};

pub mod io;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Fan,
    Dry,
    Cool,
    Heat,
}

pub enum PanelEvent {
    Io(io::PanelEvent),
    Mqtt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelState {
    on: bool,
    target_temp: u8,
    obs_temp: u8,
    fan: io::FanSpeedState,
    mode: Mode,
    zones: [bool; 3],
}

impl PanelState {
    fn handle_io_event(&mut self, event: io::PanelEvent) {
        match event {
            io::PanelEvent::ButtonPressed(btn) => match btn {
                io::ButtonEvents::ModeButton(m) => match m {
                    io::ModeButtonEvents::Off => self.on = false,
                    o => {
                        self.on = true;
                        match o {
                            io::ModeButtonEvents::Fan => self.mode = Mode::Fan,
                            io::ModeButtonEvents::Dry => self.mode = Mode::Dry,
                            io::ModeButtonEvents::Cool => self.mode = Mode::Cool,
                            io::ModeButtonEvents::Heat => self.mode = Mode::Heat,
                            io::ModeButtonEvents::Off => unreachable!(),
                        }
                    }
                },
                io::ButtonEvents::ZoneButton(z) => match z {
                    io::ZoneButtonEvents::Zone1 => self.zones[0] = !self.zones[0],
                    io::ZoneButtonEvents::Zone2 => self.zones[1] = !self.zones[1],
                    io::ZoneButtonEvents::Zone3 => self.zones[2] = !self.zones[2],
                },
                io::ButtonEvents::DialButton => todo!(),
            },
            io::PanelEvent::Temperature(tmp) => match tmp {
                TemperatureEvents::Up => self.target_temp += 1,
                TemperatureEvents::Down => self.target_temp -= 1,
            },
        }
    }

    pub fn handle_event(&mut self, event: PanelEvent) -> (io::LedState, io::DisplayState) {
        match event {
            PanelEvent::Io(event) => self.handle_io_event(event),
            PanelEvent::Mqtt => (),
        };

        (
            io::LedState {
                zones: ZoneLedState(self.zones),
                mode: {
                    match self.on {
                        false => io::ModeLedState::Off,
                        true => match self.mode {
                            Mode::Fan => io::ModeLedState::Fan,
                            Mode::Dry => io::ModeLedState::Dry,
                            Mode::Cool => io::ModeLedState::Cool,
                            Mode::Heat => io::ModeLedState::Heat,
                        },
                    }
                },
            },
            io::DisplayState::Off,
        )
    }
}

impl Default for PanelState {
    fn default() -> Self {
        PanelState {
            on: false,
            target_temp: 0,
            obs_temp: 0,
            fan: io::FanSpeedState::Low,
            mode: Mode::Dry,
            zones: [false, false, false],
        }
    }
}

pub async fn mqtt_subscription(
    mqtt: mqttrust::MqttClient<'static, embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex>,
    events_tx: DynamicSender<'static, PanelEvent>,
) -> Result<(), mqttrust::Error> {
    let mut sub = mqtt
        .subscribe::<8>(
            mqttrust::Subscribe::builder()
                .topics(&[mqttrust::SubscribeTopic::builder()
                    .topic_path("ha_dev/#")
                    .build()])
                .build(),
        )
        .await?;

    loop {
        if let Some(msg) = sub.next_message().await {
            if let Ok(payload) = core::str::from_utf8(msg.payload()) {
                log::info!("{}: {}", msg.topic_name(), payload);
            }
        }
    }
}
