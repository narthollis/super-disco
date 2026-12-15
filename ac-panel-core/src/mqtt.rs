use core::error::Error;
use core::fmt;

use embassy_sync::channel::DynamicSender;

use crate::fixed_point::FixedPoint;
use crate::{Mode, PanelEvent as RootPanelEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelEvent(pub(crate) MqttEvent);

impl From<MqttEvent> for RootPanelEvent {
    fn from(value: MqttEvent) -> Self {
        RootPanelEvent::Mqtt(PanelEvent(value))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MqttEvent {
    SetMode(Option<Mode>),
    SetFanMode(crate::io::FanSpeedState),
    SetTargetTemp(FixedPoint),
    SetCurrentTemp(FixedPoint),
    SetMinTemp(FixedPoint),
    SetMaxTemp(FixedPoint),
    SetZone1Enabled(bool),
    SetZone2Enabled(bool),
    SetZone3Enabled(bool),
}

const TOPICS: [&'static str; 7] = [
    "homeassistant/climate/ac/state",
    "homeassistant/climate/ac/fan_mode",
    "homeassistant/climate/ac/temperature",
    "homeassistant/climate/ac/current_temperature",
    "homeassistant/input_boolean/+/state",
    "homeassistant/climate/ac/min_temp",
    "homeassistant/climate/ac/max_temp",
];

pub async fn subscription(
    mqtt: mqttrust::MqttClient<'static, embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex>,
    events_tx: DynamicSender<'static, RootPanelEvent>,
) -> Result<(), mqttrust::Error> {
    let mut sub = mqtt
        .subscribe::<8>(
            mqttrust::Subscribe::builder()
                .topics(&TOPICS.map(|x| mqttrust::SubscribeTopic::builder().topic_path(x).build()))
                .build(),
        )
        .await?;

    loop {
        if let Some(msg) = sub.next_message().await {
            if let Ok(topic) = HATopic::try_from(msg.topic_name())
                && let Ok(payload) = core::str::from_utf8(msg.payload())
            {
                let action = match topic {
                    HATopic {
                        kind: Kind::InputBoolean(InputBooleanProperty::State),
                        entity,
                    } => match entity {
                        "zone_1_enabled" => {
                            Some(MqttEvent::SetZone1Enabled(payload == "on").into())
                        }
                        "zone_2_enabled" => {
                            Some(MqttEvent::SetZone2Enabled(payload == "on").into())
                        }
                        "zone_3_enabled" => {
                            Some(MqttEvent::SetZone3Enabled(payload == "on").into())
                        }
                        _ => None,
                    },
                    HATopic {
                        kind: Kind::Climate(climate),
                        entity,
                    } => match entity {
                        "ac" => match climate {
                            ClimateProperty::State => match payload {
                                "off" => Some(MqttEvent::SetMode(None).into()),
                                "auto" => None, // TODO
                                "fan" | "fan_only" => {
                                    Some(MqttEvent::SetMode(Some(crate::Mode::Fan)).into())
                                }
                                "dry" => Some(MqttEvent::SetMode(Some(crate::Mode::Dry)).into()),
                                "cool" => Some(MqttEvent::SetMode(Some(crate::Mode::Cool)).into()),
                                "heat" => Some(MqttEvent::SetMode(Some(crate::Mode::Heat)).into()),
                                _ => None,
                            },
                            ClimateProperty::FanMode => match payload {
                                "\"auto\"" | "auto" => Some(
                                    MqttEvent::SetFanMode(crate::io::FanSpeedState::Auto).into(),
                                ),
                                "\"low\"" | "low" => Some(
                                    MqttEvent::SetFanMode(crate::io::FanSpeedState::Low).into(),
                                ),
                                "\"med\"" | "med" => Some(
                                    MqttEvent::SetFanMode(crate::io::FanSpeedState::Medium).into(),
                                ),
                                "\"high\"" | "high" => Some(
                                    MqttEvent::SetFanMode(crate::io::FanSpeedState::High).into(),
                                ),
                                _ => None,
                            },
                            ClimateProperty::MinTemp => payload
                                .parse()
                                .ok()
                                .map(|x| MqttEvent::SetMinTemp(x).into()),
                            ClimateProperty::MaxTemp => payload
                                .parse()
                                .ok()
                                .map(|x| MqttEvent::SetMaxTemp(x).into()),
                            ClimateProperty::Temprature => payload
                                .parse()
                                .ok()
                                .map(|x| MqttEvent::SetTargetTemp(x).into()),
                            ClimateProperty::CurrentTemprature => payload
                                .parse()
                                .ok()
                                .map(|x| MqttEvent::SetCurrentTemp(x).into()),
                        },
                        _ => None,
                    },
                };

                log::info!("{:?}: {} => {:?}", topic, payload, action);

                if let Some(action) = action {
                    events_tx.send(action).await;
                }
            } else {
                log::info!(
                    "could not parse message: {}: {:?}",
                    msg.topic_name(),
                    msg.payload()
                );
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClimateProperty {
    State,
    FanMode,
    Temprature,
    CurrentTemprature,
    MinTemp,
    MaxTemp,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputBooleanProperty {
    State,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Climate(ClimateProperty),
    InputBoolean(InputBooleanProperty),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct HATopic<'a> {
    kind: Kind,
    entity: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HATopicError {
    InvalidTopic,
    UnknownKind,
    UnknownProperty,
}

impl fmt::Display for HATopicError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HATopicError::InvalidTopic => write!(f, "Invalid Topic"),
            HATopicError::UnknownKind => write!(f, "Unknown Kind"),
            HATopicError::UnknownProperty => write!(f, "Unknown Property"),
        }
    }
}

impl Error for HATopicError {}

impl<'a> TryFrom<&'a str> for HATopic<'a> {
    type Error = HATopicError;

    fn try_from(value: &'a str) -> Result<Self, Self::Error> {
        let mut parts = value.splitn(4, "/").skip(1);

        let kind = parts.next().ok_or(HATopicError::InvalidTopic)?;
        let entity = parts.next().ok_or(HATopicError::InvalidTopic)?;
        let property = parts.next().ok_or(HATopicError::InvalidTopic)?;

        match kind {
            "input_boolean" => match property {
                "state" => Ok(HATopic {
                    kind: Kind::InputBoolean(InputBooleanProperty::State),
                    entity,
                }),
                _ => Err(HATopicError::UnknownProperty),
            },
            "climate" => match property {
                "state" => Ok(HATopic {
                    kind: Kind::Climate(ClimateProperty::State),
                    entity,
                }),
                "fan_mode" => Ok(HATopic {
                    kind: Kind::Climate(ClimateProperty::FanMode),
                    entity,
                }),
                "temperature" => Ok(HATopic {
                    kind: Kind::Climate(ClimateProperty::Temprature),
                    entity,
                }),
                "current_temperature" => Ok(HATopic {
                    kind: Kind::Climate(ClimateProperty::CurrentTemprature),
                    entity,
                }),
                "min_temp" => Ok(HATopic {
                    kind: Kind::Climate(ClimateProperty::MinTemp),
                    entity,
                }),
                "max_temp" => Ok(HATopic {
                    kind: Kind::Climate(ClimateProperty::MaxTemp),
                    entity,
                }),
                _ => Err(HATopicError::UnknownProperty),
            },
            _ => Err(HATopicError::UnknownKind),
        }
    }
}
