# Embedded AI Toolkit — MVP Specification

**Version:** 1.0
**Project:** Embedded AI Toolkit (EAI Toolkit)
**Development duration:** 14 days
**License:** Apache License 2.0
**Status:** MVP — Initial development

---

## 1. Project Overview

Embedded AI Toolkit is an open-source developer platform designed to simplify the development, integration, deployment and monitoring of AI-powered embedded systems.

The platform targets two main device categories:

- Microcontrollers (ESP32 and compatible devices).
- Linux-based embedded computers (Raspberry Pi and similar SBCs).

The platform supports three inference execution locations:

- Edge: inference directly on the embedded device.
- Local: inference on the machine hosting the toolkit.
- Remote: inference through an external inference service.

The MVP focuses on telemetry collection, device management, anomaly detection and centralized monitoring.

### Main objective

A developer must be able to launch the platform, connect a simulated or physical device, receive telemetry, execute anomaly detection and visualize the results through a web dashboard.

## 2. Technology Stack

| Component         | Technology              |
| ----------------- | ----------------------- |
| Backend           | Rust                    |
| Backend framework | Axum                    |
| Async runtime     | Tokio                   |
| Database          | SQLite                  |
| Database access   | SQLx                    |
| Messaging         | MQTT                    |
| MQTT broker       | Eclipse Mosquitto       |
| Rust MQTT client  | rumqttc                 |
| Frontend          | HTML5, CSS3, TypeScript |
| Frontend build    | Vite                    |
| Device SDK        | C++ / ESP-IDF           |
| Linux SDK         | Python                  |
| Deployment        | Docker Compose          |
| Documentation     | Markdown                |

The backend must remain entirely in Rust.

The frontend must use plain HTML, CSS and TypeScript. Do not introduce React, Vue, Angular or another frontend framework.

Vite may be used exclusively as a development server and TypeScript build tool.

## 3. Architecture

The application is divided into the following components:

### 3.1 Backend Core

Responsibilities:

- Expose a REST API.
- Manage registered devices.
- Receive MQTT messages.
- Store telemetry.
- Manage inference requests.
- Store anomaly detection results.
- Provide dashboard data.
- Handle device authentication.

### 3.2 Communication Service

Use MQTT for device communication.

Topic convention:

```
eai/devices/{device_id}/telemetry
eai/devices/{device_id}/status
eai/devices/{device_id}/commands
eai/devices/{device_id}/inference
```

MQTT messages must use JSON payloads.

Example telemetry:

```
{
  "device_id": "esp32-001",
  "timestamp": "2026-12-15T10:00:00Z",
  "measurements": {
    "temperature": 23.5,
    "humidity": 45.2
  }
}
```

### 3.3 AI Runtime

Implement a provider-based architecture.

An inference provider must expose a common interface:

- Initialize the provider.
- Load or initialize its model.
- Execute inference.
- Return a normalized result.
- Report errors.

Initial providers:

1. Edge Provider: represents inference executed on the device. The simulator must support this mode, and an ESP32 example must demonstrate the same message contract.
2. Local Provider: executes anomaly detection inside the Rust backend.
3. Remote Provider: calls an external HTTP inference endpoint.

For the MVP, the Local Provider and Remote Provider must be operational. The Edge Provider must be demonstrated through the simulator and documented ESP32 firmware example.

Do not require ONNX Runtime or GPU acceleration for the first anomaly detector.

### 3.4 Frontend

Build a responsive dashboard with the following pages:

- Overview
- Devices
- Device Details
- Telemetry
- AI / Anomaly Detection
- Settings

The frontend communicates with the backend through REST and WebSocket APIs.

### 3.5 Device SDKs

ESP32 SDK:

- Connect to Wi-Fi.
- Connect to MQTT.
- Publish telemetry.
- Publish device status.
- Receive commands.
- Include an anomaly detection example.

Python SDK:

- Connect to MQTT.
- Register or identify a device.
- Publish telemetry.
- Publish status.
- Receive commands.
- Support the same message format as the ESP32 SDK.

## 4. Functional Requirements

### FR-01: Device Registration

The platform must allow users to register devices.

Device attributes:

- Unique ID
- Name
- Device type
- Hardware platform
- Firmware/software version
- Creation date
- Last seen
- Connection status

### FR-02: Device Communication

Devices must publish telemetry through MQTT.

The backend must:

- Validate incoming messages.
- Associate messages with registered devices.
- Reject invalid or unauthorized messages.
- Store valid measurements.
- Update device activity status.

### FR-03: Telemetry

Users must be able to:

- View recent measurements.
- View historical measurements.
- Select a device.
- Visualize measurements over time.
- Inspect timestamps and values.

### FR-04: Anomaly Detection

