#![no_std]

use crate::io::{TemperatureEvents, ZoneLedState};

pub mod io;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Fan,
    Dry,
    Cool,
    Heat,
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
    pub fn handle_event(&mut self, event: io::PanelEvent) -> (io::LedState, io::DisplayState) {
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
