import os
import sys
import time
import paho.mqtt.client as mqtt

BROKER = os.getenv("MQTT_HOST", "192.168.122.100")  # Replace with your HAOS VM IP
PORT = int(os.getenv("MQTT_PORT", "1883"))
USER = os.getenv("MQTT_USER", "")
PASS = os.getenv("MQTT_PASS", "")
PREFIX = os.getenv("MQTT_PREFIX", "mock_hvac")

state = {
    "mode": "off",
    "temp": "22.0",
    "fan": "auto",
}

def publish_state(client, key, value):
    state[key] = value
    topic = f"{PREFIX}/{key}/state"
    client.publish(topic, payload=value, qos=1, retain=True)
    print(f"[STATE] {topic} -> {value}", flush=True)

def on_connect(client, userdata, flags, reason_code, properties):
    if reason_code == 0:
        print(f"Connected to {BROKER}:{PORT}", flush=True)
        client.subscribe(f"{PREFIX}/+/set", qos=1)
        # Seed retained state so HA never sits in 'unknown'
        for k, v in state.items():
            publish_state(client, k, v)
    else:
        print(f"Connect failed: {reason_code}", flush=True)

def on_message(client, userdata, msg):
    parts = msg.topic.split("/")
    if len(parts) == 3 and parts[0] == PREFIX and parts[2] == "set":
        key = parts[1]
        val = msg.payload.decode("utf-8").strip()
        if key in state:
            print(f"[CMD]   {msg.topic} -> {val}", flush=True)
            publish_state(client, key, val)

client = mqtt.Client(mqtt.CallbackAPIVersion.VERSION2, client_id="mock_fujitsu_hvac")
if USER:
    client.username_pw_set(USER, PASS)
client.on_connect = on_connect
client.on_message = on_message

while True:
    try:
        client.connect(BROKER, PORT, keepalive=60)
        client.loop_forever()
    except Exception as e:
        print(f"Connection error: {e} (retrying in 3s...)", flush=True)
        time.sleep(3)
