#![no_std]
#![no_main]
#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]
#![deny(clippy::large_stack_frames)]

use ac_panel_core::{
    PanelEvent, PanelState, PanelStateResult,
    io::{ButtonEvents, DisplayState, LedState, PanelEvent as PanelEventIO},
    mqtt::MqttSubscription,
};
use embassy_futures::select::{Either, Either3, select, select3};
use embassy_time::{Duration, Timer};
use esp_hal::{clock::CpuClock, timer::timg::TimerGroup};

use log::{error, info};

use embassy_executor::Spawner;
use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel, signal::Signal,
};

use ac_panel_fw_s3::{
    DialIO, ModeButtons, ModeIO, ModeLEDs, ZoneButtons, ZoneIO, ZoneLEDs, display::DisplayIO, net,
    resources::*, split_resources,
};

#[panic_handler]
fn panic(panic_info: &core::panic::PanicInfo) -> ! {
    error!("{}", panic_info);
    loop {}
}

extern crate alloc;
// This creates a default app-descriptor required by the esp-idf bootloader.
// For more information see: <https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/app_image_format.html#application-description>
esp_bootloader_esp_idf::esp_app_desc!();

static EVENTS: Channel<CriticalSectionRawMutex, PanelEvent, 8> = Channel::new();
static LED_STATE: Signal<CriticalSectionRawMutex, LedState> = Signal::new();
static DISPLAY_STATE: Signal<CriticalSectionRawMutex, DisplayState> = Signal::new();

#[allow(
    clippy::large_stack_frames,
    reason = "it's not unusual to allocate larger buffers etc. in main"
)]
#[esp_rtos::main]
async fn main(spawner: Spawner) -> ! {
    // generator version: 2.0.0
    // generator parameters: -o esp32s3 -o unstable-hal -o alloc -o embassy -o wifi -o probe-rs -o neovim-rustaceanvim

    esp_println::logger::init_logger_from_env();

    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::max());
    let peripherals = esp_hal::init(config);

    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 73744);

    let resources = split_resources!(peripherals);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, peripherals.FROM_CPU_INTR0);

    info!("Embassy initialized!");

    let net = net::Net::connect(peripherals.WIFI, "ac-panel-s3", spawner).await;

    let mut state = PanelState::default();

    let mode = ModeIO::init(resources.mode);
    let zones = ZoneIO::init(resources.zones);
    let dial = DialIO::init(resources.dial);
    let display = DisplayIO::init(resources.display).await;

    spawner.spawn(input_task(mode.buttons, zones.buttons, dial).unwrap());
    spawner.spawn(led_task(mode.leds, zones.leds).unwrap());
    spawner.spawn(display_task(display).unwrap());

    let mut sub = MqttSubscription::subscribe(&net.mqtt).await.unwrap();

    let mut deadline: Option<embassy_time::Instant> = None;

    loop {
        let deadline_future = async {
            match deadline {
                Some(at) => embassy_time::Timer::at(at).await,
                None => core::future::pending::<()>().await,
            }
        };

        let event = match select3(deadline_future, EVENTS.receive(), sub.next_event()).await {
            Either3::First(_) => PanelEvent::Tick,
            Either3::Second(e) => e,
            Either3::Third(e) => e,
        };

        let PanelStateResult {
            led_state,
            display_state,
            deadline: next_deadline,
            action,
        } = state.handle_event(event, embassy_time::Instant::now());

        log::info!("TRACE main loop");

        deadline = next_deadline;

        LED_STATE.signal(led_state);
        DISPLAY_STATE.signal(display_state);

        if let Some(a) = action {
            log::info!("Action: {:?}", a);
            ac_panel_core::mqtt::publish(&net.mqtt, a).await;
        }
    }

    // for inspiration have a look at the examples at https://github.com/esp-rs/esp-hal/tree/esp-hal-v1.2.2/examples
}

#[embassy_executor::task]
async fn input_task(mut mode: ModeButtons, mut zone: ZoneButtons, mut dial: DialIO) {
    loop {
        let event = match select3(mode.next_event(), zone.next_event(), dial.next_event()).await {
            Either3::First(e) => {
                PanelEvent::Io(PanelEventIO::ButtonPressed(ButtonEvents::ModeButton(e)))
            }
            Either3::Second(e) => {
                PanelEvent::Io(PanelEventIO::ButtonPressed(ButtonEvents::ZoneButton(e)))
            }
            Either3::Third(e) => PanelEvent::Io(PanelEventIO::Temperature(e)),
        };

        EVENTS.send(event).await;
    }
}

#[embassy_executor::task]
async fn led_task(mut mode_leds: ModeLEDs, mut zones_leds: ZoneLEDs) {
    loop {
        let state = LED_STATE.wait().await;
        mode_leds.react(state.mode);
        zones_leds.react(state.zones);
    }
}

#[embassy_executor::task]
async fn display_task(mut io: DisplayIO) {
    let mut needs_full = false;

    loop {
        let full_wait = async {
            match needs_full {
                true => Timer::after(Duration::from_secs(10)).await,
                false => core::future::pending::<()>().await,
            }
        };

        match select(DISPLAY_STATE.wait(), full_wait).await {
            Either::First(state) => {
                match io.update(state).await {
                    Err(e) => log::warn!("display update failed: {:?}", e),
                    Ok(did_full) => needs_full = !did_full,
                };
            }
            Either::Second(_) => match io.refresh().await {
                Err(e) => log::warn!("display refresh failed: {:?}", e),
                Ok(_) => needs_full = false,
            },
        }
    }
}
