// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! The Rooms tab (design/screens-patch.js #rooms): the house's devices grouped by room, a tab per
//! room, the chosen room's name and summary and a tile per device.
//!
//! The room is the house's (the Matter bundle keeps it, MatterEndpoint.room); a device without
//! one goes where the panel's own word for its kind of device puts it. The tiles show what the
//! devices report; a tile's control gives the command for its device (`RoomEvent::Command`),
//! and a control with a command in flight keeps what the finger set until the device answered
//! or PENDING passed, as the dashboard's tiles do.
//!
//! The module needs neither harry nor the catalog: the screen binder hands it the devices as
//! `RoomEndpoint`s (devices.rs `room_endpoints`), actions.rs turns its commands into
//! MatterCommands.

use everyware_ui::gesture::Gesture;
use everyware_ui::symbol::SymbolIcon;
use everyware_ui::tabs::Tabs;
use everyware_ui::tile::{Tile, TileEvent, TileKind, TileSize};
use std::time::{Duration, Instant};

/// The most room tabs (#tabs has 2 to 4) and tiles of a room (the design's slots: wide tiles,
/// two in a row, three rows).
pub const MAX_ROOMS: usize = 4;
pub const MAX_TILES: usize = 6;
/// How long a sent command keeps the device's reports off its tile at most (the Matter bundle
/// answers a command within 20 s).
pub const PENDING: Duration = Duration::from_secs(25);
/// The thermostat's setpoint range when the device gives none.
const SETPOINT: (f32, f32) = (7.0, 30.0);
/// The fan's modes on its tile, as the dashboard's fan.
pub const FAN_MODES: [&str; 3] = ["Low", "Med", "High"];

/// Matter device types (Matter Device Library) the panel knows.
pub const ON_OFF_LIGHT: u32 = 0x0100;
pub const DIMMABLE_LIGHT: u32 = 0x0101;
pub const THERMOSTAT: u32 = 0x0301;
pub const FAN: u32 = 0x002B;
pub const HUMIDITY_SENSOR: u32 = 0x0307;
pub const PLUG: u32 = 0x010A;
pub const WINDOW_COVERING: u32 = 0x0202;
pub const CONTACT_SENSOR: u32 = 0x0015;
pub const WATER_LEAK_DETECTOR: u32 = 0x0043;
pub const TEMPERATURE_SENSOR: u32 = 0x0302;

/// A device of the house as the Rooms tab needs it: one endpoint of a node.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoomEndpoint {
    pub node_id: u64,
    pub endpoint: u32,
    pub device_type: u32,
    /// The house's name for it; empty: none.
    pub name: String,
    /// The house's room for it; empty: none.
    pub room: String,
    pub online: bool,
    /// On/Off.
    pub on: Option<bool>,
    /// Level Control, 0..100 (the cluster's 1..254 scaled).
    pub level: Option<f32>,
    /// Thermostat: the heating setpoint and the room's temperature.
    pub setpoint_c: Option<f32>,
    pub local_c: Option<f32>,
    pub setpoint_limits: Option<(f32, f32)>,
    /// Relative Humidity Measurement.
    pub humidity: Option<f32>,
    /// Fan Control's mode ("Low", "Medium", "High" ...).
    pub fan_mode: Option<String>,
    /// The modes the fan offers ("OffLowMedHigh" ...); empty: it does not say.
    pub fan_sequence: String,
    /// Window Covering: how far it is closed, 0..100, and whether it moves.
    pub closed_percent: Option<f32>,
    pub moving: bool,
    /// Boolean State: a contact sensor's contact (closed), a leak detector's leak.
    pub boolean_state: Option<bool>,
    /// Temperature Measurement.
    pub temperature_c: Option<f32>,
    /// Electrical Power Measurement, watts.
    pub power_w: Option<f32>,
}

impl RoomEndpoint {
    pub fn key(&self) -> (u64, u32) {
        (self.node_id, self.endpoint)
    }

    /// The room the device is in: the house's, else the panel's word for its kind.
    pub fn room_name(&self) -> String {
        let room = self.room.trim();
        if room.is_empty() {
            default_room(self.device_type).to_string()
        } else {
            room.to_string()
        }
    }

    /// The tile's kind: the control, a reading for a sensor; None for a device the panel does
    /// not know.
    fn kind(&self) -> Option<TileKind> {
        match self.device_type {
            ON_OFF_LIGHT | PLUG => Some(TileKind::Toggle),
            DIMMABLE_LIGHT | WINDOW_COVERING => Some(TileKind::Slider),
            THERMOSTAT => Some(TileKind::Stepper),
            FAN => Some(TileKind::Segmented),
            CONTACT_SENSOR | WATER_LEAK_DETECTOR | TEMPERATURE_SENSOR | HUMIDITY_SENSOR => Some(TileKind::Info),
            _ => None,
        }
    }

    /// The covering's tile shows how far it is open (the slider: 100 is open).
    fn open_percent(&self) -> Option<f32> {
        self.closed_percent.map(|c| (100.0 - c).clamp(0.0, 100.0))
    }

    fn is_light(&self) -> bool {
        matches!(self.device_type, ON_OFF_LIGHT | DIMMABLE_LIGHT)
    }

    /// Counted in "N of M on": lights, plugs and fans; a thermostat or a sensor is never "on".
    fn is_switchable(&self) -> bool {
        self.is_light() || matches!(self.device_type, PLUG | FAN)
    }

    /// A fan runs while it reports a mode other than off.
    fn is_on(&self) -> bool {
        match self.device_type {
            FAN => self.fan_mode.as_deref().is_some_and(|m| !m.eq_ignore_ascii_case("off")),
            _ => self.on == Some(true),
        }
    }
}