Implement a Z-score-based anomaly detection algorithm.

Formula:

```
z = (x - mean) / standard_deviation
```

Default threshold:

```
abs(z) > 3
```

The detector must include a configurable warm-up period before reporting anomalies.

It must also handle zero variance and insufficient samples safely.

Support:

- Edge execution (simulator demonstration).
- Local execution (Rust backend).
- Remote execution (HTTP provider).

Each result must include:

- Device ID
- Measurement name
- Input value
- Anomaly status
- Anomaly score
- Inference location
- Timestamp

### FR-05: Dashboard

Overview must display:

- Total registered devices.
- Online devices.
- Offline devices.
- Total measurements.
- Recent anomalies.

Device Details must display:

- Device information.
- Connection state.
- Recent telemetry.
- Historical charts.
- Anomaly history.

### FR-06: Device Simulator

Provide a simulator that:

- Connects to the MQTT broker.
- Publishes temperature and humidity measurements.
- Simulates normal behavior.
- Can generate abnormal measurements.
- Simulates device disconnection and reconnection.
- Can demonstrate edge inference.

The simulator is mandatory because physical development hardware is not guaranteed to be available.

### FR-07: Developer API

Provide documented REST endpoints for:

- Device registration.
- Device listing.
- Device details.
- Telemetry retrieval.
- Anomaly retrieval.
- Inference requests.
- Device deletion.

Provide a WebSocket endpoint for live updates.

### FR-08: Deployment

Provide Docker Compose configuration for:

- Backend.
- MQTT broker.
- Persistent database storage.
- Frontend serving.

The entire platform must be launchable through a documented command.

## 5. Non-Functional Requirements

- Backend code must be written in Rust.
- Frontend must use HTML, CSS and TypeScript.
- Application components must be modular.
- Communication contracts must be documented.
- Database operations must be asynchronous.
- Errors must be handled explicitly.
- No secrets may be committed to Git.
- Device credentials must not be exposed in logs.
- MQTT authentication must be supported.
- Docker deployment must work on a standard development computer.
- The application must not require external paid services.
- Core functionality must work locally without Internet access after installation.

## 6. Initial Database Entities

### Device

- device_id
- name
- device_type
- platform
- firmware_version
- created_at
- last_seen
- status
- credential_hash

### Telemetry

- telemetry_id
- device_fk
- measurement_name
- value
- timestamp

### Anomaly

- anomaly_id
- device_fk
- measurement_name
- input_value
- score
- is_anomaly
- inference_location
- timestamp

### Inference Provider

Provider configuration should be managed separately from device information.

Do not store external API secrets in plaintext.

## 7. Suggested Repository Structure

```
embedded-ai-toolkit/
|
├── backend/
│   ├── Cargo.toml
│   └── src/
│       ├── main.rs
│       ├── config/
│       ├── api/
│       ├── devices/
│       ├── telemetry/
│       ├── communication/
│       ├── inference/
│       ├── database/
│       └── websocket/
|
├── frontend/
│   ├── index.html
│   ├── src/
│   │   ├── main.ts
│   │   ├── api/
│   │   ├── components/
│   │   ├── pages/
│   │   └── styles/
│   └── package.json
|
├── sdk/
│   ├── esp32/
│   └── python/
|
├── simulator/
|
├── infrastructure/
│   ├── docker-compose.yml
│   └── mosquitto/
|
├── examples/
│   └── temperature-anomaly/
|
├── docs/
|
├── SPECIFICATION.md
├── CONTRIBUTING.md
├── LICENSE
├── AGENTS.md
└── README.md
```

The exact internal structure may be improved during implementation, provided the separation of responsibilities is maintained.

## 8. Out of Scope

The following features must not be implemented in the MVP:

- User subscription management.
- Multi-tenant SaaS infrastructure.
- Model training platform.
- Model marketplace.
- Firmware OTA updates.
- Advanced fleet management.
- Complex role and permission systems.
- Advanced AI analytics.
- Support for numerous hardware manufacturers.
- Mobile application.

## 9. MVP Acceptance Criteria

The MVP is considered complete when:

1. The platform starts locally using Docker Compose.
2. The Rust backend starts without errors.
3. The frontend can communicate with the backend.
4. A device can be registered.
5. The simulator can connect to MQTT.
6. Telemetry is received and persisted.
7. Historical measurements are accessible.
8. The dashboard displays device status.
9. Local anomaly detection works.
10. Remote anomaly detection works through an HTTP provider.
11. The simulator demonstrates edge anomaly detection.
12. The ESP32 SDK example is compilable, with hardware testing documented separately if no physical board is available.
13. Live dashboard updates work.
14. Documentation allows another developer to launch the application.

---

**End of MVP Specification**
