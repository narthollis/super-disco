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
use embassy_futures::select::Either;
use esp_hal::{clock::CpuClock, timer::timg::TimerGroup};

use static_cell::StaticCell;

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

static MQTT_CLIENT: StaticCell<mqttrust::MqttClient<'static, CriticalSectionRawMutex>> =
    StaticCell::new();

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
    let mqtt_client = MQTT_CLIENT.init(net.mqtt);

    let mut state = PanelState::default();

    let mode = ModeIO::init(resources.mode);
    let zones = ZoneIO::init(resources.zones);
    let dial = DialIO::init(resources.dial);

    spawner.spawn(mode_task(mode.buttons).unwrap());
    spawner.spawn(zones_task(zones.buttons).unwrap());
    spawner.spawn(dial_task(dial).unwrap());
    spawner.spawn(led_task(mode.leds, zones.leds).unwrap());
    spawner.spawn(mqtt_sub_task(mqtt_client).unwrap());

    let mut deadline: Option<embassy_time::Instant> = None;
    let mut display_state = DisplayState::Off;

    loop {
        let event = match deadline {
            Some(at) => {
                match embassy_futures::select::select(EVENTS.receive(), embassy_time::Timer::at(at))
                    .await
                {
                    Either::First(event) => event,
                    Either::Second(()) => PanelEvent::Tick,
                }
            }
            None => EVENTS.receive().await,
        };

        let PanelStateResult {
            led_state,
            display_state: ds_next,
            deadline: next_deadline,
            action,
        } = state.handle_event(event, embassy_time::Instant::now());

        LED_STATE.signal(led_state);
        deadline = next_deadline;

        if ds_next != display_state {
            display_state = ds_next;
            log::info!("Display: {:?}", display_state);
        }
        if let Some(a) = action {
            log::info!("Action: {:?}", a);
            ac_panel_core::mqtt::publish(mqtt_client, a).await;
        }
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
async fn dial_task(mut dial: DialIO) {
    loop {
        match dial.wait_for_rotation().await {
            ac_panel_fw_s3::DialDirection::Clockwise => EVENTS.send(PanelEvent::Io(
                PanelEventIO::Temperature(ac_panel_core::io::TemperatureEvents::Up),
            )),
            ac_panel_fw_s3::DialDirection::CounterClockwise => EVENTS.send(PanelEvent::Io(
                PanelEventIO::Temperature(ac_panel_core::io::TemperatureEvents::Down),
            )),
        }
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
async fn mqtt_sub_task(client: &'static mqttrust::MqttClient<'static, CriticalSectionRawMutex>) {
    let mut sub = MqttSubscription::subscribe(client).await.unwrap();
    loop {
        let event = sub.next_event().await;
        EVENTS.send(event).await;
    }
}