/// Where a device without a room of the house goes: the rooms the panel's dashboard names its
/// devices by.
pub fn default_room(device_type: u32) -> &'static str {
    match device_type {
        THERMOSTAT | HUMIDITY_SENSOR | TEMPERATURE_SENSOR | WINDOW_COVERING => "Living room",
        ON_OFF_LIGHT | CONTACT_SENSOR | WATER_LEAK_DETECTOR => "Entryway",
        DIMMABLE_LIGHT => "Bedroom",
        FAN | PLUG => "Office",
        _ => "Other",
    }
}

/// A device's name while the house gave it none.
pub(crate) fn default_name(device_type: u32) -> &'static str {
    match device_type {
        ON_OFF_LIGHT => "Light",
        DIMMABLE_LIGHT => "Dimmable light",
        THERMOSTAT => "Thermostat",
        FAN => "Fan",
        HUMIDITY_SENSOR => "Humidity",
        PLUG => "Plug",
        WINDOW_COVERING => "Blinds",
        CONTACT_SENSOR => "Door",
        WATER_LEAK_DETECTOR => "Leak sensor",
        TEMPERATURE_SENSOR => "Temperature",
        _ => "Device",
    }
}

/// The tile's symbol: the kind of device.
fn symbol(device_type: u32) -> SymbolIcon {
    match device_type {
        ON_OFF_LIGHT | DIMMABLE_LIGHT => SymbolIcon::Lightbulb,
        FAN => SymbolIcon::Fan,
        THERMOSTAT | TEMPERATURE_SENSOR => SymbolIcon::Thermometer,
        HUMIDITY_SENSOR | WATER_LEAK_DETECTOR => SymbolIcon::Droplets,
        PLUG => SymbolIcon::Plug,
        WINDOW_COVERING => SymbolIcon::Blinds,
        CONTACT_SENSOR => SymbolIcon::DoorOpen,
        _ => SymbolIcon::House,
    }
}

/// What a sensor is, under its name.
fn sensor_word(device_type: u32) -> &'static str {
    match device_type {
        CONTACT_SENSOR => "Contact sensor",
        WATER_LEAK_DETECTOR => "Water leak",
        TEMPERATURE_SENSOR => "Temperature sensor",
        HUMIDITY_SENSOR => "Humidity sensor",
        _ => "Sensor",
    }
}

/// A sensor's reading as its tile shows it; "—" while it has none.
fn reading(e: &RoomEndpoint) -> String {
    let reading = match e.device_type {
        CONTACT_SENSOR => e.boolean_state.map(|closed| if closed { "Closed" } else { "Open" }.to_string()),
        WATER_LEAK_DETECTOR => e.boolean_state.map(|leak| if leak { "Leak" } else { "Dry" }.to_string()),
        TEMPERATURE_SENSOR => e.temperature_c.map(|c| format!("{c:.1}°")),
        HUMIDITY_SENSOR => e.humidity.map(|h| format!("{h:.0} %")),
        _ => None,
    };
    reading.unwrap_or_else(|| "—".to_string())
}

fn degrees(c: f32) -> String {
    format!("{c:.0}°")
}

/// A tile for the device as it reports itself; None for a device without a tile.
fn tile_of(e: &RoomEndpoint) -> Option<Tile> {
    let kind = e.kind()?;
    let title = if e.name.trim().is_empty() { default_name(e.device_type).to_string() } else { e.name.trim().to_string() };
    let on = e.on.unwrap_or(false);
    let (subtitle, value) = match kind {
        TileKind::Toggle if e.device_type == PLUG => {
            let draw = e.power_w.filter(|_| on).map_or_else(|| "Plug".to_string(), |w| format!("Plug · {w:.0} W"));
            (draw, if on { "On" } else { "Off" }.to_string())
        }
        TileKind::Toggle => ("On/off light".to_string(), if on { "On" } else { "Off" }.to_string()),
        TileKind::Slider if e.device_type == WINDOW_COVERING => {
            // an unnamed covering is titled "Blinds" already: its value alone says how far it is open
            let state = if e.moving { "Moving" } else if e.name.trim().is_empty() { "" } else { "Blinds" };
            (state.to_string(), e.open_percent().map_or_else(|| "—".to_string(), open_label))
        }
        TileKind::Info => (sensor_word(e.device_type).to_string(), reading(e)),
        TileKind::Slider => {
            let percent = if on { e.level.unwrap_or(0.0).round() } else { 0.0 };
            (format!("{} · dimmable", if on { "On" } else { "Off" }), format!("{percent} %"))
        }
        TileKind::Stepper => {
            let state = e.local_c.map_or_else(|| "Thermostat".to_string(), |c| format!("{c:.1}° now"));
            (state, e.setpoint_c.map_or_else(|| "—".to_string(), degrees))
        }
        _ => ("Fan".to_string(), fan_label(e.fan_mode.as_deref()).unwrap_or("—").to_string()),
    };
    let subtitle = if e.online { subtitle } else { "Offline".to_string() };
    let mut tile = Tile::new(kind, symbol(e.device_type), title, subtitle).value(value).sized(TileSize::Wide);
    tile.toggle.set(on);
    tile.slider.value = match e.device_type {
        WINDOW_COVERING => e.open_percent().unwrap_or(0.0),
        _ if on => e.level.unwrap_or(0.0),
        _ => 0.0,
    };
    if kind == TileKind::Segmented {
        tile.segmented = everyware_ui::segmented::Segmented::new(FAN_MODES);
        if let Some(i) = fan_label(e.fan_mode.as_deref()).and_then(|l| FAN_MODES.iter().position(|m| *m == l)) {
            tile.segmented.select(i);
        }
    }
    tile.press.enabled = e.online;
    Some(tile)
}

