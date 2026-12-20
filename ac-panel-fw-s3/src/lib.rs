#![no_std]

use embassy_futures::select::{select, select_array, select5};
use embassy_time::{Duration, Instant, Timer};
use esp_hal::gpio::{Input, InputConfig, InputPin, Level, Output, OutputConfig, Pull};

use ac_panel_core::io::{
    ModeButtonEvents, ModeLedState, TemperatureEvents, ZoneButtonEvents, ZoneLedState,
};

pub mod display;
pub mod net;

pub mod resources {
    esp_hal::assign_resources! {
        pub Resources<'d> {
            display: DisplayResources<'d> {
                din:  GPIO1,
                clk:  GPIO2,
                cs:   GPIO4,
                dc:   GPIO5,
                rst:  GPIO6,
                busy: GPIO7,
                spi:  SPI2,
            },
            dial: DialResources<'d> {
                sw:  GPIO10,
                dt:  GPIO9,
                clk: GPIO8,
            },
            mode: ModeResources<'d> {
                btn_off:  GPIO11,
                btn_fan:  GPIO12,
                btn_dry:  GPIO13,
                btn_cool: GPIO14,
                btn_heat: GPIO15,

                led_fan:  GPIO38,
                led_dry:  GPIO39,
                led_cool: GPIO40,
                led_heat: GPIO41,
            },
            zones: ZoneResources<'d> {
                btn_zone_1: GPIO18,
                btn_zone_2: GPIO17,
                btn_zone_3: GPIO16,

                led_zone_1: GPIO21,
                led_zone_2: GPIO42,
                led_zone_3: GPIO47,
            }
        }
    }
}
use resources::*;

const DEBOUNCE_DURATION: Duration = Duration::from_millis(20);
pub struct Button<'a> {
    input: Input<'a>,
    debounce_deadline: Option<Instant>,
}

impl<'a> Button<'a> {
    pub fn new<P: InputPin + 'a>(pin: P) -> Self {
        Self {
            input: Input::new(pin, InputConfig::default().with_pull(Pull::Up)),
            debounce_deadline: None,
        }
    }

    pub async fn wait_next(&mut self) {
        loop {
            if let Some(deadline) = self.debounce_deadline {
                Timer::at(deadline).await;
                self.debounce_deadline = None;

                if self.input.is_low() {
                    return;
                }
            }

            self.input.wait_for_falling_edge().await;
            self.debounce_deadline = Some(Instant::now() + DEBOUNCE_DURATION);
        }
    }
}

pub struct Dial<'a> {
    clk: Input<'a>,
    dt: Input<'a>,
    last_state: u8,
    accum: i8,
}

pub enum DialDirection {
    Clockwise,
    CounterClockwise,
}

#[inline]
const fn pack_bools(a: bool, b: bool) -> u8 {
    ((a as u8) << 1) | (b as u8)
}

impl<'a> Dial<'a> {
    pub fn new<C: InputPin + 'a, D: InputPin + 'a>(clk_pin: C, dt_pin: D) -> Self {
        let clk = Input::new(clk_pin, InputConfig::default().with_pull(Pull::Up));
        let dt = Input::new(dt_pin, InputConfig::default().with_pull(Pull::Up));

        // Pack state into single u8, so we have {clk}{dt}
        let last_state = pack_bools(clk.is_high(), dt.is_high());

        Self {
            clk,
            dt,
            last_state,
            accum: 0,
        }
    }

    pub async fn wait_next(&mut self) -> DialDirection {
        // Quadrature transition table: index = (prev << 2) | cur
        // +1 = Clockwise, -1 = Counter Clockwise, 0 = invalid/debounce
        #[rustfmt::skip]
        const TRANSITIONS: [i8; 16] = [
            0, -1, 1, 0,
            1, 0, 0, -1,
            -1, 0, 0, 1,
            0, 1, -1, 0,
        ];

        loop {
            select(self.clk.wait_for_any_edge(), self.dt.wait_for_any_edge()).await;

            let curr = pack_bools(self.clk.is_high(), self.dt.is_high());
            let idx = ((self.last_state << 2) | curr) as usize;
            self.last_state = curr;

            self.accum += TRANSITIONS[idx];

            if self.accum >= 4 {
                self.accum = 0;

                return DialDirection::Clockwise;
            } else if self.accum <= -4 {
                self.accum = 0;

                return DialDirection::CounterClockwise;
            } else if curr == 0b00 {
                // Reset when we hit an invalid point (ie. missed a stop)
                self.accum = 0;
            }
        }
    }
}

pub struct ModeIO {
    pub buttons: ModeButtons,
    pub leds: ModeLEDs,
}

