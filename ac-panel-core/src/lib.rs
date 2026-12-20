#![no_std]

use embassy_time::{Duration, Instant};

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
    Tick,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LocalTargetTemp {
    recorded: Instant,
    temp: FixedPoint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    SetTemp(FixedPoint),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelState {
    on: bool,

    min_temp: FixedPoint,
    max_temp: FixedPoint,
    observered_temp: FixedPoint,

    target_temp: FixedPoint,
    local_target_temp: Option<LocalTargetTemp>,

    fan: io::FanSpeedState,
    mode: Mode,

    zones: [bool; 3],
}

impl PanelState {
    fn handle_io_event(
        &mut self,
        event: io::PanelEvent,
        now: Instant,
    ) -> (Option<Instant>, Option<Action>) {
        match event {
            io::PanelEvent::ButtonPressed(btn) => match btn {
                io::ButtonEvents::ModeButton(m) => match m {
                    io::ModeButtonEvents::Off => {
                        self.on = false;
                        (None, None)
                    }
                    o => {
                        self.on = true;
                        match o {
                            io::ModeButtonEvents::Fan => self.mode = Mode::Fan,
                            io::ModeButtonEvents::Dry => self.mode = Mode::Dry,
                            io::ModeButtonEvents::Cool => self.mode = Mode::Cool,
                            io::ModeButtonEvents::Heat => self.mode = Mode::Heat,
                            io::ModeButtonEvents::Off => unreachable!(),
                        };
                        (None, None)
                    }
                },
                io::ButtonEvents::ZoneButton(z) => {
                    match z {
                        io::ZoneButtonEvents::Zone1 => self.zones[0] = !self.zones[0],
                        io::ZoneButtonEvents::Zone2 => self.zones[1] = !self.zones[1],
                        io::ZoneButtonEvents::Zone3 => self.zones[2] = !self.zones[2],
                    };
                    (None, None)
                }
                io::ButtonEvents::DialButton => todo!(),
            },
            io::PanelEvent::Temperature(event) => self.handle_temp_event(event, now),
        }
    }

    fn handle_temp_event(
        &mut self,
        event: io::TemperatureEvents,
        now: Instant,
    ) -> (Option<Instant>, Option<Action>) {
        let initial = self
            .local_target_temp
            .map(|x| x.temp)
            .unwrap_or(self.target_temp);

        let change = match event {
            TemperatureEvents::Down => -0.1,
            TemperatureEvents::Up => 0.1,
        };

        let next = (initial + change).clamp(self.min_temp, self.max_temp);

        self.local_target_temp = Some(LocalTargetTemp {
            recorded: now,
            temp: next,
        });

        (Some(now + Duration::from_secs(2)), None)
    }

    fn handle_tick(&mut self, now: Instant) -> (Option<Instant>, Option<Action>) {
        if let Some(temp) = self.local_target_temp {
            if now - temp.recorded >= Duration::from_secs(2) {
                return (None, Some(Action::SetTemp(temp.temp)));
            } else {
                return (Some(temp.recorded + Duration::from_secs(2)), None);
            }
        }

        (None, None)
    }

    fn handle_mqtt_event(
        &mut self,
        event: mqtt::MqttEvent,
        now: Instant,
    ) -> (Option<Instant>, Option<Action>) {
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
            mqtt::MqttEvent::SetTargetTemp(temp) => {
                self.target_temp = temp;
                if let Some(local) = self.local_target_temp
                    && now - local.recorded >= Duration::from_secs(2)
                {
                    self.local_target_temp = None;
                }
            }
            mqtt::MqttEvent::SetCurrentTemp(temp) => self.observered_temp = temp,
            mqtt::MqttEvent::SetMinTemp(temp) => self.min_temp = temp,
            mqtt::MqttEvent::SetMaxTemp(temp) => self.max_temp = temp,
            mqtt::MqttEvent::SetZone1Enabled(enabled) => self.zones[0] = enabled,
            mqtt::MqttEvent::SetZone2Enabled(enabled) => self.zones[1] = enabled,
            mqtt::MqttEvent::SetZone3Enabled(enabled) => self.zones[2] = enabled,
        };

        (None, None)
    }

    pub fn handle_event(&mut self, event: PanelEvent, now: Instant) -> PanelStateResult {
        let (deadline, action) = match event {
            PanelEvent::Io(event) => self.handle_io_event(event, now),
            PanelEvent::Mqtt(mqtt::PanelEvent(event)) => self.handle_mqtt_event(event, now),
            PanelEvent::Tick => self.handle_tick(now),
        };

        PanelStateResult {
            led_state: io::LedState {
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
            display_state: match self.on {
                false => io::DisplayState::Off,
                true => io::DisplayState::On(io::DisplayStateOn {
                    target_temperature: match self.local_target_temp {
                        Some(l) => l.temp,
                        None => self.target_temp,
                    },
                    observed_temperature: self.observered_temp,
                    fan_speed: self.fan,
                }),
            },
            deadline,
            action,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct PanelStateResult {
    pub led_state: io::LedState,
    pub display_state: io::DisplayState,
    pub deadline: Option<Instant>,
    pub action: Option<Action>,
}

impl Default for PanelState {
    fn default() -> Self {
        PanelState {
            on: false,
            target_temp: Default::default(),
            local_target_temp: None,
            observered_temp: Default::default(),
            min_temp: FixedPoint::new(16, 0),
            max_temp: FixedPoint::new(30, 0),
            fan: io::FanSpeedState::Low,
            mode: Mode::Dry,
            zones: [false, false, false],
        }
    }
}
