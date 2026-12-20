use embedded_graphics::prelude::*;
use embedded_hal_bus::spi::{ExclusiveDevice, NoDelay};
use epd_waveshare::{epd2in9::Display2in9, epd2in9_v2::*, prelude::*};
use esp_hal::{
    Blocking,
    delay::Delay,
    gpio::{Input, InputConfig, Level, Output, OutputConfig, Pull},
    spi::master::{Config as SpiConfig, Spi},
    time::Rate,
};
use u8g2_fonts::{
    FontRenderer,
    fonts::{u8g2_font_fub42_tf, u8g2_font_fur20_tf},
    types::{FontColor, VerticalPosition},
};

use ac_panel_core::{fixed_point::FixedPoint, io::DisplayState};

use crate::resources::DisplayResources;

const TEXT_SM: u8g2_fonts::FontRenderer<&[u8]> = FontRenderer::new::<u8g2_font_fur20_tf>();
const TEXT_LG: u8g2_fonts::FontRenderer<&[u8]> = FontRenderer::new::<u8g2_font_fub42_tf>();

const MAX_PARTIALS: u8 = 10;

struct AlwaysReadyPin;
impl embedded_hal::digital::ErrorType for AlwaysReadyPin {
    type Error = core::convert::Infallible;
}
impl embedded_hal::digital::InputPin for AlwaysReadyPin {
    fn is_high(&mut self) -> Result<bool, Self::Error> {
        Ok(false)
    }

    fn is_low(&mut self) -> Result<bool, Self::Error> {
        Ok(true)
    }
}

pub struct DisplayIO {
    prev_state: DisplayState,
    partial_count: u8,

    busy: Input<'static>,
    spi: ExclusiveDevice<Spi<'static, Blocking>, Output<'static>, NoDelay>,
    epd: Epd2in9<
        ExclusiveDevice<Spi<'static, Blocking>, Output<'static>, NoDelay>,
        AlwaysReadyPin,
        Output<'static>,
        Output<'static>,
        Delay,
    >,
    display: Display2in9,
    delay: Delay,
}

impl DisplayIO {
    pub async fn init(resources: DisplayResources<'static>) -> Self {
        let spi_bus = Spi::new(
            resources.spi,
            SpiConfig::default().with_frequency(Rate::from_mhz(15)),
        )
        .expect("Failed to initilise SPI")
        .with_sck(resources.clk)
        .with_mosi(resources.din);

        let cs = Output::new(resources.cs, Level::High, OutputConfig::default());
        let dc = Output::new(resources.dc, Level::Low, OutputConfig::default());
        let rst = Output::new(resources.rst, Level::High, OutputConfig::default());

        let mut busy = Input::new(resources.busy, InputConfig::default().with_pull(Pull::None));

        let mut delay = Delay::new();

        let mut spi = ExclusiveDevice::new_no_delay(spi_bus, cs)
            .expect("Failed to setup Exclusive SPI Device");

        let epd = Epd2in9::new(&mut spi, AlwaysReadyPin, dc, rst, &mut delay, None)
            .expect("Failed to setup Epd2in9");
        busy.wait_for_low().await;

        let mut display = Display2in9::default();
        display.set_rotation(DisplayRotation::Rotate90);
        display
            .clear(DEFAULT_BACKGROUND_COLOR)
            .expect("Failed to clear");

        Self {
            prev_state: DisplayState::Off,
            partial_count: 0,

            busy,
            delay,
            spi,
            epd,
            display,
        }
    }

    pub async fn update(
        &mut self,
        next: DisplayState,
    ) -> Result<
        bool,
        embedded_hal_bus::spi::DeviceError<esp_hal::spi::Error, core::convert::Infallible>,
    > {
        if next == self.prev_state {
            return Ok(self.partial_count == 0);
        }

        let needs_full = self.partial_count >= MAX_PARTIALS
            || matches!(
                (self.prev_state, next),
                (DisplayState::Off, DisplayState::On(_)) | (DisplayState::On(_), DisplayState::Off)
            );

        self.display.clear(DEFAULT_BACKGROUND_COLOR);
        self.draw_state(next);

        if needs_full {
            log::info!("full refresh");
            self.epd
                .update_frame(&mut self.spi, self.display.buffer(), &mut self.delay)?;
            self.epd.display_frame(&mut self.spi, &mut self.delay)?;
            self.partial_count = 0;
        } else {
            log::info!("partial refresh");
            self.epd
                .update_new_frame(&mut self.spi, self.display.buffer(), &mut self.delay)?;
            self.epd.display_new_frame(&mut self.spi, &mut self.delay)?;
            self.partial_count += 1;
        }

        self.busy.wait_for_low().await;
        self.epd
            .update_old_frame(&mut self.spi, self.display.buffer(), &mut self.delay)?;

        self.prev_state = next;

        Ok(needs_full)
    }

    pub async fn refresh(
        &mut self,
    ) -> Result<
        (),
        embedded_hal_bus::spi::DeviceError<esp_hal::spi::Error, core::convert::Infallible>,
    > {
        log::info!("full refresh");
        self.epd
            .update_frame(&mut self.spi, self.display.buffer(), &mut self.delay)?;
        self.epd.display_frame(&mut self.spi, &mut self.delay)?;

        self.busy.wait_for_low().await;
        self.epd
            .update_old_frame(&mut self.spi, self.display.buffer(), &mut self.delay)?;

        self.partial_count = 0;

        Ok(())
    }

    fn draw_state(&mut self, next: DisplayState) {
        if let DisplayState::On(next) = next {
            self.draw_temp("Target", next.target_temperature, Point::new(10, 20));
            self.draw_temp("Current", next.observed_temperature, Point::new(150, 20));
        } else {
            let _ = self.epd.clear_frame(&mut self.spi, &mut self.delay);
            self.display.clear(DEFAULT_BACKGROUND_COLOR);
        }
    }

    fn draw_temp(&mut self, label: &str, temp: FixedPoint, position: Point) {
        TEXT_SM
            .render(
                label,
                position,
                VerticalPosition::Baseline,
                FontColor::Transparent(Color::Black),
                &mut self.display,
            )
            .unwrap();
        let r = TEXT_LG
            .render(
                format_args!("{:.1}", temp),
                position + Point::new(0, 50),
                VerticalPosition::Baseline,
                FontColor::Transparent(Color::Black),
                &mut self.display,
            )
            .unwrap();
        TEXT_SM
            .render(
                "°C",
                position + r.advance + Point::new(-5, 30),
                VerticalPosition::Baseline,
                FontColor::Transparent(Color::Black),
                &mut self.display,
            )
            .unwrap();
    }
}