pub struct ModeButtons {
    off: Button<'static>,
    fan: Button<'static>,
    dry: Button<'static>,
    cool: Button<'static>,
    heat: Button<'static>,
}

pub struct ModeLEDs {
    fan: Output<'static>,
    dry: Output<'static>,
    cool: Output<'static>,
    heat: Output<'static>,
}

impl ModeIO {
    pub fn init(resources: ModeResources<'static>) -> Self {
        ModeIO {
            buttons: ModeButtons {
                off: Button::new(resources.btn_off),
                fan: Button::new(resources.btn_fan),
                dry: Button::new(resources.btn_dry),
                cool: Button::new(resources.btn_cool),
                heat: Button::new(resources.btn_heat),
            },
            leds: ModeLEDs {
                fan: Output::new(resources.led_fan, Level::Low, OutputConfig::default()),
                dry: Output::new(resources.led_dry, Level::Low, OutputConfig::default()),
                cool: Output::new(resources.led_cool, Level::Low, OutputConfig::default()),
                heat: Output::new(resources.led_heat, Level::Low, OutputConfig::default()),
            },
        }
    }
}

impl ModeButtons {
    pub async fn next_event(&mut self) -> ModeButtonEvents {
        match select5(
            self.off.wait_next(),
            self.fan.wait_next(),
            self.dry.wait_next(),
            self.cool.wait_next(),
            self.heat.wait_next(),
        )
        .await
        {
            embassy_futures::select::Either5::First(_) => ModeButtonEvents::Off,
            embassy_futures::select::Either5::Second(_) => ModeButtonEvents::Fan,
            embassy_futures::select::Either5::Third(_) => ModeButtonEvents::Dry,
            embassy_futures::select::Either5::Fourth(_) => ModeButtonEvents::Cool,
            embassy_futures::select::Either5::Fifth(_) => ModeButtonEvents::Heat,
        }
    }
}

impl ModeLEDs {
    pub fn react(&mut self, state: ModeLedState) {
        let (fan, dry, cool, heat) = match state {
            ModeLedState::Off => (Level::Low, Level::Low, Level::Low, Level::Low),
            ModeLedState::Fan => (Level::High, Level::Low, Level::Low, Level::Low),
            ModeLedState::Dry => (Level::Low, Level::High, Level::Low, Level::Low),
            ModeLedState::Cool => (Level::Low, Level::Low, Level::High, Level::Low),
            ModeLedState::Heat => (Level::Low, Level::Low, Level::Low, Level::High),
        };

        self.fan.set_level(fan);
        self.dry.set_level(dry);
        self.cool.set_level(cool);
        self.heat.set_level(heat);
    }
}

pub struct ZoneButtons([Button<'static>; 3]);
pub struct ZoneLEDs([Output<'static>; 3]);

pub struct ZoneIO {
    pub buttons: ZoneButtons,
    pub leds: ZoneLEDs,
}

impl ZoneIO {
    pub fn init(resources: ZoneResources<'static>) -> Self {
        ZoneIO {
            buttons: ZoneButtons([
                Button::new(resources.btn_zone_1),
                Button::new(resources.btn_zone_2),
                Button::new(resources.btn_zone_3),
            ]),
            leds: ZoneLEDs([
                Output::new(resources.led_zone_1, Level::Low, OutputConfig::default()),
                Output::new(resources.led_zone_2, Level::Low, OutputConfig::default()),
                Output::new(resources.led_zone_3, Level::Low, OutputConfig::default()),
            ]),
        }
    }
}

impl ZoneButtons {
    pub async fn next_event(&mut self) -> ZoneButtonEvents {
        let (_, idx) = select_array(self.0.each_mut().map(|btn| btn.wait_next())).await;

        match idx {
            0 => ZoneButtonEvents::Zone1,
            1 => ZoneButtonEvents::Zone2,
            2 => ZoneButtonEvents::Zone3,
            _ => unreachable!(),
        }
    }
}

impl ZoneLEDs {
    pub fn react(&mut self, state: ZoneLedState) {
        for (led, &on) in self.0.iter_mut().zip(state.0.iter()) {
            led.set_level(on.into());
        }
    }
}

pub struct DialIO {
    dial: Dial<'static>,
    // push: Button<'static>,
}

impl DialIO {
    pub fn init(resources: DialResources<'static>) -> Self {
        DialIO {
            dial: Dial::new(resources.clk, resources.dt),
            // push: Button::new(resources.sw),
        }
    }

    pub async fn next_event(&mut self) -> TemperatureEvents {
        match self.dial.wait_next().await {
            DialDirection::Clockwise => TemperatureEvents::Up,
            DialDirection::CounterClockwise => TemperatureEvents::Down,
        }
    }
}
