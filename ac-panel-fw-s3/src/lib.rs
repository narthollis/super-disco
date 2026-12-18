#![no_std]

use embassy_futures::select::{select_array, select5};
use embassy_time::Timer;
use esp_hal::gpio::{Input, InputConfig, Level, Output, OutputConfig, Pull};

use ac_panel_core::io::{ModeButtonEvents, ModeLedState, ZoneButtonEvents, ZoneLedState};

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

pub struct ModeIO {
    pub buttons: ModeButtons,
    pub leds: ModeLEDs,
}

pub struct ModeButtons {
    pub off: Input<'static>,
    pub fan: Input<'static>,
    pub dry: Input<'static>,
    pub cool: Input<'static>,
    pub heat: Input<'static>,
}

pub struct ModeLEDs {
    pub fan: Output<'static>,
    pub dry: Output<'static>,
    pub cool: Output<'static>,
    pub heat: Output<'static>,
}

impl ModeIO {
    pub fn init(resources: ModeResources<'static>) -> Self {
        let btn_config = InputConfig::default().with_pull(Pull::Up);
        ModeIO {
            buttons: ModeButtons {
                off: Input::new(resources.btn_off, btn_config),
                fan: Input::new(resources.btn_fan, btn_config),
                dry: Input::new(resources.btn_dry, btn_config),
                cool: Input::new(resources.btn_cool, btn_config),
                heat: Input::new(resources.btn_heat, btn_config),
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
        loop {
            let (pin, event) = match select5(
                self.off.wait_for_falling_edge(),
                self.fan.wait_for_falling_edge(),
                self.dry.wait_for_falling_edge(),
                self.cool.wait_for_falling_edge(),
                self.heat.wait_for_falling_edge(),
            )
            .await
            {
                embassy_futures::select::Either5::First(_) => (&self.off, ModeButtonEvents::Off),
                embassy_futures::select::Either5::Second(_) => (&self.fan, ModeButtonEvents::Fan),
                embassy_futures::select::Either5::Third(_) => (&self.dry, ModeButtonEvents::Dry),
                embassy_futures::select::Either5::Fourth(_) => (&self.cool, ModeButtonEvents::Cool),
                embassy_futures::select::Either5::Fifth(_) => (&self.heat, ModeButtonEvents::Heat),
            };

            Timer::after_millis(20).await;
            if pin.is_low() {
                return event;
            }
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

pub struct ZoneButtons([Input<'static>; 3]);
pub struct ZoneLEDs([Output<'static>; 3]);

pub struct ZoneIO {
    pub buttons: ZoneButtons,
    pub leds: ZoneLEDs,
}

impl ZoneIO {
    pub fn init(resources: ZoneResources<'static>) -> Self {
        let btn_config = InputConfig::default().with_pull(Pull::Up);

        ZoneIO {
            buttons: ZoneButtons([
                Input::new(resources.btn_zone_1, btn_config),
                Input::new(resources.btn_zone_2, btn_config),
                Input::new(resources.btn_zone_3, btn_config),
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
        loop {
            let ((), idx) =
                select_array(self.0.each_mut().map(|btn| btn.wait_for_falling_edge())).await;

            Timer::after_millis(20).await;
            if self.0[idx].is_low() {
                return match idx {
                    0 => ZoneButtonEvents::Zone1,
                    1 => ZoneButtonEvents::Zone2,
                    2 => ZoneButtonEvents::Zone3,
                    _ => unreachable!(),
                };
            }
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

pub enum DialDirection {
    Clockwise,
    CounterClockwise,
}

pub struct DialIO {
    clk: Input<'static>,
    dt: Input<'static>,

    pub push: Input<'static>,
}

impl DialIO {
    pub fn init(resources: DialResources<'static>) -> Self {
        DialIO {
            clk: Input::new(resources.clk, InputConfig::default().with_pull(Pull::None)),
            dt: Input::new(resources.dt, InputConfig::default().with_pull(Pull::None)),
            push: Input::new(resources.sw, InputConfig::default().with_pull(Pull::Up)),
        }
    }

    pub async fn wait_for_rotation(&mut self) -> DialDirection {
        loop {
            self.clk.wait_for_falling_edge().await;

            Timer::after_millis(2).await;

            if self.clk.is_low() {
                return match self.dt.is_high() {
                    true => DialDirection::Clockwise,
                    false => DialDirection::CounterClockwise,
                };
            }
        }
    }
}