/// "60 % open", the covering's value.
fn open_label(open: f32) -> String {
    format!("{} % open", open.round())
}

/// The fan's mode as its tile names it ("Medium" is "Med").
fn fan_label(mode: Option<&str>) -> Option<&'static str> {
    match mode? {
        "Low" => Some("Low"),
        "Medium" | "Med" => Some("Med"),
        "High" => Some("High"),
        _ => None,
    }
}

/// The tile slot of a node harry reports (`#rooms/tile-<i>`, 1-based, or a part inside it) as
/// its 0-based index; None for another node or a slot the design does not have.
pub fn tile_index(node: &str) -> Option<usize> {
    let rest = node.strip_prefix("#rooms/tile-")?;
    let i = rest.split('/').next()?.parse::<usize>().ok()?.checked_sub(1)?;
    (i < MAX_TILES).then_some(i)
}

/// A device on the Rooms tab: what it reports and its tile.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomDevice {
    pub device: RoomEndpoint,
    pub tile: Tile,
    /// The setpoint the last step sent while its command is in flight: the next step goes on
    /// from it, not from the device's older report.
    pub pending_setpoint: Option<f32>,
}

/// A room and its devices, in the order the bundle reports them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Room {
    pub name: String,
    /// The devices with a tile (at most MAX_TILES).
    pub devices: Vec<RoomDevice>,
    /// Every device of the room, sensors too: the summary reads them.
    pub all: Vec<RoomEndpoint>,
}

impl Room {
    /// "Leak · 21° · 46 % · 2 of 3 on · 1 open": a leak first, the room's temperature and
    /// humidity when a device reports them, how many of its lights, plugs and fans are on and how many of its
    /// doors and windows are open.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if self.all.iter().any(|e| e.device_type == WATER_LEAK_DETECTOR && e.boolean_state == Some(true)) {
            parts.push("Leak".to_string());
        }
        if let Some(c) = self.all.iter().find_map(|e| e.local_c).or_else(|| self.all.iter().find_map(|e| e.temperature_c)) {
            parts.push(degrees(c));
        }
        if let Some(h) = self.all.iter().find_map(|e| e.humidity) {
            parts.push(format!("{h:.0} %"));
        }
        let switchable: Vec<&RoomEndpoint> = self.all.iter().filter(|e| e.is_switchable()).collect();
        if !switchable.is_empty() {
            let on = switchable.iter().filter(|e| e.is_on()).count();
            parts.push(format!("{on} of {} on", switchable.len()));
        }
        let open = self.all.iter().filter(|e| e.device_type == CONTACT_SENSOR && e.boolean_state == Some(false)).count();
        if open > 0 {
            parts.push(format!("{open} open"));
        }
        if parts.is_empty() {
            if self.all.is_empty() { "No devices" } else { "Nothing to report" }.to_string()
        } else {
            parts.join(" · ")
        }
    }
}

/// What a gesture on the Rooms tab asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum RoomEvent {
    /// A command for a device.
    Command(RoomCommand),
    /// A tap on a tile's card: open this device.
    Open { node_id: u64, endpoint: u32 },
}

/// A device's command, as MatterService has it.
#[derive(Clone, Debug, PartialEq)]
pub enum RoomCommand {
    OnOff { node_id: u64, endpoint: u32, on: bool },
    /// 1..254.
    Level { node_id: u64, endpoint: u32, level: u32 },
    Setpoint { node_id: u64, endpoint: u32, celsius: f32 },
    /// "Low", "Medium", "High".
    FanMode { node_id: u64, endpoint: u32, mode: String },
    /// A window covering to this much closed, 0..100 (0 is open, 100 closed: Open and Close,
    /// which a covering without a position takes too).
    Cover { node_id: u64, endpoint: u32, closed_percent: u32 },
}

impl RoomCommand {
    pub fn target(&self) -> (u64, u32) {
        match self {
            RoomCommand::OnOff { node_id, endpoint, .. }
            | RoomCommand::Level { node_id, endpoint, .. }
            | RoomCommand::Setpoint { node_id, endpoint, .. }
            | RoomCommand::FanMode { node_id, endpoint, .. }
            | RoomCommand::Cover { node_id, endpoint, .. } => (*node_id, *endpoint),
        }
    }
}

/// The Rooms tab's state.
#[derive(Clone, Debug, Default)]
pub struct Rooms {
    /// Every room, in the order the devices first name them.
    pub rooms: Vec<Room>,
    /// The tabs of the first MAX_ROOMS rooms; None with fewer than two (the room's name says it).
    pub tabs: Option<Tabs>,
    /// The commands in flight: (node id, endpoint) and when they went out.
    pending: Vec<((u64, u32), Instant)>,
    /// The device under the finger since its DOWN: the gesture's MOVE and UP go to it even when
    /// a report in between moved its tile to another slot.
    held: Option<(u64, u32)>,
    /// The coverings sent somewhere and when: while one reports it moves its slider stays where
    /// the finger left it, not on the positions it passes (PENDING ends the wait too).
    driving: Vec<((u64, u32), Instant)>,
}

impl Rooms {
    /// The chosen room; None while no device is known.
    pub fn selected(&self) -> Option<&Room> {
        self.rooms.get(self.tabs.as_ref().map_or(0, |t| t.selected))
    }

    fn selected_mut(&mut self) -> Option<&mut Room> {
        let i = self.tabs.as_ref().map_or(0, |t| t.selected);
        self.rooms.get_mut(i)
    }

