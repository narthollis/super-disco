#![no_std]
#![no_main]
#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]
#![deny(clippy::large_stack_frames)]

use ac_panel_core::{
    PanelEvent, PanelState,
    io::{ButtonEvents, LedState, PanelEvent as PanelEventIO},
    mqtt::subscription as mqtt_subscription,
};
use esp_hal::{clock::CpuClock, timer::timg::TimerGroup};

use log::{error, info};

use embassy_executor::Spawner;
use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel, signal::Signal,
};

use ac_panel_fw_s3::{
    DialIO, ModeButtons, ModeIO, ModeLEDs, ZoneButtons, ZoneIO, ZoneLEDs, net, resources::*,
    split_resources,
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
    let _dial = DialIO::init(resources.dial);

    spawner.spawn(mode_task(mode.buttons).unwrap());
    spawner.spawn(zones_task(zones.buttons).unwrap());
    spawner.spawn(led_task(mode.leds, zones.leds).unwrap());
    spawner.spawn(mqtt_sub_task(net.mqtt).unwrap());

    loop {
        let event = EVENTS.receive().await;
        let (led_state, _display_state) = state.handle_event(event);
        LED_STATE.signal(led_state);
    }

    // for inspiration have a look at the examples at https://github.com/esp-rs/esp-hal/tree/esp-hal-v1.2.2/examples
}

#[embassy_executor::task]
async fn mode_task(mut mode_btns: ModeButtons) {
    loop {
        let event = mode_btns.next_event().await;
        EVENTS
            .send(PanelEvent::Io(PanelEventIO::ButtonPressed(
                ButtonEvents::ModeButton(event),
            )))
            .await;
    }
}

#[embassy_executor::task]
async fn zones_task(mut zone_btns: ZoneButtons) {
    loop {
        let event = zone_btns.next_event().await;
        EVENTS
            .send(PanelEvent::Io(PanelEventIO::ButtonPressed(
                ButtonEvents::ZoneButton(event),
            )))
            .await;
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
async fn mqtt_sub_task(client: mqttrust::MqttClient<'static, CriticalSectionRawMutex>) {
    mqtt_subscription(client, EVENTS.dyn_sender())
        .await
        .unwrap()
}
