#![no_std]

use esp_hal::gpio::{Input, InputConfig, Level, Pull, Output, OutputConfig};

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
            }
        }
    }
}

pub struct ZoneIO {
    pub buttons: [Input<'static>; 3],
    pub leds: [Output<'static>; 3],
}

impl ZoneIO {
    pub fn init(resources: ZoneResources<'static>) -> Self {
        let btn_config = InputConfig::default().with_pull(Pull::Up);

        ZoneIO {
            buttons: [
                Input::new(resources.btn_zone_1, btn_config),
                Input::new(resources.btn_zone_2, btn_config),
                Input::new(resources.btn_zone_3, btn_config),
            ],
            leds: [
                Output::new(resources.led_zone_1, Level::Low, OutputConfig::default()),
                Output::new(resources.led_zone_2, Level::Low, OutputConfig::default()),
                Output::new(resources.led_zone_3, Level::Low, OutputConfig::default()),
            ]
        }
    }
}

pub struct DialIO {
    // This is apaprenlty wrong for how to handle the encoder
    pub up: Input<'static>,
    pub down: Input<'static>,
    pub push: Input<'static>,
}

impl DialIO {
    pub fn init(resources: DialResources<'static>) -> Self {
        DialIO {
            up: Input::new(resources.clk, InputConfig::default().with_pull(Pull::None)),
            down: Input::new(resources.dt, InputConfig::default().with_pull(Pull::None)),
            push: Input::new(resources.sw, InputConfig::default().with_pull(Pull::Up)),
        }
    }
}