    /// The devices as the bundle reports them now. The chosen room stays chosen while it has
    /// devices; a tile with a command in flight (or under the finger) keeps its control.
    pub fn update(&mut self, endpoints: &[RoomEndpoint], now: Instant) {
        self.pending.retain(|(_, at)| now.duration_since(*at) < PENDING);
        let pending = &self.pending;
        // a covering that reports it stopped (and has no command in flight) is there
        self.driving.retain(|(k, at)| {
            now.duration_since(*at) < PENDING
                && (pending.iter().any(|(p, _)| p == k) || endpoints.iter().any(|e| e.key() == *k && e.moving))
        });
        let chosen = self.selected().map(|r| r.name.clone());
        let before = std::mem::take(&mut self.rooms);
        for e in endpoints {
            let name = e.room_name();
            let room = match self.rooms.iter().position(|r| r.name == name) {
                Some(i) => &mut self.rooms[i],
                None => {
                    self.rooms.push(Room { name: name.clone(), ..Default::default() });
                    self.rooms.last_mut().expect("just pushed")
                }
            };
            room.all.push(e.clone());
            if room.devices.len() >= MAX_TILES {
                continue;
            }
            let Some(mut tile) = tile_of(e) else { continue };
            let old = before.iter().flat_map(|r| &r.devices).find(|d| d.device.key() == e.key());
            let mut pending_setpoint = None;
            if let Some(old) = old {
                tile.press = old.tile.press;
                tile.press.enabled = e.online;
                // a command in flight, or the finger on it (its control's press too)
                // a covering answers at once and then drives: its slider waits until it stops
                let driving = self.driving.iter().any(|(k, _)| *k == e.key());
                let busy = self.pending.iter().any(|(k, _)| *k == e.key()) || self.held == Some(e.key()) || old.tile.slider.dragging() || driving;
                if busy {
                    (tile.toggle, tile.slider, tile.segmented, tile.value) =
                        (old.tile.toggle, old.tile.slider, old.tile.segmented.clone(), old.tile.value.clone());
                    pending_setpoint = old.pending_setpoint;
                }
            }
            room.devices.push(RoomDevice { device: e.clone(), tile, pending_setpoint });
        }
        let labels: Vec<String> = self.rooms.iter().take(MAX_ROOMS).map(|r| r.name.clone()).collect();
        let same_labels = self.tabs.as_ref().is_some_and(|t| t.labels == labels);
        if !same_labels {
            self.tabs = (labels.len() >= 2).then(|| Tabs::new(labels.clone()));
        }
        if let (Some(tabs), Some(name)) = (self.tabs.as_mut(), chosen) {
            if let Some(i) = labels.iter().position(|l| *l == name) {
                if !same_labels {
                    // a new set of tabs: the room chosen before, without a switch to animate
                    tabs.selected = i;
                }
            }
        }
    }

    /// A tap on room tab `index` (0-based) chooses its room.
    pub fn on_tab(&mut self, index: usize, gesture: Gesture) {
        if let Some(tabs) = self.tabs.as_mut() {
            tabs.on(index, gesture);
        }
    }

    /// A gesture on tile `index` (0-based) of the chosen room: on its card (`part` None) or on
    /// its control. `x`, `y` is where the tile's top left is on the display.
    pub fn on_tile(&mut self, index: usize, part: Option<&str>, gesture: Gesture, x: f32, y: f32) -> Option<RoomEvent> {
        let held = self.held;
        let room = self.selected_mut()?;
        // a DOWN takes the tile in the slot; the rest of the gesture goes to the device it took
        let index = match (gesture, held) {
            (Gesture::Down { .. }, _) | (_, None) => index,
            (_, Some(key)) => room.devices.iter().position(|d| d.device.key() == key)?,
        };
        let d = room.devices.get_mut(index)?;
        let key = d.device.key();
        match gesture {
            Gesture::Down { .. } => self.held = Some(key),
            Gesture::Up { .. } | Gesture::Cancel => self.held = None,
            _ => {}
        }
        let d = self.selected_mut()?.devices.get_mut(index)?;
        let event = d.tile.on_part(part, gesture, x, y)?;
        let (node_id, endpoint) = key;
        let command = match event {
            TileEvent::Opened => return Some(RoomEvent::Open { node_id, endpoint }),
            TileEvent::Toggled(on) => {
                d.tile.value = if on { "On" } else { "Off" }.to_string();
                RoomCommand::OnOff { node_id, endpoint, on }
            }
            TileEvent::Moving(v) => {
                d.tile.value = if d.device.device_type == WINDOW_COVERING { open_label(v) } else { format!("{} %", v.round()) };
                return None;
            }
            TileEvent::Level(v) if d.device.device_type == WINDOW_COVERING => {
                // a covering without a position takes Open and Close only: the nearer end
                let v = if d.device.closed_percent.is_none() { if v >= 50.0 { 100.0 } else { 0.0 } } else { v };
                d.tile.value = open_label(v);
                self.driving.retain(|(k, _)| *k != key);
                self.driving.push((key, Instant::now()));
                RoomCommand::Cover { node_id, endpoint, closed_percent: (100.0 - v.round()).clamp(0.0, 100.0) as u32 }
            }
            TileEvent::Level(v) => {
                d.tile.value = format!("{} %", v.round());
                if v < 1.0 {
                    RoomCommand::OnOff { node_id, endpoint, on: false }
                } else {
                    RoomCommand::Level { node_id, endpoint, level: ((v * 254.0 / 100.0).round() as u32).clamp(1, 254) }
                }
            }
            TileEvent::Mode(i) => {
                let label = FAN_MODES.get(i)?;
                d.tile.value = label.to_string();
                let mode = if *label == "Med" { "Medium" } else { label };
                RoomCommand::FanMode { node_id, endpoint, mode: mode.to_string() }
            }
            TileEvent::Step(step) => {
                let (lo, hi) = d.device.setpoint_limits.unwrap_or(SETPOINT);
                // the step in flight, else the device's setpoint
                let now = d.pending_setpoint.or(d.device.setpoint_c).unwrap_or(21.0);
                // whole degrees inside the device's limits; limits closer than a degree hold no
                // whole degree: then the limits themselves
                let (min, max) = if lo.ceil() <= hi.floor() { (lo.ceil(), hi.floor()) } else { (lo, hi) };
                let celsius = (now.round() + f32::from(step)).clamp(min, max);
                d.pending_setpoint = Some(celsius);
                d.tile.value = degrees(celsius);
                RoomCommand::Setpoint { node_id, endpoint, celsius }
            }
        };
        Some(RoomEvent::Command(command))
    }

