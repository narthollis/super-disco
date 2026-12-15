#![no_std]

use crate::{
    fixed_point::FixedPoint,
    io::{TemperatureEvents, ZoneLedState},
};

pub mod fixed_point;
pub mod io;
pub mod mqtt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Fan,
    Dry,
    Cool,
    Heat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelEvent {
    Io(io::PanelEvent),
    Mqtt(mqtt::PanelEvent),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelState {
    on: bool,

    min_temp: FixedPoint,
    max_temp: FixedPoint,
    target_temp: FixedPoint,
    obs_temp: FixedPoint,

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

    fn handle_mqtt_event(&mut self, event: mqtt::MqttEvent) {
        match event {
            mqtt::MqttEvent::SetMode(None) => self.on = false,
            mqtt::MqttEvent::SetMode(Some(mode)) => {
                self.on = true;
                match mode {
                    Mode::Fan => self.mode = Mode::Fan,
                    Mode::Dry => self.mode = Mode::Dry,
                    Mode::Cool => self.mode = Mode::Cool,
                    Mode::Heat => self.mode = Mode::Heat,
                };
            }
            mqtt::MqttEvent::SetFanMode(fan) => self.fan = fan,
            mqtt::MqttEvent::SetTargetTemp(temp) => self.target_temp = temp,
            mqtt::MqttEvent::SetCurrentTemp(temp) => self.obs_temp = temp,
            mqtt::MqttEvent::SetMinTemp(temp) => self.min_temp = temp,
            mqtt::MqttEvent::SetMaxTemp(temp) => self.max_temp = temp,
            mqtt::MqttEvent::SetZone1Enabled(enabled) => self.zones[0] = enabled,
            mqtt::MqttEvent::SetZone2Enabled(enabled) => self.zones[1] = enabled,
            mqtt::MqttEvent::SetZone3Enabled(enabled) => self.zones[2] = enabled,
        }
    }

    pub fn handle_event(&mut self, event: PanelEvent) -> (io::LedState, io::DisplayState) {
        match event {
            PanelEvent::Io(event) => self.handle_io_event(event),
            PanelEvent::Mqtt(mqtt::PanelEvent(event)) => self.handle_mqtt_event(event),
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
            target_temp: Default::default(),
            obs_temp: Default::default(),
            min_temp: Default::default(),
            max_temp: Default::default(),
            fan: io::FanSpeedState::Low,
            mode: Mode::Dry,
            zones: [false, false, false],
        }
    }
}
