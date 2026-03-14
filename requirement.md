# Industrial IoT Gateway Platform — Complete System Specification

**Version:** 2.0 (Final)
**Date:** March 2026
**Authors:** Senior Product Management · Senior Software Architecture
**Status:** Approved for implementation

---

## Table of contents

1. [First-principles foundation](#1-first-principles-foundation)
2. [System layers and boundaries](#2-system-layers-and-boundaries)
3. [Complete data model](#3-complete-data-model)
4. [Gateway subsystem specification](#4-gateway-subsystem-specification)
5. [Platform ingestion and historian](#5-platform-ingestion-and-historian)
6. [Rule engine specification](#6-rule-engine-specification)
7. [Complete API specification](#7-complete-api-specification)
8. [MQTT topic and payload contracts](#8-mqtt-topic-and-payload-contracts)
9. [Performance SLAs](#9-performance-slas)
10. [Error catalogue](#10-error-catalogue)
11. [Security model](#11-security-model)
12. [Acceptance criteria](#12-acceptance-criteria)

---

## 1. First-principles foundation

Before any API or schema decision, these immutable product truths govern every design choice.

### 1.1 The gateway is a platform node, not a dumb bridge

The gateway does not simply convert protocols. It is the first line of intelligence:
- It normalises all field protocols into one `CanonicalEvent` shape before forwarding
- It runs a **local rule engine** subset so critical responses (close valve, alert operator) work even when the WAN link is down
- It buffers events in a local WAL and replays them in order when connectivity resumes
- It reports its own health as telemetry — CPU, RAM, queue depth, per-device poll success rates

A gateway that goes offline must not cause silent data loss. It must always know what it missed and fill the gap.

### 1.2 One event shape crosses all boundaries

Every measurement from every protocol — Modbus integer, OPC-UA Double, MQTT JSON, REST POST — is normalised into a `CanonicalEvent` at the gateway before it touches any platform service. This means:
- The historian, rule engine, and query API see exactly one event schema
- Adding a new device protocol requires changes only to the gateway's protocol adapter, nowhere else
- Data from a Modbus sensor and an MQTT sensor is indistinguishable to the rule engine

### 1.3 Device identity is decoupled from connectivity

A `Device` is the logical asset. Its `Credential`, `DeviceMap` (Modbus), `OpcSubscription` (OPC-UA), and MQTT topic binding are all separate entities. This means:
- A sensor can change from Modbus to MQTT without losing five years of history
- Credentials rotate without touching device metadata
- The same device can have multiple active credentials during a rotation grace period

### 1.4 A rule = condition(s) + action(s). An alarm = rule with one condition + notify action

The rule engine is the alarm engine. Threshold alarms are a special case of rules, not a separate system. This eliminates feature duplication and unlocks every factory automation pattern — interlocks, predictive maintenance triggers, shift-end webhooks — from day one.

### 1.5 Quality is a first-class field

`quality: good | uncertain | bad` is stored on every event. Rules do not trigger on `bad` quality by default. Queries surface quality per bucket. Bad quality does not auto-clear an active rule — a broken sensor cannot generate a false "all-clear."

### 1.6 All timestamps are UTC nanoseconds

Factory systems span time zones, shift-change clock adjustments, and PLC clock drift. UTC nanoseconds stored in ISO 8601 extended format eliminates an entire class of time-correlation bugs that are nearly impossible to debug post-incident.

### 1.7 The gateway rule engine and platform rule engine serve different scopes

| Scope | Engine | Latency target | Use case |
|---|---|---|---|
| Single device, edge response, offline resilience | Gateway rule engine | < 50 ms | Close valve when pressure > 15 bar, even without WAN |
| Multi-device correlation, cross-site analytics | Platform rule engine | < 1 s | Alert when pressure high AND flow low on Line 3 |

Both engines evaluate the same `RuleDefinition` schema. The platform pushes rule definitions to gateways; the gateway engine evaluates the subset that references its own devices.

---

## 2. System layers and boundaries

```
┌─────────────────────────────────────────────────────────────────────────────┐
│  FIELD LAYER                                                                 │
│  Modbus RTU/TCP · OPC-UA Server · MQTT Device · REST Device                 │
└───────────────────────────┬─────────────────────────────────────────────────┘
                            │ RS-485 · Ethernet · Wi-Fi
┌───────────────────────────▼─────────────────────────────────────────────────┐
│  GATEWAY LAYER  (Linux edge device, ARM/x86)                                 │
│  Protocol Adapters → Event Normaliser → Local WAL                           │
│  Local Rule Engine (threshold + rate_of_change + duration)                  │
│  Config Manager · Self Telemetry · OTA Update Agent                         │
└───────────────────────────┬─────────────────────────────────────────────────┘
                            │ MQTT TLS 8883 (primary) · HTTPS REST (fallback)
┌───────────────────────────▼─────────────────────────────────────────────────┐
│  PLATFORM LAYER                                                              │
│  MQTT Broker → Ingestion Service → Platform WAL → Historian                 │
│  Platform Rule Engine (all condition types, cross-device)                   │
│  REST API · Action Dispatcher · Dead-Letter Queue                           │
└───────────────────────────┬─────────────────────────────────────────────────┘
                            │ REST · WebSocket · Webhook
┌───────────────────────────▼─────────────────────────────────────────────────┐
│  CONSUMER LAYER                                                              │
│  Operator Dashboard · Notification Channels · CMMS/ERP · Analytics Export  │
└─────────────────────────────────────────────────────────────────────────────┘
```

**Layer boundary contracts:**

| Boundary | Protocol | Auth | Payload |
|---|---|---|---|
| Field → Gateway | Modbus TCP, OPC-UA TCP, MQTT, HTTP | Per-protocol (Modbus slave ID, OPC-UA cert, MQTT creds) | Raw protocol frames |
| Gateway → Platform | MQTT TLS port 8883 | mTLS client certificate per gateway | `CanonicalEvent` JSON |
| Gateway → Platform (config) | MQTT TLS | Same | `GatewayConfig` JSON, rule definitions |
| Platform → Gateway (commands) | MQTT TLS | Same | `DeviceCommand` JSON |
| Platform → Consumer | HTTPS REST + WebSocket | Bearer JWT | Typed API responses |

---

## 3. Complete data model

### 3.1 Site

```
Site
├── id              uuid        PK. System-generated.
├── name            string      Unique across platform. Max 128 chars. Required.
├── timezone        string      IANA timezone. Required. e.g. "America/Chicago"
├── location        object      Optional.
│   ├── address     string      Free text. Max 256 chars.
│   ├── latitude    float       WGS-84. -90 to 90.
│   └── longitude   float       WGS-84. -180 to 180.
├── createdAt       timestamp
└── updatedAt       timestamp
```

**Invariants:** `name` globally unique. Deletion blocked if site has devices (`ERR_SITE_HAS_DEVICES`).

---

### 3.2 Gateway

The gateway is a managed platform node with its own identity, credentials, and health state.

```
Gateway
├── id                  uuid        PK. System-generated.
├── siteId              uuid        FK → Site.id. Required.
├── name                string      e.g. "Line-3 Edge Gateway". Required. Unique per site.
├── firmwareVersion     string      Reported by gateway on connect. Null until first connection.
├── status              enum        ONLINE | OFFLINE | DEGRADED
│                                   ONLINE: heartbeat received within 60 s.
│                                   OFFLINE: no heartbeat for > 120 s.
│                                   DEGRADED: heartbeat ok, but error rate > 5% on any device.
├── lastSeenAt          timestamp   Timestamp of last gateway heartbeat event.
├── walBufferDepth      integer     Number of events buffered locally. Reported in heartbeat.
│                                   > 0 means gateway is accumulating events (offline or slow link).
├── localRulesEnabled   boolean     Default true. If false, gateway rule engine is disabled.
├── provisioningToken   string      One-time token for gateway firmware registration.
│                                   Write-only. Null after first successful registration.
├── createdAt           timestamp
└── updatedAt           timestamp
```

**Invariants:**
- `name` unique per `siteId`.
- Deletion blocked if gateway has associated `DeviceMap` entries (`ERR_GATEWAY_HAS_DEVICES`).
- `walBufferDepth` is informational only — it is reported by the gateway, not managed by the platform.

---

### 3.3 DeviceProfile and Capability

```
DeviceProfile
├── id              uuid        PK.
├── name            string      e.g. "Endress+Hauser PMC71". Unique across platform.
├── manufacturer    string      Optional.
├── modelNumber     string      Optional.
├── capabilities    Capability[]  Minimum 1.
├── createdAt       timestamp
└── updatedAt       timestamp

Capability
├── id              uuid        PK within profile.
├── profileId       uuid        FK → DeviceProfile.id.
├── name            string      Slug. Lowercase underscore. e.g. "outlet_temperature". Unique per profile.
├── displayName     string      Human label. e.g. "Outlet temperature".
├── dataType        enum        FLOAT | INTEGER | BOOLEAN | STRING | ENUM
├── unit            string      Required for FLOAT/INTEGER. Must exist in unit registry.
│                               e.g. "degC", "bar", "rpm", "kWh", "L/min", "mm/s"
├── euRangeLow      float       Optional. Lower bound of engineering range.
├── euRangeHigh     float       Optional. Upper bound. euRangeLow < euRangeHigh if both set.
├── enumValues      string[]    Required when dataType = ENUM. 2–64 values.
├── writable        boolean     Default false. Must be true to allow device_command action.
├── compression     object      SDT compression config.
│   ├── enabled     boolean     Default false.
│   ├── tolerance   float       Absolute deviation in EU. Required if enabled.
│   └── minStoreSec integer     Force-store interval even within tolerance. Default 300.
└── description     string      Optional.
```

**Invariants:**
- `unit` required for FLOAT and INTEGER. Missing → `ERR_UNIT_REQUIRED`.
- Profile deletion blocked if any device references it (`ERR_PROFILE_IN_USE`).
- Once a capability has events, its `unit` cannot change (`ERR_UNIT_LOCKED`).

---

### 3.4 Device

```
Device
├── id              uuid        PK.
├── siteId          uuid        FK → Site.id. Required. Immutable after creation.
├── profileId       uuid        FK → DeviceProfile.id. Required.
├── gatewayId       uuid        FK → Gateway.id.
│                               Required for: MODBUS_RTU, MODBUS_TCP, MODBUS_ASCII, OPC_UA.
│                               Null for: MQTT, REST (direct connect).
├── name            string      Human label. Unique per (name, siteId). Max 128 chars.
│                               e.g. "HX-04 Outlet Temp Sensor"
├── protocol        enum        MQTT | MODBUS_RTU | MODBUS_TCP | MODBUS_ASCII | OPC_UA | REST
│                               Immutable after creation.
├── heartbeatSec    integer     Expected max seconds between events. Default 120. Min 10.
│                               Health monitor uses this to detect OFFLINE state.
├── tags            map         Key-value labels. e.g. {"line":"3","asset":"heat_exchanger"}
│                               Used in rule template variables: {{device.tags.line}}
├── description     string      Optional.
├── installDate     date        Optional. ISO 8601.
├── createdAt       timestamp
├── updatedAt       timestamp
└── deletedAt       timestamp   Null if active. Soft-delete only. Events retained.
```

**Computed DeviceHealth (not persisted — derived on read):**
```
DeviceHealth
├── status              enum        ONLINE | OFFLINE | DEGRADED
├── lastSeenAt          timestamp   Timestamp of most recent canonical event
├── lastStatusChangeAt  timestamp
├── reason              string      Human-readable explanation
└── qualitySummary5m    object      {good: int, uncertain: int, bad: int} last 5 min
```

Status rules:
- `ONLINE` — event received within `heartbeatSec` seconds
- `OFFLINE` — no event for `> 2 × heartbeatSec`, OR MQTT LWT `offline` received
- `DEGRADED` — events received, but `quality=bad` on > 50% of readings in the last 5 minutes

---

### 3.5 DeviceMap and RegisterMap (Modbus gateway config)

```
DeviceMap
├── id              uuid        PK.
├── gatewayId       uuid        FK → Gateway.id.
├── deviceId        uuid        FK → Device.id. The logical device this map feeds.
├── protocol        enum        MODBUS_RTU | MODBUS_TCP | MODBUS_ASCII
├── connection      object      Protocol-specific.
│   MODBUS_RTU:
│   ├── port        string      e.g. "/dev/ttyUSB0"
│   ├── baudRate    integer     1200 | 2400 | 4800 | 9600 | 19200 | 38400 | 57600 | 115200
│   ├── parity      enum        NONE | EVEN | ODD
│   ├── stopBits    integer     1 or 2
│   └── slaveId     integer     1–247
│   MODBUS_TCP:
│   ├── host        string      IP address or hostname
│   ├── port        integer     Default 502
│   └── slaveId     integer     1–247 (unit ID)
└── pollIntervalMs  integer     Default 5000. Range 200–3,600,000.

RegisterMap
├── id              uuid        PK.
├── deviceMapId     uuid        FK → DeviceMap.id.
├── address         integer     Modbus register address. e.g. 40001.
├── functionCode    integer     1 | 2 | 3 | 4 | 5 | 6 | 16
├── capability      string      Must match Capability.name on device's profile.
├── dataType        enum        INT16 | UINT16 | INT32 | UINT32 | FLOAT32 | BOOL
├── byteOrder       enum        BIG_ENDIAN | LITTLE_ENDIAN
│                               Required for INT32, UINT32, FLOAT32. ERR_BYTEORDER_REQUIRED if missing.
├── scale           float       Default 1.0. value = (raw × scale) + offset
├── offset          float       Default 0.0.
└── unit            string      Must match profile capability unit. ERR_UNIT_MISMATCH if different.
```

---

### 3.6 OpcSubscription (OPC-UA gateway config)

```
OpcSubscription
├── id                  uuid        PK.
├── gatewayId           uuid        FK → Gateway.id.
├── deviceId            uuid        FK → Device.id.
├── serverEndpoint      string      OPC-UA endpoint URL. e.g. "opc.tcp://192.168.10.50:4840/UA"
├── securityMode        enum        NONE | SIGN | SIGN_AND_ENCRYPT
├── securityPolicy      enum        NONE | BASIC256SHA256
│                                   Required when securityMode != NONE.
├── authType            enum        ANONYMOUS | USERNAME | CERTIFICATE
├── username            string      Required when authType = USERNAME.
├── nodeId              string      OPC-UA NodeId. e.g. "ns=2;s=Line3.HX04.OutletTemp"
├── capability          string      Maps to Capability.name on device profile.
├── unit                string      Must match capability unit.
├── samplingIntervalMs  integer     OPC-UA monitored item sampling interval. Default 1000.
├── deadband            object      Server-side value filter.
│   ├── type            enum        NONE | ABSOLUTE | PERCENT
│   └── value           float       Required when type != NONE.
└── writable            boolean     Default false. Enables platform write-back to this node.
```

---

### 3.7 CanonicalEvent

The fundamental unit of data. Every event from every protocol is normalised into this shape.

```
CanonicalEvent
├── id              uuid        PK. Deduplication key.
├── deviceId        uuid        FK → Device.id.
├── capability      string      Must match Capability.name in device's profile.
├── value           any         Typed per Capability.dataType:
│                               FLOAT    → number (IEEE 754 double)
│                               INTEGER  → integer
│                               BOOLEAN  → true | false
│                               STRING   → string, max 1024 chars
│                               ENUM     → one of Capability.enumValues
├── unit            string      Must match Capability.unit. Validated against profile.
├── quality         enum        good | uncertain | bad. Default: good if absent.
├── timestamp       timestamp   UTC nanoseconds. ISO 8601 extended.
│                               e.g. "2026-03-14T09:12:04.231847000Z"
│                               Reject if > 30 s in future.
│                               Reject if > 5 years in past.
├── sourceProtocol  enum        MQTT | MODBUS | OPC_UA | REST | GATEWAY_SYNTHETIC
│                               GATEWAY_SYNTHETIC: value computed by gateway (e.g. derived KPI).
│                               Set by ingestion layer — never client-supplied.
├── gatewayId       uuid        FK → Gateway.id. Null for direct-connect MQTT/REST.
└── meta            map         Protocol-specific audit metadata.
                                MQTT:    {"topic": "iiot/...", "qos": "1"}
                                MODBUS:  {"register": "40001", "slaveId": "3", "functionCode": "3"}
                                OPC_UA:  {"nodeId": "ns=2;s=...", "statusCode": "0x00000000"}
                                REST:    {"sourceIp": "10.0.1.45", "requestId": "req-uuid"}
```

**Rejection rules** (sent to dead-letter queue, not stored):

| Condition | Error code |
|---|---|
| `capability` not in device's profile | `ERR_UNKNOWN_CAPABILITY` |
| `value` type does not match `Capability.dataType` | `ERR_TYPE_MISMATCH` |
| `unit` does not match profile capability unit | `ERR_UNIT_MISMATCH` |
| `timestamp` > 30 s in the future | `ERR_FUTURE_TIMESTAMP` |
| `timestamp` > 5 years in the past | `ERR_TIMESTAMP_TOO_OLD` |
| `value` outside `euRange` by > 10× | Stored with `quality=uncertain`, logged as `WARN_OUT_OF_RANGE` |

**Deduplication:** events with identical `(deviceId, capability, timestamp)` within a 60 s window are silently deduplicated. This handles Modbus gateway retries and MQTT QoS 1 redelivery.

---

### 3.8 Credential

```
Credential
├── id              uuid        PK.
├── deviceId        uuid        FK → Device.id. OR gatewayId for gateway credentials.
├── gatewayId       uuid        FK → Gateway.id. Null if this is a device credential.
│                               Exactly one of (deviceId, gatewayId) must be set.
├── type            enum        CLIENT_CERTIFICATE | PASSWORD
├── status          enum        ACTIVE | REVOKED | EXPIRED
├── expiresAt       timestamp   Required. Max TTL 3 years.
├── revokedAt       timestamp   Null if not revoked.
├── revokedBy       string      User ID. Null if not revoked.
├── gracePeriodSec  integer     Seconds old credential remains valid after rotation. Max 3600.
│                               Used to allow zero-downtime credential rotation.
├── createdAt       timestamp
└── createdBy       string

[CLIENT_CERTIFICATE]
├── thumbprint      string      SHA-256 thumbprint. Returned on creation only.
├── certificatePem  string      PEM cert. Returned on creation ONLY. Never retrievable again.
└── privateKeyPem   string      PEM key. Returned on creation ONLY. Never retrievable again.

[PASSWORD]
├── username        string      Platform-assigned. Returned on creation.
└── password        string      Returned on creation ONLY. Never retrievable again.
```

---

### 3.9 GatewayEvent

The gateway reports its own lifecycle and health as structured events. These are distinct from `CanonicalEvent` (device telemetry).

```
GatewayEvent
├── id              uuid        PK.
├── gatewayId       uuid        FK → Gateway.id.
├── eventType       enum        HEARTBEAT | CONNECTED | DISCONNECTED | WAL_REPLAY_START |
│                               WAL_REPLAY_COMPLETE | POLL_ERROR | DEVICE_TIMEOUT |
│                               CONFIG_APPLIED | FIRMWARE_UPDATED | RULE_TRIGGERED
├── payload         object      Type-specific fields.
│   HEARTBEAT:
│   ├── walDepth        integer     Events buffered locally.
│   ├── cpuPercent      float       Gateway CPU utilisation.
│   ├── memPercent      float       Gateway RAM utilisation.
│   ├── diskPercent     float       Gateway storage utilisation.
│   └── deviceStatus    object[]    Per-device: {deviceId, lastPollAt, errorRate1h, status}
│   WAL_REPLAY_START:
│   ├── eventCount      integer     Number of buffered events to replay.
│   └── oldestEventAt   timestamp   Timestamp of oldest buffered event.
│   POLL_ERROR:
│   ├── deviceMapId     uuid
│   ├── errorCode       string
│   └── message         string
└── occurredAt      timestamp
```

---

### 3.10 RuleDefinition, Condition, Action

```
RuleDefinition
├── id              uuid        PK.
├── siteId          uuid        FK → Site.id.
├── name            string      Max 128 chars. Unique per site.
├── description     string      Optional. Max 512 chars.
├── enabled         boolean     Default true.
├── severity        enum        INFO | WARNING | CRITICAL
├── conditionLogic  enum        AND | ANY. Default AND.
├── conditions      Condition[] 1–10. See below.
├── actions         Action[]    1–5. See below.
├── hysteresis      object      Optional.
│   ├── type        enum        ABSOLUTE | PERCENT
│   └── value       float
├── quietPeriodSec  integer     Default 60. Min 0.
├── scheduleWindow  object      Optional time-based activation.
│   ├── timezone    string      IANA timezone.
│   ├── activeDays  integer[]   0=Sun…6=Sat. Empty = all days.
│   ├── activeFrom  string      "HH:MM". Null = no restriction.
│   └── activeTo    string      "HH:MM". Null = no restriction.
├── gatewayLocal    boolean     Default false. If true, this rule is pushed to the gateway
│                               rule engine for local evaluation without WAN dependency.
│                               Restriction: gatewayLocal=true rules may only use conditions
│                               of type threshold, rate_of_change, or duration, and only
│                               reference devices on a single gateway.
├── createdAt       timestamp
├── updatedAt       timestamp
└── createdBy       string

Condition
├── id              uuid        PK within rule.
├── ruleId          uuid        FK → RuleDefinition.id.
├── type            enum        threshold | rate_of_change | duration |
│                               multi_condition | event_count | device_health | schedule_trigger
├── deviceId        uuid        FK → Device.id. Null for device_health (site) and schedule_trigger.
├── capability      string      Capability name. Null for device_health and schedule_trigger.
└── params          object      Type-specific parameters. See §6.2.

Action
├── id              uuid        PK within rule.
├── ruleId          uuid        FK → RuleDefinition.id.
├── type            enum        notify | device_command | webhook | log
└── params          object      Type-specific parameters. See §6.3.
```

---

### 3.11 RuleState and RuleInstance

```
RuleState  (persisted; loaded into memory on engine start)
├── ruleId          uuid        PK. FK → RuleDefinition.id.
├── status          enum        IDLE | TRIGGERED | ACTIVE | SUPPRESSED
├── enteredAt       timestamp   When current status was entered.
├── lastEventAt     timestamp   Last event that updated this state.
├── conditionValues map         Tracked state per condition.id for windowed types.
└── lastActionAt    timestamp   When actions were last dispatched.

RuleInstance  (immutable audit record)
├── id              uuid        PK.
├── ruleId          uuid        FK → RuleDefinition.id.
├── ruleName        string      Snapshot at trigger time. Preserved if rule renamed.
├── siteId          uuid        FK → Site.id.
├── severity        enum        Snapshot at trigger time.
├── transition      enum        TRIGGERED | CLEARED | SUPPRESSED | ACKNOWLEDGED
├── triggerDeviceId uuid        Device whose event caused transition. Null for schedule_trigger.
├── triggerCapability  string   Null for schedule_trigger.
├── triggerValue    any         Null for schedule_trigger and device_health.
├── triggerTimestamp  timestamp
├── conditionSnapshot  object   Full evaluated state. Preserved for audit.
├── actionResults   object[]    One per action: {actionId, type, status, dispatchedAt, errorMessage}
├── acknowledgedAt  timestamp   Null until acknowledged.
├── acknowledgedBy  string      User ID. Null until acknowledged.
└── notes           string      Max 512 chars.
```

---

### 3.12 Entity relationship summary

```
Site (1)
├── Gateway (many)
│   ├── DeviceMap (many)
│   │   └── RegisterMap (many)
│   ├── OpcSubscription (many)
│   ├── Credential (many)        [gateway credential for platform broker auth]
│   └── GatewayEvent (many)
├── Device (many)
│   ├── DeviceProfile (1) → Capability (many)
│   ├── Credential (many)        [device credential for MQTT auth]
│   ├── CanonicalEvent (many)    [time-series, append-only]
│   └── RuleInstance (many)      [triggered by this device's events]
└── RuleDefinition (many)
    ├── Condition (1–10)         [references Device → Capability]
    ├── Action (1–5)             [may reference Device for device_command]
    ├── RuleState (1)            [runtime state]
    └── RuleInstance (many)      [history]
```

---

## 4. Gateway subsystem specification

### 4.1 Protocol adapter responsibilities

Each adapter is responsible for one protocol family. All adapters output to the same normalisation queue.

**Modbus adapter:**
- Implements poll loop per `DeviceMap.pollIntervalMs`
- Reads registers per `RegisterMap` using the specified function code
- Applies `value = (raw × scale) + offset`
- Maps `BOOL` (FC01/FC02 coil reads) to `true`/`false`
- For multi-register types (INT32, FLOAT32): applies `byteOrder` before conversion
- On bus error: logs `POLL_ERROR` GatewayEvent, retries on next poll cycle, does not crash

**OPC-UA adapter:**
- Establishes session to `OpcSubscription.serverEndpoint` with configured security
- Creates OPC-UA monitored items with `samplingIntervalMs` and deadband
- Maps `StatusCode` to platform quality: `Good → good`, `Uncertain → uncertain`, `Bad → bad`
- On session expiry: re-establishes within 30 s automatically
- On server restart: re-establishes within 30 s

**MQTT adapter (inbound, for field devices publishing to gateway):**
- Listens on configurable topic pattern: `gw/{gatewayId}/inbound/{deviceId}/{capability}`
- Accepts the same payload format as the platform telemetry topic
- Validates JSON; malformed messages dropped with log entry

**REST inbound adapter:**
- Listens on `POST /local/ingest/{deviceId}` on the gateway LAN interface
- Used by instruments that can do HTTP but not MQTT
- Same payload validation as MQTT adapter

### 4.2 Event normaliser

Converts adapter output to `CanonicalEvent`:
1. Assigns `deviceId` from adapter context
2. Assigns `capability` from register/node/topic mapping
3. Validates `value` type against profile `Capability.dataType`
4. Validates `unit` against profile capability
5. Defaults `quality = good` if not present in source
6. Assigns nanosecond-precision UTC timestamp: uses source timestamp if valid; falls back to gateway system time
7. Assigns `sourceProtocol` and `gatewayId`
8. Writes to local WAL

### 4.3 Local WAL (Write-Ahead Log)

The gateway WAL is an append-only log stored on local flash/disk.

```
WalEntry
├── sequence    uint64      Monotonically increasing. Replay uses this for ordering.
├── event       object      Serialised CanonicalEvent.
├── writtenAt   timestamp   Wall clock at write time.
└── forwarded   boolean     Set true when platform ACKs receipt.
```

**Behaviour:**
- Every normalised event is written to WAL before being forwarded
- WAL is flushed to platform over MQTT TLS (primary) or HTTPS REST (fallback)
- On ACK from platform, `forwarded = true` is marked
- On platform unreachable: events accumulate in WAL; forwarded in sequence on reconnect
- WAL max size: configurable, default 500 MB. When full: oldest `forwarded=true` entries evicted first
- WAL replay publishes to platform using original `timestamp` values — platform stores events at their original timestamps, not replay-time
- `walBufferDepth` (count of `forwarded=false` entries) is reported in HEARTBEAT GatewayEvent

### 4.4 Local rule engine

The local rule engine is a subset of the platform rule engine, restricted to rules where `gatewayLocal = true`.

**Supported condition types on gateway:** `threshold`, `rate_of_change`, `duration`
**Supported action types on gateway:** `device_command`, `log` (notify and webhook require WAN)
**Condition scope restriction:** all conditions in a gateway-local rule must reference devices on the same gateway

**Offline behaviour:** gateway-local rules evaluate and dispatch `device_command` actions even with no WAN link. This is the critical safety scenario — a valve must close when pressure spikes even if the data centre is unreachable.

**Rule sync:** platform pushes updated rule definitions to gateway over MQTT topic `gw/{gatewayId}/config/rules`. Gateway applies atomically. Sync state tracked by `RuleDefinition.updatedAt` — gateway requests full resync on reconnect.

### 4.5 Self telemetry

Gateway publishes HEARTBEAT events every 30 s to `gw/{gatewayId}/telemetry/heartbeat`. Payload:
```json
{
  "walDepth": 0,
  "cpuPercent": 12.4,
  "memPercent": 38.1,
  "diskPercent": 24.7,
  "deviceStatus": [
    {
      "deviceId": "device-uuid",
      "lastPollAt": "2026-03-14T09:12:04Z",
      "pollSuccessRate1h": 0.998,
      "lastErrorMessage": null
    }
  ],
  "firmwareVersion": "2.4.1",
  "localRulesActive": 3
}
```

### 4.6 OTA firmware updates

The platform can push firmware updates to gateways. Update process:
1. Platform publishes update manifest to `gw/{gatewayId}/config/firmware`
2. Gateway downloads firmware from platform HTTPS endpoint (authenticated)
3. Gateway verifies checksum and signature before applying
4. Gateway applies update, reboots, publishes FIRMWARE_UPDATED GatewayEvent on reconnect
5. If update fails: gateway rolls back to previous version, publishes error GatewayEvent

---

## 5. Platform ingestion and historian

### 5.1 Ingestion pipeline

```
MQTT broker receipt
       ↓
Schema validation (deviceId, capability, type, unit, timestamp)
       ↓ reject             ↓ pass
Dead-letter queue      Platform WAL write
                            ↓
                      Deduplication check (60 s window)
                            ↓ duplicate: discard
                            ↓ unique
                      Rule engine evaluation (async)
                      Quality check
                            ↓
                      Columnar time-series store
                      (SDT compression + Gorilla encoding)
```

**Throughput target:** 100,000 events/s sustained on a 3-node cluster.
**WAL write latency:** p99 < 50 ms.
**End-to-end (network receipt → queryable):** p99 < 2 s.

### 5.2 SDT compression

Applied per capability, configured in `Capability.compression`:
- Raw events always written to hot WAL first
- SDT compression applied on tiering from hot WAL to columnar cold store
- Algorithm: swinging door trending — only stores events that deviate from linear interpolation by more than `tolerance`
- `minStoreSec`: always store at least one event per interval, even within tolerance (prevents data gaps)
- Boolean and ENUM capabilities bypass SDT — every state change stored

### 5.3 Gorilla encoding

Applied at parquet block write time:
- Timestamps: delta-of-delta encoding
- FLOAT/INTEGER values: XOR encoding (Gorilla)
- STRING/ENUM: snappy compression
- Target: ≤ 15% of uncompressed size for regular-interval analog signals

---

## 6. Rule engine specification

### 6.1 Dual-engine design

| Dimension | Gateway engine | Platform engine |
|---|---|---|
| Condition types | threshold, rate_of_change, duration | All 7 types |
| Action types | device_command, log | All 4 types |
| Device scope | Single gateway | Cross-site |
| Evaluation latency | < 50 ms | < 1 s |
| Offline behaviour | Evaluates without WAN | Requires WAN |
| State persistence | Local SQLite | Distributed DB |
| Max rules | 100 per gateway | 100,000 platform-wide |

Rules with `gatewayLocal = true` are evaluated by both engines. The gateway engine acts first (low latency, offline resilience); the platform engine records the RuleInstance and dispatches notify/webhook actions.

### 6.2 Condition type specifications

#### threshold
```
params:
  operator    enum    GT | LT | GTE | LTE | EQ | NEQ
  value       float   Threshold in engineering units.

Evaluates: condition = (event.value {operator} params.value)
           AND event.quality != "bad"  [unless rule.ignoreQuality = true]
Returns UNKNOWN for bad-quality events when ignoreQuality = false.
UNKNOWN leaves rule state unchanged — does not trigger or clear.
```

#### rate_of_change
```
params:
  operator    enum    GT | LT | GTE | LTE
  value       float   Rate threshold in EU/second.
  windowSec   int     Look-back window. Min 10. Max 3600.

Evaluates: rate = (latest.value - oldest_in_window.value) / window_elapsed_seconds
           condition = (rate {operator} params.value)
Returns UNKNOWN if < 2 events exist in window.
```

#### duration
```
params:
  operator    enum    GT | LT | GTE | LTE | EQ
  value       float   Threshold value.
  durationSec int     Minimum hold time. Min 10. Max 86400.

Evaluates: threshold_met = (event.value {operator} params.value)
           If threshold_met: condition = (elapsed since first true >= durationSec)
           Else: reset timer, condition = false
```

#### multi_condition
```
params:
  subconditions  Condition[]  2–4 threshold-type subconditions. Each has its own deviceId.
                              One level deep only — subconditions cannot be multi_condition.

Evaluates: each subcondition uses last-known value for its (deviceId, capability)
           Result combined with rule.conditionLogic (AND/ANY)
```

#### event_count
```
params:
  thresholdValue  float  Value the event must exceed to be counted.
  operator        enum   GT | GTE | LT | LTE
  count           int    How many qualifying events trigger.
  windowSec       int    Time window. Min 60. Max 3600.

Evaluates: qualifying = events in last windowSec where value > thresholdValue
           condition = (len(qualifying) {operator} params.count)
```

#### device_health
```
params:
  deviceId       uuid    Target device. Null = any device in site.
  targetStatus   enum    OFFLINE | DEGRADED | ONLINE

Evaluates: condition = health_transition.newStatus == params.targetStatus
           Triggers exactly once on the transition — not on every event in that state.
```

#### schedule_trigger
```
params:
  cronExpression  string  5-field cron syntax. e.g. "0 14 * * 1-5" (Mon–Fri 14:00)
  timezone        string  IANA timezone. Overrides rule-level timezone.

Evaluates: fires when cron expression matches current time.
           No event data — only {{timestamp}}, {{site}}, {{rule}} template vars available.
```

### 6.3 Action type specifications

#### notify
```
params:
  channelIds      uuid[]   1–10 NotificationChannel IDs.
  subject         string   Max 256 chars. Supports template variables.
  body            string   Max 2048 chars. Supports template variables.
  severity        enum     Overrides rule severity for this notification. Optional.
```

#### device_command
```
params:
  deviceId        uuid    Target device. Must have writable=true capability.
  capability      string  Target capability. Must be writable.
  value           any     Value to write. Type must match capability dataType.

Dispatched via MQTT command topic for MQTT devices.
Dispatched via OPC-UA Write service for OPC-UA devices.
Refused if device credential is revoked.
Refused if capability.writable = false.
```

#### webhook
```
params:
  url             string   HTTPS only. Required.
  headers         map      Optional. Encrypted at rest.
  payloadTemplate string   JSON template. Max 4096 chars. Template vars substituted before POST.
  timeoutMs       int      Default 5000. Max 30000.

Retry policy: 3 attempts at 5 s, 30 s, 120 s backoff.
Failure does not block other actions.
```

#### log
```
params:
  message         string   Optional custom message. Template vars supported.
                           If absent, system generates: "{rule.name} {transition} on {device.name}"

Always synchronous. Always succeeds.
```

### 6.4 Template variables

Available in notify, webhook, and log action params:

| Variable | Description |
|---|---|
| `{{rule.id}}` | Rule definition UUID |
| `{{rule.name}}` | Rule name |
| `{{rule.severity}}` | INFO / WARNING / CRITICAL |
| `{{site.id}}` | Site UUID |
| `{{site.name}}` | Site name |
| `{{device.id}}` | Triggering device UUID |
| `{{device.name}}` | Device name |
| `{{device.tags.<key>}}` | Tag value, e.g. `{{device.tags.line}}` |
| `{{gateway.id}}` | Gateway UUID (if device is gateway-connected) |
| `{{gateway.name}}` | Gateway name |
| `{{capability}}` | Capability name |
| `{{value}}` | Trigger value |
| `{{unit}}` | Engineering unit |
| `{{quality}}` | Event quality |
| `{{timestamp}}` | ISO 8601 UTC trigger timestamp |
| `{{instance.id}}` | RuleInstance UUID |

### 6.5 State machine

```
IDLE ──[conditions met, rule.enabled = true]──▶ TRIGGERED
         [actions dispatched asynchronously]
TRIGGERED ──[state persisted]──▶ ACTIVE

ACTIVE ──[conditions no longer met, hysteresis satisfied]──▶ IDLE
         [CLEARED RuleInstance created]

ACTIVE ──[conditions met again within quietPeriodSec]──▶ SUPPRESSED
         [SUPPRESSED RuleInstance created, no actions dispatched]

SUPPRESSED ──[quietPeriodSec expires, conditions still met]──▶ ACTIVE
             [actions re-dispatched]
SUPPRESSED ──[conditions no longer met]──▶ IDLE
```

**Engine restart behaviour:** `RuleState` is loaded from DB on startup. No spurious triggers or clears occur — the engine resumes from the persisted state on the next incoming event.

---

## 7. Complete API specification

### 7.1 Global conventions

```
Base URL:     https://api.iiot-platform.io/v1
Auth:         Authorization: Bearer <JWT>
Format:       application/json
Timestamps:   ISO 8601 UTC nanoseconds
Pagination:   cursor-based — ?limit=50&cursor=<opaque>
Idempotency:  Idempotency-Key: <client-key> on POST (24 h window)
Versioning:   Breaking changes increment /v1 → /v2
```

All responses include `requestId` (UUID) for tracing. All error responses include `code`, `message`, and optionally `field`.

---

### 7.2 Sites API

| Method | Path | Description |
|---|---|---|
| `POST` | `/v1/sites` | Create site |
| `GET` | `/v1/sites` | List sites |
| `GET` | `/v1/sites/{siteId}` | Get site |
| `PATCH` | `/v1/sites/{siteId}` | Update site (partial) |
| `DELETE` | `/v1/sites/{siteId}` | Delete site (blocked if has devices) |
| `GET` | `/v1/sites/{siteId}/health` | Site-wide device health summary |

**POST /v1/sites — request:**
```json
{
  "name": "Chicago Plant 2",
  "timezone": "America/Chicago",
  "location": { "address": "1234 Industrial Dr, Chicago IL", "latitude": 41.878, "longitude": -87.630 }
}
```
**Response 201:** Full site object with generated `id`.

---

### 7.3 Gateways API

| Method | Path | Description |
|---|---|---|
| `POST` | `/v1/gateways` | Register gateway |
| `GET` | `/v1/gateways` | List gateways (filter by siteId) |
| `GET` | `/v1/gateways/{gatewayId}` | Get gateway |
| `PATCH` | `/v1/gateways/{gatewayId}` | Update gateway config |
| `DELETE` | `/v1/gateways/{gatewayId}` | Delete (blocked if has DeviceMaps) |
| `GET` | `/v1/gateways/{gatewayId}/status` | Live status + per-device poll health |
| `GET` | `/v1/gateways/{gatewayId}/events` | GatewayEvent history |
| `PUT` | `/v1/gateways/{gatewayId}/devicemaps` | Replace all Modbus device maps (atomic) |
| `PUT` | `/v1/gateways/{gatewayId}/opcsubscriptions` | Replace all OPC-UA subscriptions (atomic) |
| `POST` | `/v1/gateways/{gatewayId}/discover` | Browse OPC-UA address space |
| `POST` | `/v1/gateways/{gatewayId}/firmware` | Trigger OTA firmware update |

**POST /v1/gateways — request:**
```json
{
  "siteId": "site-uuid",
  "name": "Line-3 Edge Gateway",
  "localRulesEnabled": true
}
```
**Response 201:** Gateway object including `provisioningToken` (one-time, for firmware registration).

**PUT /v1/gateways/{id}/devicemaps — request:**
```json
{
  "deviceMaps": [
    {
      "deviceId": "device-uuid",
      "protocol": "MODBUS_RTU",
      "connection": { "port": "/dev/ttyUSB0", "baudRate": 9600, "parity": "NONE", "stopBits": 1, "slaveId": 3 },
      "pollIntervalMs": 5000,
      "registers": [
        { "address": 40001, "functionCode": 3, "capability": "temperature",
          "dataType": "INT16", "byteOrder": "BIG_ENDIAN", "scale": 0.1, "offset": 0.0, "unit": "degC" },
        { "address": 40003, "functionCode": 3, "capability": "pressure",
          "dataType": "FLOAT32", "byteOrder": "BIG_ENDIAN", "scale": 1.0, "offset": 0.0, "unit": "bar" }
      ]
    }
  ]
}
```

**POST /v1/gateways/{id}/discover — response:**
```json
{
  "data": {
    "nodes": [
      {
        "nodeId": "ns=2;s=Line3.HX04.OutletTemp",
        "displayName": "Outlet temperature",
        "dataType": "Double",
        "accessLevel": "CurrentRead",
        "euRangeLow": 0.0,
        "euRangeHigh": 200.0,
        "engineeringUnit": "degC"
      }
    ],
    "totalNodes": 248,
    "discoveredAt": "2026-03-14T09:00:00Z"
  }
}
```

**GET /v1/gateways/{id}/status — response:**
```json
{
  "data": {
    "status": "ONLINE",
    "lastSeenAt": "2026-03-14T09:12:00Z",
    "firmwareVersion": "2.4.1",
    "walBufferDepth": 0,
    "cpuPercent": 12.4,
    "memPercent": 38.1,
    "deviceMapStatus": [
      { "deviceId": "uuid", "lastPollAt": "...", "pollSuccessRate1h": 0.998, "lastErrorMessage": null }
    ]
  }
}
```

---

### 7.4 Device profiles API

| Method | Path | Description |
|---|---|---|
| `POST` | `/v1/profiles` | Create profile |
| `GET` | `/v1/profiles` | List profiles |
| `GET` | `/v1/profiles/{profileId}` | Get profile with capabilities |
| `PATCH` | `/v1/profiles/{profileId}` | Update profile metadata |
| `POST` | `/v1/profiles/{profileId}/capabilities` | Add capability |
| `PATCH` | `/v1/profiles/{profileId}/capabilities/{capId}` | Update capability |
| `DELETE` | `/v1/profiles/{profileId}` | Delete (blocked if in use) |

**POST /v1/profiles — request:**
```json
{
  "name": "Endress+Hauser PMC71",
  "manufacturer": "Endress+Hauser",
  "modelNumber": "PMC71",
  "capabilities": [
    {
      "name": "pressure", "displayName": "Process pressure",
      "dataType": "FLOAT", "unit": "bar",
      "euRangeLow": 0.0, "euRangeHigh": 25.0,
      "writable": false,
      "compression": { "enabled": true, "tolerance": 0.05, "minStoreSec": 300 }
    },
    {
      "name": "device_status", "displayName": "Device status",
      "dataType": "ENUM", "enumValues": ["OK", "MAINTENANCE_REQUIRED", "FAILURE"]
    }
  ]
}
```

---

### 7.5 Devices API

| Method | Path | Description |
|---|---|---|
| `POST` | `/v1/devices` | Register device |
| `GET` | `/v1/devices` | List (filter: siteId, protocol, gatewayId, tags) |
| `GET` | `/v1/devices/{deviceId}` | Get device |
| `PATCH` | `/v1/devices/{deviceId}` | Update (cannot change siteId or protocol) |
| `DELETE` | `/v1/devices/{deviceId}` | Soft-delete (events retained) |
| `GET` | `/v1/devices/{deviceId}/health` | Device health status |
| `POST` | `/v1/devices/{deviceId}/commands/{capability}` | Send command (writable caps only) |

**POST /v1/devices — request:**
```json
{
  "siteId": "site-uuid",
  "profileId": "profile-uuid",
  "gatewayId": "gateway-uuid",
  "name": "HX-04 Outlet Temp",
  "protocol": "MODBUS_RTU",
  "heartbeatSec": 30,
  "tags": { "line": "3", "asset_type": "heat_exchanger", "sap_equipment_id": "EQ-04321" }
}
```

**POST /v1/devices/{id}/commands/{capability} — request:**
```json
{
  "value": "off",
  "commandId": "cmd-uuid"
}
```
**Response 202:** `{ "commandId": "cmd-uuid", "status": "DISPATCHED", "dispatchedAt": "..." }`

**GET /v1/devices/{id}/health — response:**
```json
{
  "data": {
    "status": "ONLINE",
    "lastSeenAt": "2026-03-14T09:12:04Z",
    "lastStatusChangeAt": "2026-03-13T06:30:00Z",
    "reason": "Events received within heartbeat interval",
    "qualitySummary5m": { "good": 58, "uncertain": 2, "bad": 0 }
  }
}
```

---

### 7.6 Credentials API

| Method | Path | Description |
|---|---|---|
| `POST` | `/v1/devices/{deviceId}/credentials` | Issue device credential |
| `GET` | `/v1/devices/{deviceId}/credentials` | List (no PEM content) |
| `POST` | `/v1/devices/{deviceId}/credentials/{credId}/revoke` | Revoke |
| `POST` | `/v1/gateways/{gatewayId}/credentials` | Issue gateway credential |
| `GET` | `/v1/gateways/{gatewayId}/credentials` | List gateway credentials |
| `POST` | `/v1/gateways/{gatewayId}/credentials/{credId}/revoke` | Revoke gateway credential |

**POST /v1/devices/{id}/credentials — request:**
```json
{ "type": "CLIENT_CERTIFICATE", "ttlDays": 365 }
```
**Response 201:**
```json
{
  "data": {
    "id": "cred-uuid", "status": "ACTIVE", "expiresAt": "2027-03-14T09:00:00Z",
    "thumbprint": "sha256:abc123",
    "certificatePem": "-----BEGIN CERTIFICATE-----\n...",
    "privateKeyPem": "-----BEGIN PRIVATE KEY-----\n...",
    "caCertPem": "-----BEGIN CERTIFICATE-----\n..."
  }
}
```
> PEM content returned exactly once. Store immediately.

**POST /v1/.../credentials/{id}/revoke — request:**
```json
{ "gracePeriodSec": 60, "reason": "Scheduled quarterly rotation" }
```

---

### 7.7 Telemetry ingestion API (REST devices)

| Method | Path | Description |
|---|---|---|
| `POST` | `/v1/ingest/{deviceId}` | Single event |
| `POST` | `/v1/ingest/{deviceId}/batch` | Batch up to 1,000 events |

**POST /v1/ingest/{deviceId} — request:**
```json
{
  "capability": "temperature",
  "value": 84.3,
  "unit": "degC",
  "quality": "good",
  "timestamp": "2026-03-14T09:12:04.231847000Z"
}
```
**Response 202:** `{ "eventId": "uuid", "accepted": true }`

**POST /v1/ingest/{deviceId}/batch — response 207:**
```json
{
  "accepted": 2, "rejected": 0,
  "results": [
    { "index": 0, "status": 202, "eventId": "uuid-1" },
    { "index": 1, "status": 202, "eventId": "uuid-2" }
  ]
}
```

---

### 7.8 Time-series query API

| Method | Path | Description |
|---|---|---|
| `GET` | `/v1/data/{deviceId}/{capability}` | Query time range |
| `GET` | `/v1/data/{deviceId}/{capability}/latest` | Most recent event |
| `GET` | `/v1/data/{deviceId}/{capability}/stats` | Min/max/mean/stddev over range |
| `POST` | `/v1/data/export` | Async export (multi-device, long range) |
| `GET` | `/v1/data/export/{exportId}` | Poll export status and download URL |

**GET /v1/data/{deviceId}/{capability} — query params:**
- `from` — ISO 8601 UTC (required)
- `to` — ISO 8601 UTC (required)
- `resolution` — `raw | 1s | 10s | 1m | 5m | 15m | 1h | 8h | 1d` (default: `raw`)
- `quality` — `good | uncertain | bad | all` (default: `all`)
- `limit` — max events for raw (default 10,000, max 100,000)
- `precision` — `standard` (6 sig figs) | `full` (IEEE 754)

**Response 200 — raw:**
```json
{
  "data": {
    "deviceId": "uuid", "capability": "temperature", "unit": "degC",
    "resolution": "raw", "count": 720,
    "events": [
      { "timestamp": "2026-03-14T08:00:04.231847000Z", "value": 84.3, "quality": "good" }
    ]
  }
}
```

**Response 200 — bucketed (e.g. resolution=1m):**
```json
{
  "data": {
    "buckets": [
      {
        "timestamp": "2026-03-14T08:00:00Z",
        "mean": 84.31, "min": 83.90, "max": 84.80, "count": 12,
        "qualityDistribution": { "good": 12, "uncertain": 0, "bad": 0 }
      }
    ]
  }
}
```

**Limits:**
- `resolution=raw` and span > 24 h → `400 ERR_RAW_RANGE_TOO_LARGE`
- `from >= to` → `400 ERR_INVALID_TIME_RANGE`

---

### 7.9 Rules API

| Method | Path | Description |
|---|---|---|
| `POST` | `/v1/rules` | Create rule definition |
| `GET` | `/v1/rules` | List (filter: siteId, severity, enabled, conditionType, deviceId) |
| `GET` | `/v1/rules/{ruleId}` | Get rule with conditions and actions |
| `PATCH` | `/v1/rules/{ruleId}` | Update rule (conditions/actions replaced atomically) |
| `DELETE` | `/v1/rules/{ruleId}` | Soft-delete (instances retained) |
| `POST` | `/v1/rules/{ruleId}/enable` | Enable |
| `POST` | `/v1/rules/{ruleId}/disable` | Disable immediately |
| `POST` | `/v1/rules/{ruleId}/simulate` | Simulate against historical data (read-only) |
| `POST` | `/v1/rules/validate` | Validate without creating |
| `GET` | `/v1/rules/instances` | List instances (filter: siteId, ruleId, transition, severity, deviceId) |
| `GET` | `/v1/rules/instances/active` | All currently ACTIVE/SUPPRESSED rules |
| `GET` | `/v1/rules/instances/{instanceId}` | Get instance with conditionSnapshot |
| `POST` | `/v1/rules/instances/{instanceId}/acknowledge` | Acknowledge |

**POST /v1/rules — request:**
```json
{
  "siteId": "site-uuid",
  "name": "HX-04 pressure interlock — close valve",
  "severity": "CRITICAL",
  "conditionLogic": "AND",
  "gatewayLocal": true,
  "conditions": [
    {
      "type": "threshold",
      "deviceId": "pressure-sensor-uuid",
      "capability": "pressure",
      "params": { "operator": "GT", "value": 14.5 }
    }
  ],
  "actions": [
    {
      "type": "device_command",
      "params": { "deviceId": "inlet-valve-uuid", "capability": "switch", "value": "off" }
    },
    {
      "type": "notify",
      "params": {
        "channelIds": ["ops-channel-uuid"],
        "subject": "CRITICAL: {{rule.name}} — {{device.name}}",
        "body": "Pressure = {{value}} {{unit}} at {{timestamp}}. Inlet valve closed automatically."
      }
    }
  ],
  "hysteresis": { "type": "ABSOLUTE", "value": 1.0 },
  "quietPeriodSec": 0
}
```

**POST /v1/rules/{id}/simulate — request:**
```json
{ "from": "2026-03-13T06:00:00Z", "to": "2026-03-13T22:00:00Z" }
```
**Response 200:**
```json
{
  "data": {
    "wouldHaveTriggered": 2,
    "wouldHaveCleared": 2,
    "actionsWouldDispatch": false,
    "triggers": [
      {
        "at": "2026-03-13T08:47:12Z",
        "deviceId": "uuid",
        "capability": "pressure",
        "value": 14.9,
        "conditionResults": [
          { "conditionId": "cond-uuid", "type": "threshold", "result": true, "evaluatedValue": 14.9 }
        ]
      }
    ]
  }
}
```

---

### 7.10 Health API

| Method | Path | Description |
|---|---|---|
| `GET` | `/v1/sites/{siteId}/health` | Site-wide summary (all device statuses) |
| `GET` | `/v1/devices/{deviceId}/health` | Single device health |
| `GET` | `/v1/gateways/{gatewayId}/health` | Gateway health + per-device poll stats |

**GET /v1/sites/{siteId}/health — response:**
```json
{
  "data": {
    "summary": { "total": 48, "online": 45, "offline": 2, "degraded": 1 },
    "devices": [
      { "deviceId": "uuid", "name": "HX-04 Outlet Temp", "status": "ONLINE", "lastSeenAt": "..." },
      { "deviceId": "uuid", "name": "Valve-07 State", "status": "OFFLINE", "lastSeenAt": "..." }
    ]
  }
}
```

---

## 8. MQTT topic and payload contracts

### 8.1 Gateway ↔ Platform topics

| Direction | Topic | Purpose |
|---|---|---|
| GW → Platform | `gw/{gatewayId}/telemetry/{deviceId}/{capability}` | Device telemetry |
| GW → Platform | `gw/{gatewayId}/telemetry/heartbeat` | Gateway heartbeat |
| GW → Platform | `gw/{gatewayId}/events` | GatewayEvent log |
| GW → Platform | `gw/{gatewayId}/status` | Gateway LWT (online/offline) |
| Platform → GW | `gw/{gatewayId}/config/rules` | Rule definition sync |
| Platform → GW | `gw/{gatewayId}/config/devicemaps` | Device map push |
| Platform → GW | `gw/{gatewayId}/commands/{deviceId}/{capability}` | Device command via gateway |
| Platform → GW | `gw/{gatewayId}/config/firmware` | OTA update manifest |

### 8.2 Direct MQTT device topics

| Direction | Topic | Purpose |
|---|---|---|
| Device → Platform | `iiot/{siteId}/{deviceId}/telemetry/{capability}` | Device telemetry |
| Device → Platform | `iiot/{siteId}/{deviceId}/status` | Device LWT |
| Platform → Device | `iiot/{siteId}/{deviceId}/commands/{capability}` | Command |

### 8.3 Telemetry payload (device → broker)

```json
{
  "value": 84.3,
  "unit": "degC",
  "quality": "good",
  "timestamp": "2026-03-14T09:12:04.231847000Z"
}
```
Required: `value`, `unit`, `timestamp`. Optional: `quality` (defaults to `good`).

### 8.4 Command payload (platform → device)

```json
{
  "command": "set",
  "value": "off",
  "commandId": "cmd-uuid",
  "timestamp": "2026-03-14T09:15:00.000000000Z"
}
```

Device acknowledges by publishing updated state to its telemetry topic, optionally including `"meta": {"commandId": "cmd-uuid"}`.

### 8.5 LWT configuration

Every connected entity (gateway or direct MQTT device) must:
1. Set Last Will and Testament to `{"status":"offline","timestamp":"..."}` retained on the status topic before connecting
2. Publish `{"status":"online","timestamp":"..."}` retained on the status topic immediately after successful connection

---

## 9. Performance SLAs

All SLAs are contractual and CI gate-enforced via `check_perf_gate.py`.

### 9.1 Gateway

| Metric | SLA |
|---|---|
| Event normalisation latency (field protocol → WAL write) | p99 < 10 ms |
| Local rule evaluation (single event, single rule) | p99 < 5 ms |
| Local rule evaluation throughput | 1,000 rules/s per gateway |
| WAL replay rate (reconnect after offline) | ≥ 10,000 events/s |
| Gateway cold-start to first event forwarded | < 30 s |
| OPC-UA session re-establishment after server restart | < 30 s |
| Modbus bus error recovery to resumed polling | < 5 s |

### 9.2 Ingestion (platform)

| Metric | SLA |
|---|---|
| Sustained ingest throughput | 100,000 events/s (3-node cluster) |
| WAL write latency | p99 < 50 ms |
| End-to-end (publish → queryable) | p99 < 2 s |
| Broker concurrent connections | 50,000 gateways + devices |

### 9.3 Rule engine (platform)

| Metric | SLA |
|---|---|
| Rule evaluation throughput | 10,000 rules/s |
| Rule trigger → action dispatch start | p99 < 100 ms |
| Rule trigger → notify delivered | p99 < 2 s |
| Rule trigger → device_command delivered | p99 < 500 ms |
| Rule trigger → webhook dispatched | p99 < 1 s |
| Engine cold-start (10,000 rules) | < 30 s |

### 9.4 API

| Metric | SLA |
|---|---|
| Device/gateway registration | p99 < 300 ms |
| Credential issuance | p99 < 500 ms |
| Credential revocation propagation to broker | < 60 s |
| Raw query, 1 device, 1 capability, 24 h | p99 < 2 s |
| Bucketed query (1 min), 30-day span | p99 < 3 s |
| Latest event query | p99 < 100 ms |
| Site health summary (50 devices) | p99 < 200 ms |
| Rule simulate API (7-day window) | p99 < 10 s |

### 9.5 Availability

| Metric | SLA |
|---|---|
| Platform uptime | 99.9% monthly |
| Ingestion path availability (WAL survives restart) | 99.95% |
| Planned maintenance window | < 30 min/month, off-shift only |
| Gateway offline → events recovered on reconnect | 100% (within WAL capacity) |

---

## 10. Error catalogue

### 10.1 Site errors

| Code | HTTP | Description |
|---|---|---|
| `ERR_SITE_NOT_FOUND` | 404 | Site UUID does not exist |
| `ERR_SITE_EXISTS` | 409 | Site name already taken |
| `ERR_SITE_HAS_DEVICES` | 409 | Cannot delete — has associated devices |
| `ERR_INVALID_TIMEZONE` | 422 | Not a valid IANA timezone string |

### 10.2 Gateway errors

| Code | HTTP | Description |
|---|---|---|
| `ERR_GATEWAY_NOT_FOUND` | 404 | Gateway UUID does not exist |
| `ERR_GATEWAY_EXISTS` | 409 | Gateway name already exists in site |
| `ERR_GATEWAY_HAS_DEVICES` | 409 | Cannot delete — has active DeviceMaps |
| `ERR_BYTEORDER_REQUIRED` | 422 | INT32/UINT32/FLOAT32 register missing byteOrder |
| `ERR_INVALID_FUNCTION_CODE` | 422 | functionCode not in {1,2,3,4,5,6,16} |
| `ERR_INVALID_POLL_INTERVAL` | 422 | pollIntervalMs outside 200–3,600,000 |
| `ERR_OPCUA_UNREACHABLE` | 503 | Cannot connect to OPC-UA server |
| `ERR_OPCUA_CERT_UNTRUSTED` | 502 | Connector cert rejected by OPC-UA server |
| `ERR_OPCUA_WRITE_DENIED` | 502 | OPC-UA node lacks CurrentWrite access |

### 10.3 Device errors

| Code | HTTP | Description |
|---|---|---|
| `ERR_DEVICE_NOT_FOUND` | 404 | Device UUID does not exist |
| `ERR_DEVICE_EXISTS` | 409 | (name, siteId) combination already registered |
| `ERR_FIELD_IMMUTABLE` | 422 | Attempt to change siteId or protocol |
| `ERR_GATEWAY_REQUIRED` | 422 | Modbus/OPC-UA protocol requires gatewayId |
| `ERR_COMMAND_NOT_WRITABLE` | 422 | Capability has writable=false |
| `ERR_DEVICE_IN_USE_BY_RULE` | 409 | Device referenced in rule condition or action |

### 10.4 Event / ingestion errors

| Code | HTTP | Description |
|---|---|---|
| `ERR_UNKNOWN_CAPABILITY` | 422 | Capability not in device's profile |
| `ERR_TYPE_MISMATCH` | 422 | Value type does not match capability dataType |
| `ERR_UNIT_MISMATCH` | 422 | Event unit does not match profile capability unit |
| `ERR_UNIT_REQUIRED` | 422 | FLOAT/INTEGER capability missing unit |
| `ERR_UNIT_LOCKED` | 422 | Cannot change unit after events exist |
| `ERR_FUTURE_TIMESTAMP` | 422 | Timestamp > 30 s ahead of server UTC |
| `ERR_TIMESTAMP_TOO_OLD` | 422 | Timestamp > 5 years in the past |
| `ERR_BATCH_TOO_LARGE` | 400 | Batch exceeds 1,000 events |

### 10.5 Rule errors

| Code | HTTP | Description |
|---|---|---|
| `ERR_RULE_NOT_FOUND` | 404 | Rule UUID does not exist |
| `ERR_RULE_EXISTS` | 409 | Rule name already exists in site |
| `ERR_CONDITION_DEVICE_NOT_FOUND` | 422 | Condition deviceId not in rule's siteId |
| `ERR_CONDITION_CAPABILITY_NOT_FOUND` | 422 | Condition capability not in device's profile |
| `ERR_ACTION_DEVICE_NOT_WRITABLE` | 422 | device_command targets non-writable capability |
| `ERR_WEBHOOK_NOT_HTTPS` | 422 | Webhook URL must use HTTPS |
| `ERR_WEBHOOK_TEMPLATE_INVALID` | 422 | Template does not produce valid JSON |
| `ERR_CRON_INVALID` | 422 | Invalid 5-field cron expression |
| `ERR_TOO_MANY_CONDITIONS` | 422 | Rule exceeds 10 conditions |
| `ERR_TOO_MANY_ACTIONS` | 422 | Rule exceeds 5 actions |
| `ERR_GATEWAY_LOCAL_UNSUPPORTED_TYPE` | 422 | gatewayLocal=true with unsupported condition type |
| `ERR_SIMULATE_WINDOW_TOO_LARGE` | 422 | Simulation window exceeds 7 days |
| `ERR_INSTANCE_ALREADY_ACKNOWLEDGED` | 409 | Instance already acknowledged |

### 10.6 Credential errors

| Code | HTTP | Description |
|---|---|---|
| `ERR_CREDENTIAL_NOT_FOUND` | 404 | Credential UUID does not exist |
| `ERR_CREDENTIAL_ALREADY_REVOKED` | 409 | Credential already revoked |
| `ERR_CREDENTIAL_EXPIRED` | 422 | Requested TTL exceeds 3-year maximum |

---

## 11. Security model

### 11.1 Transport

| Path | Protocol | Minimum |
|---|---|---|
| Device/Gateway → MQTT Broker | TLS | 1.2 (1.3 preferred) |
| Device/Gateway → REST API | HTTPS | TLS 1.2 |
| Gateway internal LAN (field devices) | Per-protocol | OPC-UA: Sign+Encrypt recommended |
| Platform internal services | mTLS | 1.2 |

### 11.2 Authentication tiers

| Entity | Auth method |
|---|---|
| MQTT gateway | Client certificate (mTLS) issued per gateway |
| MQTT direct device | Client certificate or username/password over TLS |
| REST API client | Bearer JWT (1 h TTL, refresh via `/v1/auth/token/refresh`) |
| OPC-UA connector (gateway) | Server-trusted X.509 certificate per gateway |

### 11.3 Credential lifecycle rules

1. `certificatePem` and `privateKeyPem` returned once (on creation), never retrievable again
2. `password` returned once (on creation), never retrievable again
3. Revocation propagates to broker within 60 s of `POST .../revoke`
4. Grace period on rotation: old credential valid for up to `gracePeriodSec` (max 3,600) after new credential issued
5. All credential operations logged to immutable audit trail

### 11.4 Rule engine security boundaries

1. `device_command` actions refused if target device credential is revoked
2. `webhook` actions must use HTTPS — HTTP URLs rejected at rule creation time
3. `gatewayLocal=true` rules restricted to condition types supported by gateway engine; rejected at creation if unsupported type used
4. Template variable injection: template values are escaped before substitution — no arbitrary code execution

---

## 12. Acceptance criteria

### 12.1 Gateway connectivity

- [ ] Modbus RTU device polled at configured interval; scaled engineering value appears as `CanonicalEvent` within 2× poll interval
- [ ] FLOAT32/INT32 register with incorrect `byteOrder` produces obviously wrong value — detected in simulation before deploy
- [ ] OPC-UA connector re-establishes session within 30 s after server restart
- [ ] OPC-UA `Bad` StatusCode produces event with `quality=bad`; does not trigger threshold rule
- [ ] MQTT direct device LWT `offline` triggers device health transition to OFFLINE within 10 s
- [ ] REST device POST produces `CanonicalEvent` within 2 s
- [ ] Gateway WAL buffers events during 5-minute WAN outage; all events delivered in order on reconnect
- [ ] Gateway local rule evaluates and dispatches `device_command` during WAN outage

### 12.2 Ingestion and historian

- [ ] 100,000 events/s sustained for 60 s — zero data loss, WAL p99 < 50 ms
- [ ] Duplicate event (same deviceId + capability + timestamp) silently deduplicated — stored once
- [ ] Event with `timestamp` 60 s in future rejected — dead-letter queue entry created
- [ ] SDT-compressed signal reconstructed within ±tolerance of original at all timestamps
- [ ] Gorilla-encoded block ≤ 15% of uncompressed equivalent
- [ ] WAL replay inserts events at original timestamps — not replay-time timestamps

### 12.3 Rule engine

- [ ] Threshold rule fires within 1 s of threshold breach
- [ ] `multi_condition` rule only triggers when all subconditions simultaneously true
- [ ] `duration` rule does not trigger until condition held for full `durationSec`
- [ ] `duration` timer resets if condition becomes false mid-window
- [ ] `gatewayLocal=true` rule triggers `device_command` during WAN outage
- [ ] `bad`-quality event leaves rule state unchanged (no trigger, no clear)
- [ ] Engine restart: no spurious triggers or clears on next event after restart
- [ ] Simulate API: result matches live evaluation for same window (within SDT tolerance)
- [ ] Simulate API: zero actions dispatched, zero RuleInstances created

### 12.4 API correctness

- [ ] `PUT /v1/gateways/{id}/devicemaps` rejects FLOAT32 register without `byteOrder` — `ERR_BYTEORDER_REQUIRED`
- [ ] `POST /v1/rules` rejects `gatewayLocal=true` rule with `multi_condition` — `ERR_GATEWAY_LOCAL_UNSUPPORTED_TYPE`
- [ ] `POST /v1/devices/{id}/commands/{cap}` rejected when `capability.writable=false` — `ERR_COMMAND_NOT_WRITABLE`
- [ ] Credential PEM content absent from all GET responses — only in creation response
- [ ] Revoked credential refused by broker within 60 s
- [ ] Paginated list endpoints return correct `totalCount` and `nextCursor`
- [ ] Idempotency key prevents duplicate device creation within 24 h

### 12.5 Factory operational non-negotiables

- [ ] No alarm (rule trigger) from a device with `quality=bad` — sensor fault does not generate false positive
- [ ] No alarm re-fires on platform restart — existing ACTIVE states loaded from DB
- [ ] Device health transitions ONLINE → OFFLINE detected within 2× heartbeatSec + 10 s
- [ ] Site health summary shows correct counts for a site with 50 devices in < 200 ms
- [ ] A process engineer with no coding experience can create a rule via API JSON in under 15 minutes using the documentation

---

*End of specification*