    /// A command went out: its tile keeps its control until the answer or PENDING.
    pub fn sent(&mut self, target: (u64, u32), now: Instant) {
        self.pending.retain(|(k, _)| *k != target);
        self.pending.push((target, now));
    }

    /// The device answered a command: its tile follows the device again with the next report.
    pub fn answered(&mut self, target: (u64, u32)) {
        self.pending.retain(|(k, _)| *k != target);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(node: u64, room: &str, on: bool) -> RoomEndpoint {
        RoomEndpoint { node_id: node, endpoint: 1, device_type: ON_OFF_LIGHT, room: room.to_string(), online: true, on: Some(on), ..Default::default() }
    }

    fn dimmer(node: u64, room: &str, level: f32) -> RoomEndpoint {
        RoomEndpoint { node_id: node, endpoint: 1, device_type: DIMMABLE_LIGHT, room: room.to_string(), online: true, on: Some(level > 0.0), level: Some(level), ..Default::default() }
    }

    fn thermostat(node: u64, room: &str) -> RoomEndpoint {
        RoomEndpoint {
            node_id: node,
            endpoint: 1,
            device_type: THERMOSTAT,
            room: room.to_string(),
            online: true,
            setpoint_c: Some(22.0),
            local_c: Some(21.4),
            setpoint_limits: Some((7.0, 30.0)),
            ..Default::default()
        }
    }

    fn tap(rooms: &mut Rooms, tile: usize, part: Option<&str>) -> Option<RoomEvent> {
        rooms.on_tile(tile, part, Gesture::DOWN, 0.0, 0.0);
        rooms.on_tile(tile, part, Gesture::UP, 0.0, 0.0)
    }

    fn names(rooms: &Rooms) -> Vec<&str> {
        rooms.rooms.iter().map(|r| r.name.as_str()).collect()
    }

    #[test]
    fn a_node_names_its_tile_slot() {
        assert_eq!(tile_index("#rooms/tile-1"), Some(0));
        assert_eq!(tile_index("#rooms/tile-6/#tile/toggle"), Some(5));
        assert_eq!(tile_index("#rooms/tile-7"), None);
        assert_eq!(tile_index("#rooms/tile-0"), None);
        assert_eq!(tile_index("#rooms/tabs/#tabs/tab-1"), None);
        assert_eq!(tile_index("#bedroom/dimmer"), None);
    }

    #[test]
    fn devices_are_grouped_by_the_house_room_and_the_panel_word_without_one() {
        let mut rooms = Rooms::default();
        let devices = [light(1, "Kitchen", true), dimmer(2, "", 40.0), light(3, " Kitchen ", false), thermostat(4, "")];
        rooms.update(&devices, Instant::now());
        assert_eq!(names(&rooms), ["Kitchen", "Bedroom", "Living room"]);
        assert_eq!(rooms.rooms[0].devices.len(), 2);
        assert_eq!(rooms.tabs.as_ref().unwrap().labels, ["Kitchen", "Bedroom", "Living room"]);
        assert_eq!(rooms.selected().unwrap().name, "Kitchen");
    }

    #[test]
    fn tabs_only_from_two_rooms_and_at_most_four() {
        let mut rooms = Rooms::default();
        rooms.update(&[light(1, "Hall", true)], Instant::now());
        assert!(rooms.tabs.is_none());
        assert_eq!(rooms.selected().unwrap().name, "Hall");
        let six: Vec<_> = (1..=6).map(|i| light(i, &format!("Room {i}"), false)).collect();
        rooms.update(&six, Instant::now());
        assert_eq!(rooms.tabs.as_ref().unwrap().labels.len(), MAX_ROOMS);
        assert_eq!(rooms.rooms.len(), 6);
        rooms.update(&[], Instant::now());
        assert!(rooms.selected().is_none() && rooms.tabs.is_none());
    }

    #[test]
    fn a_room_shows_at_most_six_wide_tiles_and_a_sensor_its_reading() {
        let mut rooms = Rooms::default();
        let mut devices = vec![sensor(20, HUMIDITY_SENSOR, "Hall", |e| e.humidity = Some(46.0))];
        devices.extend((1..=10).map(|i| light(i, "Hall", false)));
        rooms.update(&devices, Instant::now());
        let hall = rooms.selected().unwrap();
        assert_eq!((hall.devices.len(), hall.all.len()), (MAX_TILES, 11));
        let tile = &hall.devices[0].tile;
        assert_eq!((tile.kind, tile.size, tile.value.as_str(), tile.symbol), (TileKind::Info, TileSize::Wide, "46 %", SymbolIcon::Droplets));
        assert_eq!(hall.devices[1].tile.symbol, SymbolIcon::Lightbulb);
        assert_eq!(hall.summary(), "46 % · 0 of 10 on");
    }

    fn sensor(node: u64, device_type: u32, room: &str, set: impl Fn(&mut RoomEndpoint)) -> RoomEndpoint {
        let mut e = RoomEndpoint { node_id: node, endpoint: 1, device_type, room: room.to_string(), online: true, ..Default::default() };
        set(&mut e);
        e
    }

    #[test]
    fn sensors_show_their_reading_and_the_summary_warns() {
        let door = |closed| sensor(1, CONTACT_SENSOR, "A", move |e| e.boolean_state = Some(closed));
        let leak = |wet| sensor(2, WATER_LEAK_DETECTOR, "A", move |e| e.boolean_state = Some(wet));
        let temperature = sensor(3, TEMPERATURE_SENSOR, "A", |e| e.temperature_c = Some(19.46));
        let mut rooms = Rooms::default();
        rooms.update(&[door(true), leak(false), temperature.clone(), sensor(4, CONTACT_SENSOR, "A", |_| {})], Instant::now());
        let a = rooms.selected().unwrap();
        let values: Vec<&str> = a.devices.iter().map(|d| d.tile.value.as_str()).collect();
        assert_eq!(values, ["Closed", "Dry", "19.5°", "—"]);
        assert_eq!(a.summary(), "19°");
        rooms.update(&[door(false), leak(true), temperature], Instant::now());
        assert_eq!(rooms.selected().unwrap().summary(), "Leak · 19° · 1 open");
        // a sensor's tile has no control: a tap on it opens the device
        assert_eq!(tap(&mut rooms, 0, Some("#tile/toggle")), None);
        assert_eq!(tap(&mut rooms, 0, None), Some(RoomEvent::Open { node_id: 1, endpoint: 1 }));
    }

    #[test]
    fn a_plug_switches_and_shows_its_power_while_on() {
        let plug = |on| sensor(7, PLUG, "A", move |e| (e.on, e.power_w) = (Some(on), Some(11.6)));
        let mut rooms = Rooms::default();
        rooms.update(&[plug(true)], Instant::now());
        let tile = &rooms.selected().unwrap().devices[0].tile;
        assert_eq!((tile.kind, tile.subtitle.as_str(), tile.value.as_str(), tile.symbol), (TileKind::Toggle, "Plug · 12 W", "On", SymbolIcon::Plug));
        assert_eq!(tap(&mut rooms, 0, Some("#tile/toggle")), Some(RoomEvent::Command(RoomCommand::OnOff { node_id: 7, endpoint: 1, on: false })));
        rooms.update(&[plug(false)], Instant::now());
        assert_eq!(rooms.selected().unwrap().devices[0].tile.subtitle, "Plug");
        // a plug counts in "N of M on" like a light
        assert_eq!(rooms.selected().unwrap().summary(), "0 of 1 on");
        rooms.update(&[plug(true)], Instant::now());
        assert_eq!(rooms.selected().unwrap().summary(), "1 of 1 on");
    }

    #[test]
    fn blinds_show_how_far_they_are_open_and_the_slider_moves_them() {
        let blinds = |closed, moving| sensor(9, WINDOW_COVERING, "A", move |e| (e.closed_percent, e.moving) = (Some(closed), moving));
        let mut rooms = Rooms::default();
        rooms.update(&[blinds(40.0, false)], Instant::now());
        let tile = &rooms.selected().unwrap().devices[0].tile;
        // unnamed: titled "Blinds", so the supporting text does not say it again
        assert_eq!((tile.title.as_str(), tile.kind, tile.subtitle.as_str(), tile.value.as_str(), tile.slider.value, tile.symbol), ("Blinds", TileKind::Slider, "", "60 % open", 60.0, SymbolIcon::Blinds));
        let up = |x: f32| Gesture::Up { x, y: 0.0, inside: true, velocity: 0.0, velocity_x: 0.0 };
        let slide = |rooms: &mut Rooms, x: f32| {
            assert_eq!(rooms.on_tile(0, Some("#tile/slider"), Gesture::down(x, 0.0), 0.0, 0.0), None);
            rooms.on_tile(0, Some("#tile/slider"), up(x), 0.0, 0.0)
        };
        // all the way right: open; all the way left: closed
        assert_eq!(slide(&mut rooms, 1000.0), Some(RoomEvent::Command(RoomCommand::Cover { node_id: 9, endpoint: 1, closed_percent: 0 })));
        assert_eq!(rooms.selected().unwrap().devices[0].tile.value, "100 % open");
        assert_eq!(slide(&mut rooms, 0.0), Some(RoomEvent::Command(RoomCommand::Cover { node_id: 9, endpoint: 1, closed_percent: 100 })));
        rooms.update(&[blinds(70.0, true)], Instant::now());
        assert_eq!(rooms.selected().unwrap().devices[0].tile.subtitle, "Moving");
        // without a position: no value, the slider at the left
        rooms.update(&[sensor(9, WINDOW_COVERING, "A", |_| {})], Instant::now());
        assert_eq!(rooms.selected().unwrap().devices[0].tile.value, "—");
    }

    #[test]
    fn blinds_without_a_position_go_to_the_nearer_end_only() {
        let mut rooms = Rooms::default();
        rooms.update(&[sensor(9, WINDOW_COVERING, "A", |_| {})], Instant::now());
        let up = |x: f32| Gesture::Up { x, y: 0.0, inside: true, velocity: 0.0, velocity_x: 0.0 };
        let mut slide = |x: f32| {
            rooms.on_tile(0, Some("#tile/slider"), Gesture::down(x, 0.0), 0.0, 0.0);
            rooms.on_tile(0, Some("#tile/slider"), up(x), 0.0, 0.0)
        };
        // the track's middle is near x 145 (TILE_PAD + TILE_SLIDER_W / 2): right of it Open, left
        // Close, never a Lift the covering cannot take
        for (x, closed) in [(170.0, 0), (120.0, 100), (1000.0, 0), (0.0, 100)] {
            match slide(x) {
                Some(RoomEvent::Command(RoomCommand::Cover { closed_percent, .. })) => assert_eq!(closed_percent, closed, "x {x}"),
                other => panic!("x {x}: {other:?}"),
            }
        }
    }

    #[test]
    fn a_moving_covering_keeps_the_slider_where_the_finger_left_it() {
        let blinds = |closed, moving| sensor(9, WINDOW_COVERING, "A", move |e| (e.closed_percent, e.moving) = (Some(closed), moving));
        let t0 = Instant::now();
        let mut rooms = Rooms::default();
        rooms.update(&[blinds(100.0, false)], t0);
        rooms.on_tile(0, Some("#tile/slider"), Gesture::down(1000.0, 0.0), 0.0, 0.0);
        let up = Gesture::Up { x: 1000.0, y: 0.0, inside: true, velocity: 0.0, velocity_x: 0.0 };
        assert!(rooms.on_tile(0, Some("#tile/slider"), up, 0.0, 0.0).is_some());
        rooms.sent((9, 1), t0);
        // the answer comes at once; the covering still drives through 70 % closed
        rooms.answered((9, 1));
        rooms.update(&[blinds(70.0, true)], t0);
        assert_eq!(rooms.selected().unwrap().devices[0].tile.value, "100 % open");
        // stopped: the tile follows the device again
        rooms.update(&[blinds(0.0, false)], t0);
        rooms.update(&[blinds(5.0, false)], t0);
        assert_eq!(rooms.selected().unwrap().devices[0].tile.value, "95 % open");
    }

    #[test]
    fn a_leak_sensor_without_a_room_goes_to_the_entryway() {
        assert_eq!(default_room(WATER_LEAK_DETECTOR), "Entryway");
        assert_eq!(default_room(CONTACT_SENSOR), "Entryway");
    }

    #[test]
    fn the_summary_reads_temperature_humidity_and_lights() {
        let room = Room { all: vec![thermostat(1, ""), light(2, "", true), dimmer(3, "", 0.0)], ..Default::default() };
        assert_eq!(room.summary(), "21° · 1 of 2 on");
        assert_eq!(Room::default().summary(), "No devices");
    }

    #[test]
    fn a_running_fan_counts_as_on_a_thermostat_never() {
        let fan = |mode: &str| RoomEndpoint { node_id: 5, endpoint: 1, device_type: FAN, room: "A".into(), online: true, fan_mode: Some(mode.into()), ..Default::default() };
        let mut rooms = Rooms::default();
        rooms.update(&[light(1, "A", false), thermostat(4, "A"), fan("High")], Instant::now());
        assert!(rooms.selected().unwrap().summary().ends_with("1 of 2 on"));
        rooms.update(&[light(1, "A", false), thermostat(4, "A"), fan("Off")], Instant::now());
        assert!(rooms.selected().unwrap().summary().ends_with("0 of 2 on"));
    }

    #[test]
    fn the_chosen_room_stays_chosen_when_the_devices_change() {
        let mut rooms = Rooms::default();
        rooms.update(&[light(1, "A", true), light(2, "B", true)], Instant::now());
        rooms.on_tab(1, Gesture::DOWN);
        rooms.on_tab(1, Gesture::UP);
        assert_eq!(rooms.selected().unwrap().name, "B");
        // a third room comes: B stays chosen
        rooms.update(&[light(3, "C", true), light(1, "A", true), light(2, "B", true)], Instant::now());
        assert_eq!(rooms.selected().unwrap().name, "B");
    }

    #[test]
    fn tile_controls_give_the_device_commands() {
        let mut rooms = Rooms::default();
        let fan = RoomEndpoint { node_id: 5, endpoint: 1, device_type: FAN, room: "A".into(), online: true, fan_mode: Some("Low".into()), ..Default::default() };
        rooms.update(&[light(1, "A", false), thermostat(4, "A"), fan], Instant::now());
        assert_eq!(tap(&mut rooms, 0, Some("#tile/toggle")), Some(RoomEvent::Command(RoomCommand::OnOff { node_id: 1, endpoint: 1, on: true })));
        assert_eq!(tap(&mut rooms, 1, Some("#tile/plus")), Some(RoomEvent::Command(RoomCommand::Setpoint { node_id: 4, endpoint: 1, celsius: 23.0 })));
        assert_eq!(rooms.selected().unwrap().devices[1].tile.value, "23°");
        assert_eq!(tap(&mut rooms, 2, Some("#segmented/segment-2")), Some(RoomEvent::Command(RoomCommand::FanMode { node_id: 5, endpoint: 1, mode: "Medium".into() })));
        assert_eq!(tap(&mut rooms, 0, None), Some(RoomEvent::Open { node_id: 1, endpoint: 1 }));
    }

    #[test]
    fn the_setpoint_stays_inside_narrow_limits() {
        let mut rooms = Rooms::default();
        let mut t = thermostat(4, "A");
        (t.setpoint_c, t.setpoint_limits) = (Some(21.5), Some((21.2, 21.8)));
        rooms.update(&[t], Instant::now());
        let Some(RoomEvent::Command(RoomCommand::Setpoint { celsius, .. })) = tap(&mut rooms, 0, Some("#tile/plus")) else { panic!("a setpoint") };
        assert_eq!(celsius, 21.8);
        let mut rooms = Rooms::default();
        let mut t = thermostat(4, "A");
        (t.setpoint_c, t.setpoint_limits) = (Some(21.5), Some((21.2, 21.8)));
        rooms.update(&[t], Instant::now());
        let Some(RoomEvent::Command(RoomCommand::Setpoint { celsius, .. })) = tap(&mut rooms, 0, Some("#tile/minus")) else { panic!("a setpoint") };
        assert_eq!(celsius, 21.2);
    }

    #[test]
    fn two_quick_steps_during_a_pending_command_give_two_steps() {
        let mut rooms = Rooms::default();
        let t0 = Instant::now();
        rooms.update(&[thermostat(4, "A")], t0);
        let step = |rooms: &mut Rooms| match tap(rooms, 0, Some("#tile/plus")) {
            Some(RoomEvent::Command(c @ RoomCommand::Setpoint { .. })) => c,
            other => panic!("a setpoint, not {other:?}"),
        };
        let first = step(&mut rooms);
        rooms.sent(first.target(), t0);
        // the device still reports 22 while the first step is in flight
        rooms.update(&[thermostat(4, "A")], t0 + Duration::from_secs(1));
        let second = step(&mut rooms);
        assert_eq!((first, second), (
            RoomCommand::Setpoint { node_id: 4, endpoint: 1, celsius: 23.0 },
            RoomCommand::Setpoint { node_id: 4, endpoint: 1, celsius: 24.0 },
        ));
        // answered: the next step goes on from what the device reports
        rooms.answered((4, 1));
        rooms.update(&[thermostat(4, "A")], t0 + Duration::from_secs(2));
        assert_eq!(step(&mut rooms), RoomCommand::Setpoint { node_id: 4, endpoint: 1, celsius: 23.0 });
    }

    #[test]
    fn a_report_between_down_and_up_does_not_send_to_another_device() {
        let mut rooms = Rooms::default();
        rooms.update(&[light(1, "A", false), light(2, "A", false)], Instant::now());
        assert_eq!(rooms.on_tile(1, Some("#tile/toggle"), Gesture::DOWN, 0.0, 0.0), None);
        // a report that puts device 2 in the first slot
        rooms.update(&[light(2, "A", false), light(1, "A", false)], Instant::now());
        // the UP lands on slot 2 (device 1 now): the toggle of device 2 gets it
        assert_eq!(
            rooms.on_tile(1, Some("#tile/toggle"), Gesture::UP, 0.0, 0.0),
            Some(RoomEvent::Command(RoomCommand::OnOff { node_id: 2, endpoint: 1, on: true }))
        );
    }

    #[test]
    fn an_offline_device_takes_no_taps() {
        let mut rooms = Rooms::default();
        let mut off = light(1, "A", false);
        off.online = false;
        rooms.update(&[off], Instant::now());
        assert_eq!(rooms.selected().unwrap().devices[0].tile.subtitle, "Offline");
        assert_eq!(tap(&mut rooms, 0, Some("#tile/toggle")), None);
    }

    #[test]
    fn a_tile_with_a_command_in_flight_keeps_its_control_until_the_answer() {
        let mut rooms = Rooms::default();
        let t0 = Instant::now();
        rooms.update(&[light(1, "A", false)], t0);
        let Some(RoomEvent::Command(c)) = tap(&mut rooms, 0, Some("#tile/toggle")) else { panic!("a command") };
        rooms.sent(c.target(), t0);
        // the next report still says off: the tile stays on
        rooms.update(&[light(1, "A", false)], t0 + Duration::from_secs(2));
        assert!(rooms.selected().unwrap().devices[0].tile.toggle.value);
        // answered: the tile follows the device again
        rooms.answered(c.target());
        rooms.update(&[light(1, "A", false)], t0 + Duration::from_secs(4));
        assert!(!rooms.selected().unwrap().devices[0].tile.toggle.value);
        // without an answer PENDING ends the wait
        let Some(RoomEvent::Command(c)) = tap(&mut rooms, 0, Some("#tile/toggle")) else { panic!("a command") };
        rooms.sent(c.target(), t0);
        rooms.update(&[light(1, "A", false)], t0 + PENDING + Duration::from_secs(1));
        assert!(!rooms.selected().unwrap().devices[0].tile.toggle.value);
    }

    #[test]
    fn a_dimmer_released_low_switches_off_else_moves_to_its_level() {
        let mut rooms = Rooms::default();
        rooms.update(&[dimmer(2, "A", 40.0)], Instant::now());
        assert_eq!(rooms.selected().unwrap().devices[0].tile.value, "40 %");
        let up = |x: f32| Gesture::Up { x, y: 0.0, inside: true, velocity: 0.0, velocity_x: 0.0 };
        let slide = |rooms: &mut Rooms, x: f32| {
            assert_eq!(rooms.on_tile(0, Some("#tile/slider"), Gesture::down(x, 0.0), 0.0, 0.0), None);
            // under the finger a report does not move the thumb
            rooms.update(&[dimmer(2, "A", 40.0)], Instant::now());
            rooms.on_tile(0, Some("#tile/slider"), up(x), 0.0, 0.0)
        };
        assert_eq!(slide(&mut rooms, 1000.0), Some(RoomEvent::Command(RoomCommand::Level { node_id: 2, endpoint: 1, level: 254 })));
        assert_eq!(rooms.selected().unwrap().devices[0].tile.value, "100 %");
        assert_eq!(slide(&mut rooms, 0.0), Some(RoomEvent::Command(RoomCommand::OnOff { node_id: 2, endpoint: 1, on: false })));
    }
}
