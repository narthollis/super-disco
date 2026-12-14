use core::{env, option_env};

use embassy_executor::Spawner;
use embassy_net::tcp::client::{TcpClient, TcpClientState};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_time::{Duration, Timer};

// When you are okay with using a nightly compiler it's better to use https://docs.rs/static_cell/2.1.0/static_cell/macro.make_static.html
macro_rules! mk_static {
    ($t:ty,$val:expr) => {{
        static STATIC_CELL: static_cell::StaticCell<$t> = static_cell::StaticCell::new();
        #[deny(unused_attributes)]
        let x = STATIC_CELL.uninit().write(($val));
        x
    }};
}

pub struct Net {
    stack: embassy_net::Stack<'static>,
    pub mqtt: mqttrust::MqttClient<'static, CriticalSectionRawMutex>,
}

impl Net {
    pub async fn connect(
        device: esp_hal::peripherals::WIFI<'static>,
        client_id: &str,
        spawner: Spawner,
    ) -> Self {
        let station_config = esp_radio::wifi::Config::Station(
            esp_radio::wifi::sta::StationConfig::default()
                .with_ssid(env!("WIFI_SSID").try_into().unwrap())
                .with_authentication({
                    if let Some(pass) = option_env!("WIFI_PASS") {
                        esp_radio::wifi::AuthenticationMethodConfig::Wpa2Personal(
                            pass.try_into().unwrap(),
                        )
                    } else {
                        esp_radio::wifi::AuthenticationMethodConfig::Open
                    }
                }),
        );

        let wifi_interface = esp_radio::wifi::Interface::station();
        let wifi_controller = esp_radio::wifi::WifiController::new(
            device,
            esp_radio::wifi::ControllerConfig::default().with_initial_config(station_config),
        )
        .expect("Failed to initialize Wi-Fi controller");

        let rng = esp_hal::rng::Rng::new();
        let seed = (rng.random() as u64) << 32 | rng.random() as u64;

        let net_config = embassy_net::Config::dhcpv4(Default::default());

        let (stack, runner) = embassy_net::new(
            wifi_interface,
            net_config,
            mk_static!(
                embassy_net::StackResources<3>,
                embassy_net::StackResources::<3>::new()
            ),
            seed,
        );

        spawner.spawn(connection(wifi_controller).unwrap());
        spawner.spawn(net_task(runner).unwrap());

        stack.wait_config_up().await;

        if let Some(config) = stack.config_v4() {
            log::info!("Got IP: {}", config.address);
        }

        let mqtt_state = mk_static!(mqttrust::State<CriticalSectionRawMutex, 1024, 1024>, mqttrust::State::<CriticalSectionRawMutex, 1024, 1024>::new());

        let mqtt_config = mqttrust::Config::builder()
            .client_id(client_id.try_into().unwrap())
            .username(env!("MQTT_USER"))
            .password(env!("MQTT_PASS").as_bytes())
            .build();

        let (mqtt_stack, mqtt_client) = mqttrust::new(mqtt_state, mqtt_config);

        spawner.spawn(mqtt_task(stack, mqtt_stack).unwrap());

        mqtt_client.wait_connected().await;
        log::info!("MQTT Connected");

        Net {
            stack,
            mqtt: mqtt_client,
        }
    }
}

#[embassy_executor::task]
async fn connection(mut controller: esp_radio::wifi::WifiController<'static>) {
    log::info!("start connection task");

    loop {
        log::info!("About to connect...");

        match controller.connect_async().await {
            Ok(info) => {
                log::info!("Wifi connected to {:?}", info);

                // wait until we're no longer connected
                let info = controller.wait_for_disconnect_async().await.ok();
                log::info!("Disconnected: {:?}", info);
            }
            Err(e) => {
                log::info!("Failed to connect to wifi: {e:?}");
            }
        }

        Timer::after(Duration::from_millis(5000)).await
    }
}

#[embassy_executor::task]
async fn net_task(mut runner: embassy_net::Runner<'static, esp_radio::wifi::Interface>) {
    runner.run().await
}

#[embassy_executor::task]
async fn mqtt_task(
    net_stack: embassy_net::Stack<'static>,
    mut mqtt_stack: mqttrust::MqttStack<'static, CriticalSectionRawMutex>,
) {
    let tcp_client = TcpClient::<'static>::new(
        net_stack,
        mk_static!(TcpClientState<1, 1500, 1500>, TcpClientState::<1, 1500, 1500>::new()),
    );

    let mut transport = mqttrust::transport::embedded_nal::NalTransport::new(
        &tcp_client,
        mqttrust::IpBroker::new(
            const_str::ip_addr!(env!("MQTT_HOST")),
            const_str::parse!(env!("MQTT_PORT"), u16),
        ),
    );

    mqtt_stack.run(&mut transport).await
}
