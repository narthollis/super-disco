use crate::fixed_point::FixedPoint;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelEvent {
    ButtonPressed(ButtonEvents),
    Temperature(TemperatureEvents),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonEvents {
    ModeButton(ModeButtonEvents),
    ZoneButton(ZoneButtonEvents),
    DialButton,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeButtonEvents {
    Off,
    Fan,
    Dry,
    Cool,
    Heat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneButtonEvents {
    Zone1,
    Zone2,
    Zone3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemperatureEvents {
    Down,
    Up,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LedState {
    pub mode: ModeLedState,
    pub zones: ZoneLedState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneLedState(pub [bool; 3]);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeLedState {
    Off,
    Fan,
    Dry,
    Cool,
    Heat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayState {
    On(DisplayStateOn),
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayStateOn {
    pub target_temperature: FixedPoint,
    pub observed_temperature: FixedPoint,
    pub fan_speed: FanSpeedState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FanSpeedState {
    Low,
    Medium,
    High,
    Auto,
}
