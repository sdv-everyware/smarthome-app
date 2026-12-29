/*
 * smarthome-app: actions, the only way to change the state.
 */

use crate::automations::{scene_index, Automations, RoutineEvent, CARDS, ROOM_SCENES};
use crate::clock::Clock;
use crate::screen_binder::{self, MatterCommandResult, WifiCommandResult};
use crate::devices::{DeviceId, Devices, Reported};
use crate::state::{Dashboard, DeviceSheet, GamePanel, Network, PrefsSheet, PrefsStep, Security, State, Step, WifiSheet, HOUR_CYCLE_24, SETPOINT, STATUS_ENTER, TEMPERATURE, TIMEZONE};
use user_preferences_api::setting::setting::Value;
use everyware_catalog::wifi::{WifiCommand, WifiConnect, WifiConnection, WifiNetworks, WifiScan, WifiState};
use har_platform_api::commlib::api::DocumentSwitch;
use harry::side_effects::SideEffects;
use harry::state::StateAction;
use everyware_ui::{part_of, row_of};
use everyware_ui::button::{ButtonEvent, IconButton};
use everyware_ui::dropdown::DropdownEvent;
use everyware_ui::dock::KeyboardDock;
use everyware_ui::form::FormEvent;
use everyware_ui::list_view::ListEvent;
use everyware_ui::segmented::SegmentedEvent;
use everyware_ui::slider::SliderEvent;
use everyware_ui::toggle::ToggleEvent;
use everyware_ui::Gesture;
use everyware_catalog::automations_service::AutomationsCommand;
use everyware_catalog::matter::MatterDevices;
use everyware_catalog::matter_service::{MatterCommand, MatterMoveCover, MatterMoveToLevel, MatterRename, MatterSetFanMode, MatterSetOnOff, MatterSetSetpoint};
use everyware_catalog::calendar::Agenda;
use everyware_catalog::weather::Weather;
use std::time::Instant;

/// WPA2/WPA3 passphrases are at least 8 characters.
const MIN_LEN: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub enum HomeAction {
    /// Once a second from the ticker thread in main.rs.
    Tick(Clock),
    /// A gesture on a node (ui_event_listener.rs, everyware_ui::Input).
    Gesture(String, Gesture),
    /// The weather of the house, from the dashboard bundle (screen_binder.rs).
    Weather(Weather),
    /// The agenda and the state of the calendar's link, from the calendar bundle
    /// (screen_binder.rs).
    Agenda(Agenda),
    /// The dashboard bundle subscribed to the screen's commands, or its process died
    /// (screen_binder.rs).
    HouseLink(bool),
    /// The networks around, from the Wi-Fi bundle (screen_binder.rs).
    WifiNetworks(WifiNetworks),
    /// The Wi-Fi connection, from the Wi-Fi bundle (screen_binder.rs).
    WifiState(WifiState),
    /// The Wi-Fi bundle's answer to a command of the screen (screen_binder.rs).
    WifiResult(WifiCommandResult),
    /// The Matter devices of the house, from the Matter bundle (screen_binder.rs).
    MatterDevices(MatterDevices),
    /// The Matter bundle's answer to a command of the screen (screen_binder.rs).
    MatterResult(MatterCommandResult),
    /// The scenes, the routines, the presence and what happened, from the automations bundle
    /// (screen_binder.rs).
    Automations(everyware_catalog::automations::Automations),
    /// The automations bundle's answer to a command of the screen (screen_binder.rs).
    AutomationsResult(screen_binder::AutomationsCommandResult),
    /// The phones of a talk's audience, from the audience bundle (screen_binder.rs).
    Audience(everyware_catalog::audience::Audience),
    /// The calendar bundle's answer to a command of the event's panel (screen_binder.rs).
    CalendarResult(crate::agenda_card::CalendarAnswer),
    /// A settings group of the device with its values in force (user_preferences).
    Settings(user_preferences_api::change_notifier::OnSettingsChangeRequest),
    /// How the page in the panel's browser is doing (browser.rs events).
    #[cfg(browser)]
    Browser(crate::browser::BrowserEvent),
    /// What camera-app said on its control socket (camera.rs).
    Camera(crate::camera::Event),
    /// The design of this look is read and waits in config.rs (`take_new_look`): the state takes
    /// its sizes and harry swaps the document.
    Look(usize),
}

impl StateAction<State, ()> for HomeAction {
    fn apply(&self, state: &mut State, side_effects: &mut Vec<SideEffects<()>>) {
        if let HomeAction::Gesture(node, gesture) = self {
            log::debug!("smarthome: gesture {gesture:?} on {node}");
        }
        match self {
            HomeAction::Tick(clock) => {
                state.clock = clock.clone();
                // the camera's view settles here too when its wake-up did not come
                settle_camera(&mut state.camera);
                // the game's dialog follows a game that ends or starts while it is open
                if state.game.sheet.is_open() {
                    state.game.follow(crate::game::running());
                }
                #[cfg(browser)]
                browser_timeout(state);
            }
            #[cfg(browser)]
            HomeAction::Browser(event) => {
                // the page replaced the old one (or failed, and Cog shows why): the loader goes
                if state.browser.is_loading() {
                    log::info!("smarthome: browser: {event:?} after {:?}", state.browser.loading_since().map(|t| t.elapsed()).unwrap_or_default());
                    state.browser.shown();
                }
            }
            HomeAction::Camera(event) => {
                state.camera.link.apply(*event);
                settle_camera(&mut state.camera);
            }
            HomeAction::Look(look) => {
                // the sizes and the document in one step: the first frame of the new document
                // is laid out with its own sizes
                if let Some(new) = crate::config::take_new_look(*look) {
                    let looks = crate::config::looks();
                    state.set_design(new.sizes);
                    looks.set_current(*look);
                    side_effects.push(SideEffects::SwapDocument(DocumentSwitch { document_id: looks.document_id(*look) }, new.responder));
                }
            }
            HomeAction::Weather(weather) => state.weather = Some(weather.clone()),
            HomeAction::Agenda(agenda) => state.agenda.set(agenda.clone(), &state.prefs.timezone, state.prefs.hour24.value, jiff::Timestamp::now()),
            HomeAction::HouseLink(up) => state.house_link = *up,
            HomeAction::WifiNetworks(networks) => {
                state.wifi.set_networks(networks.networks.iter().map(Network::from).collect());
            }
            HomeAction::WifiState(wifi_state) => on_wifi_state(&mut state.wifi, wifi_state),
            HomeAction::Settings(group) => state.prefs.on_settings(group),
            HomeAction::WifiResult(result) => on_wifi_result(&mut state.wifi, result),
            HomeAction::MatterDevices(report) => {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
                let reported = state.devices.update(report, now);
                follow_devices(&mut state.dash, &mut state.matter_pending, &reported);
                let endpoints = crate::devices::room_endpoints(report);
                state.rooms.update(&endpoints, Instant::now());
                state.automations.set_devices(&endpoints);
            }
            HomeAction::MatterResult(result) => {
                on_matter_result(&mut state.matter_pending, &state.devices, result);
                state.rooms.answered((result.node_id, result.endpoint));
            }
            HomeAction::Automations(house) => state.automations.update(house, &mut state.dash.presence),
            HomeAction::AutomationsResult(answer) => {
                if !answer.result.ok {
                    log::warn!("smarthome: automations: {} {}: {}", answer.command, answer.id, answer.result.error);
                }
                state.automations.answered(answer.result.request, answer.result.ok, &mut state.dash.presence);
                state.routine.answered(answer.result.request, answer.result.ok, &answer.result.error);
            }
            HomeAction::Audience(hall) => {
                state.audience.update(hall);
                state.follow_audience();
            }
            HomeAction::CalendarResult(answer) => state.agenda.event.answered(answer, Instant::now()),
            // the camera's full view covers the screen: it takes every gesture while open
            HomeAction::Gesture(node, gesture) if state.camera.is_open() => on_camera_view(&mut state.camera, node, *gesture),
            #[cfg(browser)]
            HomeAction::Gesture(node, gesture) if state.panel.is_open() => {
                // the panel while it is open: a tap on the scrim or on close closes it, the card
                // takes the rest (the browser's zone takes its own touches in the looper)
                let scrim = node == "#panel/scrim" && matches!(gesture, Gesture::Up { inside: true, .. });
                if scrim || (node == "#panel/close" && clicked(&mut state.browser.close, *gesture)) {
                    state.panel.close();
                    // the hidden zone stops the browser's frames, not its page: a video would
                    // play on, heard and not seen
                    if state.browser.page.take().is_some() {
                        crate::browser::open(crate::browser::BLANK);
                    }
                    state.browser.shown();
                }
            }
            HomeAction::Gesture(node, gesture) if state.prefs.sheet.is_open() => on_prefs(state, node, *gesture),
            HomeAction::Gesture(node, gesture) if state.game.sheet.is_open() => on_game(&mut state.game, node, *gesture),
            HomeAction::Gesture(node, gesture) if state.agenda.event.is_open() => {
                // the panel's steps; a change goes to the calendar bundle
                if let Some(command) = state.agenda.event.on(node, *gesture, Instant::now()) {
                    let went_out = screen_binder::send_calendar_command(command);
                    state.agenda.event.sent(went_out);
                }
            }
            HomeAction::Gesture(node, gesture) if state.activity.is_open() => state.activity.on(node, *gesture, Instant::now()),
            HomeAction::Gesture(node, gesture) if state.routine.is_open() => {
                // the routine's sheet covers the screen; what it saves or deletes goes to the bundle
                let devices = state.automations.devices();
                let command = state.routine.on(node, *gesture, Instant::now(), &mut state.osk.keyboard, devices, state.prefs.hour24.value);
                if let Some(mut command) = command {
                    state.automations.stamp(&mut command);
                    log::info!("smarthome: automations: {command:?}");
                    state.routine.sent(command.request, screen_binder::send_automations_command(command));
                }
            }
            HomeAction::Gesture(node, gesture) if node == "#settings" && !state.device.container.is_open() && !state.wifi.form.is_open() => {
                // Settings opens the settings sheet
                if clicked(&mut state.dash.settings, *gesture) {
                    state.prefs.open();
                    // the Look row is a tap away: the next look is read meanwhile
                    crate::config::read_next_look_ahead();
                }
            }
            HomeAction::Gesture(node, gesture) if node == "#status/game" && crate::config::game() && !state.device.container.is_open() && !state.wifi.form.is_open() => {
                // the game button opens the game; the game goes on where it paused
                if clicked(&mut state.dash.game, *gesture) {
                    state.game.open(crate::game::running(), &state.sizes);
                }
            }
            HomeAction::Gesture(node, gesture) if node == "#camera/open" && !state.device.container.is_open() && !state.wifi.form.is_open() => {
                // the tile's open button: the camera live over the whole screen
                if clicked(&mut state.dash.open_feed, *gesture) {
                    log::info!("smarthome: camera: the full view opened");
                    crate::camera::wake_at(state.camera.open(Instant::now()));
                    crate::camera::set_live(true);
                }
            }
            HomeAction::Gesture(node, gesture)
                if node == "#camera/tap" && !state.device.container.is_open() && !state.wifi.form.is_open() =>
            {
                // a design without the open button gives the camera a tap target of its own
                // (a line, a chip): a tap on it opens the full view as the button does
                if matches!(gesture, Gesture::Up { inside: true, .. }) {
                    crate::camera::wake_at(state.camera.open(Instant::now()));
                    crate::camera::set_live(true);
                }
            }
            HomeAction::Gesture(node, gesture) if state.device.container.is_open() => {
                // the device's control in the sheet is the dashboard's own: the gesture goes
                // to it under the tile's name
                if let Some(tile) = tile_control(state.device.device, node) {
                    if let Some(control) = on_dashboard(&mut state.dash, &tile, *gesture) {
                        send_control(&mut state.matter_pending, &state.devices, control);
                    }
                } else {
                    on_device_sheet(&mut state.device, &mut state.devices, &state.dash, &mut state.osk, node, *gesture)
                }
            }
            HomeAction::Gesture(node, gesture) if DeviceId::of_header(node).is_some() => {
                // a tile's header opens its device's sheet
                let index = DeviceId::ALL.iter().position(|d| d.header() == node).expect("of_header found it");
                if state.dash.headers[index].on(*gesture) {
                    state.device.open(DeviceId::ALL[index], &state.devices, &state.dash, &state.heights);
                }
            }
            HomeAction::Gesture(node, gesture) if node == "#status/wifi" => {
                // the Wi-Fi indicator opens the sheet; the sheet starts over every time
                if state.dash.wifi.on(*gesture) == Some(ButtonEvent::Clicked) && !state.wifi.form.is_open() {
                    state.wifi = WifiSheet::opened(state.wifi.networks.clone(), state.wifi.state.clone(), state.heights.wifi);
                    screen_binder::send_wifi_command(wifi_scan());
                }
            }
            HomeAction::Gesture(node, gesture) if state.wifi.form.is_open() => {
                on_sheet(&mut state.wifi, &mut state.osk, node, *gesture)
            }
            HomeAction::Gesture(node, gesture) if node == "#agenda/account" => state.agenda.on_account(*gesture),
            HomeAction::Gesture(node, gesture) if node == "#agenda/list" || node.starts_with("#agenda/list/") => {
                // a drag or a fling scrolls the agenda; a tap on an event opens its panel
                state.agenda.on_list(row_of("#agenda/list", node), *gesture, Instant::now());
            }
            HomeAction::Gesture(node, gesture) if part_of("#home/tabs", node).is_some() => {
                on_tabs(state, node, *gesture);
            }
            // the Rooms screen, while it is the one shown: its room tabs and its tiles
            HomeAction::Gesture(node, gesture) if state.tabs.selected == ROOMS_SCREEN && part_of("#rooms/tabs", node).is_some() => {
                let tab = part_of("#rooms/tabs", node).and_then(|p| p.strip_prefix("#tabs/tab-")).and_then(|n| n.parse::<usize>().ok());
                if let Some(i) = tab.and_then(|n| n.checked_sub(1)) {
                    state.rooms.on_tab(i, *gesture);
                }
            }
            HomeAction::Gesture(node, gesture) if state.tabs.selected == ROOMS_SCREEN && crate::rooms::tile_index(node).is_some() => {
                on_room_tile(state, node, *gesture);
            }
            HomeAction::Gesture(node, gesture) if state.tabs.selected == ROOMS_SCREEN && scene_index("#rooms", node, ROOM_SCENES).is_some() => {
                // a scene of the chosen room
                let i = scene_index("#rooms", node, ROOM_SCENES).unwrap_or_default();
                if let Some(command) = state.automations.on_room_scene(i, *gesture, state.rooms.selected()) {
                    send_automations(state, command);
                }
            }
            HomeAction::Gesture(node, gesture) if state.tabs.selected == AUTOMATIONS_SCREEN && node.starts_with("#automations/") => {
                on_automations(state, node, *gesture);
            }
            HomeAction::Gesture(node, gesture) if state.audience_shows() && node.starts_with("#audience/") => {
                // the house runs the scene, the phones follow it (the audience bundle)
                if let Some(scene) = state.audience.on(node, *gesture) {
                    let command = state.automations.run_scene(scene);
                    if command.is_some_and(|command| send_automations(state, command)) {
                        state.audience.asked(scene, Instant::now());
                    }
                }
            }
            HomeAction::Gesture(node, gesture) if node.starts_with("#dropdown/item/") => on_presence(state, node, *gesture),
            HomeAction::Gesture(node, gesture) => {
                if let Some(control) = on_dashboard(&mut state.dash, node, *gesture) {
                    send_control(&mut state.matter_pending, &state.devices, control);
                }
            }
        }
        // the camera draws its tile only while the Overview shows it
        crate::camera::set_tile(state.overview_shows());
        // the screen's keyboard follows the focus (every form of the screen, or'ed)
        state.osk.follow(state.wifi.form.focused().is_some() || state.device.rename.focused().is_some() || state.routine.form.focused().is_some());
        // the routines' times follow the clock's format, a switch that waited too long the bundle
        state.automations.follow(state.prefs.hour24.value, &mut state.dash.presence, Instant::now());
        state.audience.follow(|scene| state.automations.is_running(scene), Instant::now());
        let rule = state.routine.id().and_then(|id| state.automations.rule(id));
        state.routine.follow(rule, state.automations.devices(), state.prefs.hour24.value, Instant::now());
        // the open log has what happened meanwhile
        if state.activity.is_open() {
            state.activity.follow(state.automations.whole_activity(jiff::Timestamp::now(), &state.agenda.time_zone()));
        }
        // the agenda's rows follow the clock (a new minute), the zone and the clock's format; the
        // event's panel stops waiting for an answer that does not come
        state.agenda.follow(&state.prefs.timezone, state.prefs.hour24.value, jiff::Timestamp::now());
        state.agenda.event.follow(state.house_link, Instant::now());
        // an open sheet shows the device as it is now (the dashboard or a bundle changed it)
        if state.device.container.is_open() {
            state.device.refresh(&state.devices, &state.dash);
        }
    }
}

/// The Rooms screen's place in SCREENS.
const ROOMS_SCREEN: usize = 1;
/// The Automations screen's place in SCREENS.
const AUTOMATIONS_SCREEN: usize = 2;

/// A command to the automations bundle; what the finger set goes back when it did not go out.
fn send_automations(state: &mut State, mut command: AutomationsCommand) -> bool {
    state.automations.stamp(&mut command);
    let went_out = screen_binder::send_automations_command(command.clone());
    if went_out {
        log::info!("smarthome: automations: {command:?}");
    }
    state.automations.sent(&command, went_out, &mut state.dash.presence, Instant::now());
    went_out
}

/// A gesture on the Automations screen: a scene card runs its scene in the whole house, a
/// routine's switch turns it on or off, its row opens it in the routine's sheet and "+ Add" an
/// empty one; "View all" opens the whole activity log.
fn on_automations(state: &mut State, node: &str, gesture: Gesture) {
    let hour24 = state.prefs.hour24.value;
    let command = if node == "#automations/add" {
        if state.routine.add.on(gesture) == Some(ButtonEvent::Clicked) {
            state.routine.open(None, state.automations.devices(), hour24);
        }
        None
    } else if node == "#automations/activity-all" {
        state.activity.on_all(gesture);
        None
    } else if let Some(i) = scene_index("#automations", node, CARDS) {
        state.automations.on_card(i, gesture)
    } else if node == ROUTINES || node.starts_with("#automations/routines/") {
        match state.automations.on_routines(row_of(ROUTINES, node), part_of(ROUTINES, node), gesture, Instant::now()) {
            Some(RoutineEvent::Command(command)) => Some(command),
            Some(RoutineEvent::Open(id)) => {
                state.routine.open(state.automations.rule(id), state.automations.devices(), hour24);
                None
            }
            None => None,
        }
    } else {
        None
    };
    if let Some(command) = command {
        send_automations(state, command);
    }
}

/// The routines' list on the Automations screen.
const ROUTINES: &str = "#automations/routines";

/// The open list of the header's presence, by its items' names in the component (ui-lib
/// dropdown): a choice goes to the house.
fn on_presence(state: &mut State, node: &str, gesture: Gesture) {
    let item = node.strip_prefix("#dropdown/item/").and_then(|n| n.parse::<usize>().ok()).and_then(|n| n.checked_sub(1));
    let Some(DropdownEvent::Selected(i)) = item.and_then(|i| state.dash.presence.on_item(i, gesture)) else { return };
    if let Some(command) = Automations::set_presence(i) {
        send_automations(state, command);
    }
}

/// A gesture on a tile of the Rooms screen: its control sends the device's command, a tap on
/// the card opens the device's sheet when the panel has one for it (a dashboard device).
fn on_room_tile(state: &mut State, node: &str, gesture: Gesture) {
    use crate::rooms::RoomEvent;
    let Some(i) = crate::rooms::tile_index(node) else { return };
    let slot = format!("#rooms/tile-{}", i + 1);
    // the slider reads the finger against the tile's place on the display
    let (x, y) = state.sizes.frame(&slot).map_or((0.0, 0.0), |f| (f.x, f.y));
    match state.rooms.on_tile(i, part_of(&slot, node), gesture, x, y) {
        Some(RoomEvent::Command(command)) => {
            let target = command.target();
            let mut message = MatterCommand::new();
            message.command = Some(matter_command(&command));
            if screen_binder::send_matter_command(message) {
                log::info!("smarthome: rooms: {command:?}");
                state.rooms.sent(target, Instant::now());
            }
        }
        Some(RoomEvent::Open { node_id, endpoint }) => {
            let device = DeviceId::ALL.into_iter().find(|d| state.devices.bindings[d.index()].is_some_and(|b| b.node_id == node_id && b.endpoint == endpoint));
            match device {
                Some(id) => state.device.open(id, &state.devices, &state.dash, &state.heights),
                None => log::info!("smarthome: rooms: no sheet for node {node_id:#x} ep{endpoint} yet"),
            }
        }
        None => {}
    }
}

/// A command of the Rooms screen as MatterService has it.
fn matter_command(command: &crate::rooms::RoomCommand) -> everyware_catalog::matter_service::matter_command::Command {
    use crate::rooms::RoomCommand;
    use everyware_catalog::matter_service::matter_command::Command;
    match command {
        RoomCommand::OnOff { node_id, endpoint, on } => {
            let mut r = MatterSetOnOff::new();
            (r.node_id, r.endpoint, r.on) = (*node_id, *endpoint, *on);
            Command::SetOnOff(r)
        }
        RoomCommand::Level { node_id, endpoint, level } => {
            let mut r = MatterMoveToLevel::new();
            (r.node_id, r.endpoint, r.level) = (*node_id, *endpoint, *level);
            Command::MoveToLevel(r)
        }
        RoomCommand::Setpoint { node_id, endpoint, celsius } => {
            let mut r = MatterSetSetpoint::new();
            (r.node_id, r.endpoint, r.heating, r.celsius) = (*node_id, *endpoint, true, *celsius);
            Command::SetSetpoint(r)
        }
        RoomCommand::FanMode { node_id, endpoint, mode } => {
            let mut r = MatterSetFanMode::new();
            (r.node_id, r.endpoint, r.mode) = (*node_id, *endpoint, mode.clone());
            Command::SetFanMode(r)
        }
        RoomCommand::Cover { node_id, endpoint, closed_percent } => {
            // the ends as Open and Close: a covering without a position takes those only
            let mut r = MatterMoveCover::new();
            (r.node_id, r.endpoint, r.lift_closed_percent) = (*node_id, *endpoint, *closed_percent);
            r.action = match closed_percent {
                0 => "Open",
                100 => "Close",
                _ => "Lift",
            }
            .to_string();
            Command::MoveCover(r)
        }
    }
}

/// The header's tabs: `#home/tabs/#tabs/tab-<i>`, 1-based; the screens follow the choice
/// (presenter.rs).
fn on_tabs(state: &mut State, node: &str, gesture: Gesture) {
    let tab = part_of("#home/tabs", node).and_then(|p| p.strip_prefix("#tabs/tab-")).and_then(|n| n.parse::<usize>().ok());
    if let Some(i) = tab.and_then(|n| n.checked_sub(1)) {
        state.tabs.on(i, gesture);
    }
}

/// The settings sheet while it is open: the scrim and close close it, the rows act, the card
/// takes the rest. A switch shows the new value at once and asks the System bundle for it (SDV
/// user_preferences); the value the bundle applied comes back with the settings and replaces it.
fn on_prefs(state: &mut State, node: &str, gesture: Gesture) {
    let prefs = &mut state.prefs;
    let scrim = node == "#prefs/scrim" && matches!(gesture, Gesture::Up { inside: true, .. });
    if scrim || (node == "#prefs/close" && clicked(&mut prefs.close, gesture)) {
        prefs.sheet.close();
        crate::config::forget_look_ahead();
        return;
    }
    if prefs.step() == PrefsStep::TimeZone {
        on_zones(prefs, node, gesture);
        return;
    }
    match node {
        "#prefs/timezone" => {
            if prefs.timezone_row.on(gesture) {
                prefs.open_zones(state.heights.zones);
            }
        }
        "#prefs/hour24" => {
            if let Some(ToggleEvent::Toggled(on)) = prefs.hour24.on(gesture) {
                log::info!("smarthome: 24-hour clock {on}");
                ask(prefs.change(HOUR_CYCLE_24, Value::Bool(on)));
            }
        }
        "#prefs/look" => {
            if prefs.look_row.on(gesture) {
                // the next look is another document: the running panel swaps to it
                // (config.rs change_look, then HomeAction::Look)
                match crate::config::looks().next() {
                    Some(look) => crate::config::change_look(look),
                    None => log::info!("smarthome: this image has one look"),
                }
            }
        }
        "#prefs/wifi" => {
            if prefs.wifi_row.on(gesture) {
                // the settings make way for the Wi-Fi sheet, which starts over every time
                prefs.sheet.close();
                crate::config::forget_look_ahead();
                state.wifi = WifiSheet::opened(state.wifi.networks.clone(), state.wifi.state.clone(), state.heights.wifi);
                screen_binder::send_wifi_command(wifi_scan());
            }
        }
        _ => {
            // the unit's segments, "#prefs/units/#segmented/segment-<i>"
            if let Some(i) = part_of("#prefs/units", node)
                .and_then(|p| p.strip_prefix("#segmented/segment-"))
                .and_then(|n| n.parse::<usize>().ok())
                .and_then(|n| n.checked_sub(1))
            {
                if let Some(SegmentedEvent::Selected(_)) = prefs.units.on(i, gesture) {
                    log::info!("smarthome: temperature in {}", prefs.units.value());
                    ask(prefs.change(TEMPERATURE, Value::Enum(i as i32)));
                }
            }
        }
    }
}

/// The time zone list (as Car Settings' picker): a tap on a zone shows it at once, asks the
/// System bundle for it and goes back to the settings; Back goes back without a change; a drag
/// or a fling scrolls the list (ui-lib ListView).
fn on_zones(prefs: &mut PrefsSheet, node: &str, gesture: Gesture) {
    if node == "#prefs/back" {
        if prefs.back.on(gesture) == Some(ButtonEvent::Clicked) {
            prefs.show(PrefsStep::Main);
        }
        return;
    }
    if node == "#prefs/zones" || node.starts_with("#prefs/zones/") {
        let row = node.strip_prefix("#prefs/zones/").and_then(|r| r.parse().ok());
        if let Some(ListEvent::Chosen(row)) = prefs.zone_list.on(row, gesture, Instant::now()) {
            if let Some(id) = prefs.zone_at(row) {
                log::info!("smarthome: time zone {id}");
                prefs.timezone = id.to_string();
                ask(prefs.change(TIMEZONE, Value::Blob(id.as_bytes().to_vec())));
                prefs.show(PrefsStep::Main);
            }
        }
    }
}

/// A settings change to the dashboard bundle; none while the group has not come yet.
fn ask(request: Option<user_preferences_api::user_preferences_management_service::RequestSettingsChangeRequest>) {
    match request {
        Some(request) => {
            screen_binder::send_settings_change(request);
        }
        None => log::warn!("smarthome: the settings are not there yet, the change stays on the screen"),
    }
}

/// A page that never reports (no events FIFO, a stuck load): the browser shows what there is.
#[cfg(browser)]
fn browser_timeout(state: &mut State) {
    if state.browser.loading_since().is_some_and(|t| t.elapsed() > crate::state::PAGE_TIMEOUT) {
        log::warn!("smarthome: browser: no word from the page in {:?}, showing it", crate::state::PAGE_TIMEOUT);
        state.browser.shown();
    }
}

fn clicked(button: &mut IconButton, gesture: Gesture) -> bool {
    button.on(gesture) == Some(ButtonEvent::Clicked)
}

/// The camera's full view while it is open: its close button closes it (the camera goes back
/// to stills once it slid out: the Tick). The picture is camera-app's zone: the looper hands
/// its touches to camera-app, not here; the rest of the screen under the view takes nothing.
fn on_camera_view(view: &mut crate::camera::CameraView, node: &str, gesture: Gesture) {
    if node == "#camera-view/close" && clicked(&mut view.close, gesture) {
        log::info!("smarthome: camera: the full view closed");
        crate::camera::wake_at(view.close(Instant::now()));
    }
}

/// The camera's view after its open or close played: the live zone on, or off with the camera
/// back to stills.
fn settle_camera(view: &mut crate::camera::CameraView) {
    if view.settle(Instant::now()) == Some(crate::camera::Settled::Closed) && !view.always_live {
        crate::camera::set_live(false);
    }
}

/// The game's dialog while it is open: the scrim and close close it and let every key go; a
/// key's button holds its key from the finger's down until it lifts or slides off, and a thumb
/// that slides across the pad holds the direction it is on (game.rs Pad). Two fingers hold two
/// keys when each reaches the panel as a touch of its own (not verified on the board: harry's
/// evdev reader reports one finger per input frame). The card takes the rest. Closed, the zone
/// is hidden and the game pauses.
fn on_game(game: &mut GamePanel, node: &str, gesture: Gesture) {
    let scrim = node == "#game/scrim" && matches!(gesture, Gesture::Up { inside: true, .. });
    let changes = if scrim || (node == "#game/close" && clicked(&mut game.close, gesture)) {
        game.close()
    } else {
        match (crate::game::Pad::index(node), node) {
            (Some(i), _) => game.pad.on(i, gesture),
            (None, "#game/fire") => {
                game.fire.on(gesture);
            }
            (None, "#game/use") => {
                game.use_key.on(gesture);
            }
            _ => return,
        }
        let keys = game.keys();
        game.held.follow(keys)
    };
    if let Err(e) = crate::game::send(&changes) {
        if !game.unsent {
            log::warn!("smarthome: game: the keys did not reach the game: {e} (is it running?)");
            game.unsent = true;
        }
    }
}

/// A control of a device the dashboard changed: a command for the device.
#[derive(Clone, Debug, PartialEq)]
enum Control {
    Setpoint(i32),
    Light(bool),
    /// 0..100.
    Dimmer(f32),
    /// "Low", "Med", "High".
    Fan(String),
}

impl Control {
    fn device(&self) -> DeviceId {
        match self {
            Control::Setpoint(_) => DeviceId::Climate,
            Control::Light(_) => DeviceId::Entryway,
            Control::Dimmer(_) => DeviceId::Bedroom,
            Control::Fan(_) => DeviceId::OfficeFan,
        }
    }
}

/// How long a sent command keeps the device's reports off its control at most (the Matter
/// bundle answers a command within 20 s).
const PENDING: std::time::Duration = std::time::Duration::from_secs(25);

fn index_of(id: DeviceId) -> usize {
    DeviceId::ALL.iter().position(|d| *d == id).expect("a device of the dashboard")
}

/// The command for `control` to its device, if the tile has one in the fabric; the control
/// keeps what the finger set until the device answered.
fn send_control(pending: &mut [Option<Instant>; 4], devices: &Devices, control: Control) {
    use everyware_catalog::matter_service::matter_command::Command;
    let index = index_of(control.device());
    let Some(b) = devices.bindings[index] else {
        log::info!("smarthome: {control:?}: no Matter device for this tile, the screen only");
        return;
    };
    let command = match &control {
        Control::Setpoint(c) => {
            let mut r = MatterSetSetpoint::new();
            (r.node_id, r.endpoint, r.heating, r.celsius) = (b.node_id, b.endpoint, true, *c as f32);
            Command::SetSetpoint(r)
        }
        Control::Light(on) => {
            let mut r = MatterSetOnOff::new();
            (r.node_id, r.endpoint, r.on) = (b.node_id, b.endpoint, *on);
            Command::SetOnOff(r)
        }
        Control::Dimmer(percent) if *percent < 1.0 => {
            let mut r = MatterSetOnOff::new();
            (r.node_id, r.endpoint, r.on) = (b.node_id, b.endpoint, false);
            Command::SetOnOff(r)
        }
        Control::Dimmer(percent) => {
            let mut r = MatterMoveToLevel::new();
            (r.node_id, r.endpoint) = (b.node_id, b.endpoint);
            r.level = ((percent * 254.0 / 100.0).round() as u32).clamp(1, 254);
            Command::MoveToLevel(r)
        }
        Control::Fan(mode) => {
            let mut r = MatterSetFanMode::new();
            (r.node_id, r.endpoint) = (b.node_id, b.endpoint);
            r.mode = if mode == "Med" { "Medium".to_string() } else { mode.clone() };
            Command::SetFanMode(r)
        }
    };
    let mut message = MatterCommand::new();
    message.command = Some(command);
    if screen_binder::send_matter_command(message) {
        log::info!("smarthome: {control:?} to node {:#x} ep{}", b.node_id, b.endpoint);
        pending[index] = Some(Instant::now());
    }
}

/// The dashboard follows what the devices report, but not a control with a command in flight
/// nor one under the finger.
fn follow_devices(d: &mut Dashboard, pending: &mut [Option<Instant>; 4], reported: &Reported) {
    for p in pending.iter_mut() {
        if p.is_some_and(|t| t.elapsed() > PENDING) {
            *p = None;
        }
    }
    let free = |id: DeviceId| pending[index_of(id)].is_none();
    if let Some(c) = reported.heating_setpoint_c.filter(|_| free(DeviceId::Climate)) {
        d.setpoint = (c.round() as i32).clamp(*SETPOINT.start(), *SETPOINT.end());
    }
    if let Some(on) = reported.entryway_on.filter(|_| free(DeviceId::Entryway)) {
        d.light.set(on);
    }
    if let Some(percent) = reported.bedroom_percent.filter(|_| free(DeviceId::Bedroom) && !d.dimmer.dragging()) {
        d.dimmer.value = percent;
    }
    if let Some(mode) = reported.fan_mode.as_deref().filter(|_| free(DeviceId::OfficeFan)) {
        if let Some(i) = d.fan.labels.iter().position(|l| l == mode) {
            d.fan.select(i);
        }
    }
}

/// A command's answer: its control follows the device again (with the next report).
fn on_matter_result(pending: &mut [Option<Instant>; 4], devices: &Devices, result: &MatterCommandResult) {
    if result.result.ok {
        log::info!("smarthome: Matter {} node {:#x} ep{}: done", result.command, result.node_id, result.endpoint);
    } else {
        log::warn!("smarthome: Matter {} node {:#x} ep{}: {}", result.command, result.node_id, result.endpoint, result.result.error);
    }
    // a name is not a control: nothing waits for its answer (the name comes with the next report)
    if result.command == "rename" {
        return;
    }
    for (i, b) in devices.bindings.iter().enumerate() {
        if b.is_some_and(|b| b.node_id == result.node_id && b.endpoint == result.endpoint) {
            pending[i] = None;
        }
    }
}

/// The dashboard's controls; a control of a device returns the command it means.
fn on_dashboard(d: &mut Dashboard, node: &str, gesture: Gesture) -> Option<Control> {
    match node {
        "#status/presence" => d.presence.on_field(gesture),
        "#climate/minus" => {
            if clicked(&mut d.temp_minus, gesture) {
                d.setpoint = (d.setpoint - 1).max(*SETPOINT.start());
                return Some(Control::Setpoint(d.setpoint));
            }
        }
        "#climate/plus" => {
            if clicked(&mut d.temp_plus, gesture) {
                d.setpoint = (d.setpoint + 1).min(*SETPOINT.end());
                return Some(Control::Setpoint(d.setpoint));
            }
        }
        "#climate/humidity-adjust" => {
            if clicked(&mut d.humidity_adjust, gesture) {
                log::info!("smarthome: adjust humidity");
            }
        }
        "#entryway/light" => {
            if let Some(ToggleEvent::Toggled(on)) = d.light.on(gesture) {
                log::info!("smarthome: entryway lights {}", if on { "on" } else { "off" });
                return Some(Control::Light(on));
            }
        }
        "#bedroom/dimmer" => {
            // the value follows the finger (SliderEvent::Moving) and is in the slider; the
            // device gets it when the finger is up
            if let Some(SliderEvent::Changed(percent)) = d.dimmer.on(gesture) {
                return Some(Control::Dimmer(percent));
            }
        }
        _ if part_of("#office/fan", node).is_some() => {
            // the fan's segments, "#office/fan/#segmented/segment-<i>" (the part with its slot)
            if let Some(n) = part_of("#office/fan", node)
                .and_then(|p| p.strip_prefix("#segmented/segment-"))
                .and_then(|n| n.parse::<usize>().ok())
            {
                if let Some(SegmentedEvent::Selected(_)) = n.checked_sub(1).and_then(|i| d.fan.on(i, gesture)) {
                    log::info!("smarthome: office fan {}", d.fan.value());
                    return Some(Control::Fan(d.fan.value().to_string()));
                }
            }
        }
        "#door/details" => {
            if clicked(&mut d.door_details, gesture) {
                log::info!("smarthome: front door details");
            }
        }
        "#intercom/talk" => {
            if d.talk.on(gesture) == Some(ButtonEvent::Clicked) {
                log::info!("smarthome: Talk");
            }
        }
        _ => {}
    }
    None
}

/// The tile's control that a control of the device sheet stands for: `#device/light` is the
/// Entryway's `#entryway/light`, and so on (a part keeps what follows the slot's name, as the
/// fan's segments). None for the other nodes and for a control of another device.
fn tile_control(device: DeviceId, node: &str) -> Option<String> {
    let pairs: &[(&str, &str)] = match device {
        DeviceId::Climate => &[("#device/minus", "#climate/minus"), ("#device/plus", "#climate/plus")],
        DeviceId::Entryway => &[("#device/light", "#entryway/light")],
        DeviceId::Bedroom => &[("#device/dimmer", "#bedroom/dimmer")],
        DeviceId::OfficeFan => &[("#device/fan", "#office/fan")],
    };
    pairs.iter().find_map(|(sheet, tile)| {
        let rest = node.strip_prefix(sheet)?;
        (rest.is_empty() || rest.starts_with('/')).then(|| format!("{tile}{rest}"))
    })
}

/// The device sheet while it is open: ✕ and a tap on the scrim close it, "Show more" adds the
/// diagnostics, the lists scroll; a tap on the card between its parts does nothing. The pencil
/// or a tap on the name makes the name a field: Done on the keyboard gives the device that name,
/// ✕ or a tap on the scrim drops what was typed and keeps the sheet.
fn on_device_sheet(sheet: &mut DeviceSheet, devices: &mut Devices, dash: &Dashboard, osk: &mut KeyboardDock, node: &str, gesture: Gesture) {
    if sheet.renaming {
        // the form (ui-lib) owns the field and types through the screen's keyboard
        if let Some(event) = sheet.rename.on(node, gesture, Instant::now(), &mut osk.keyboard) {
            match event {
                FormEvent::Edited(_) => {
                    // no longer than a name may be: what does not fit is not typed
                    crate::routine::fit(&mut sheet.rename.field_mut(0).text, crate::devices::NAME_MAX_BYTES);
                }
                FormEvent::Submitted(_) => rename_device(sheet, devices, dash),
                FormEvent::Focused(_) => {}
            }
            return;
        }
    }
    for (list_node, list) in [("#device/state-list", &mut sheet.state_list), ("#device/info-list", &mut sheet.info_list)] {
        if node == list_node || node.strip_prefix(list_node).is_some_and(|rest| rest.starts_with('/')) {
            let row = node.strip_prefix(list_node).and_then(|r| r.strip_prefix('/')).and_then(|r| r.parse().ok());
            list.on(row, gesture, Instant::now());
            return;
        }
    }
    match node {
        "#device/close" => {
            if sheet.close.on(gesture) == Some(ButtonEvent::Clicked) {
                if sheet.renaming {
                    sheet.end_rename();
                } else {
                    sheet.close();
                }
            }
        }
        "#device/edit" => {
            if sheet.edit.on(gesture) == Some(ButtonEvent::Clicked) {
                sheet.start_rename(Instant::now());
            }
        }
        "#device/title" if matches!(gesture, Gesture::Up { inside: true, .. }) && !sheet.renaming => sheet.start_rename(Instant::now()),
        "#device/more" => {
            if sheet.more.on(gesture) == Some(ButtonEvent::Clicked) {
                sheet.toggle_diagnostics(devices, dash);
            }
        }
        // the scrim takes taps only while the sheet is open (TapTarget in the UI model)
        "#device/scrim" if matches!(gesture, Gesture::Up { inside: true, .. }) => {
            if sheet.renaming {
                sheet.end_rename();
            } else {
                sheet.close();
            }
        }
        _ => {}
    }
}

/// Done on the keyboard: the device gets the name in the field (an empty one takes its name
/// away). The screen shows it at once; the Matter bundle keeps it and reports it with the device.
fn rename_device(sheet: &mut DeviceSheet, devices: &mut Devices, dash: &Dashboard) {
    use everyware_catalog::matter_service::matter_command::Command;
    let name = crate::devices::name_of(&sheet.name_field().text);
    let index = sheet.device.index();
    devices.names[index] = Some(name.clone()).filter(|n| !n.is_empty());
    match devices.bindings[index] {
        Some(b) => {
            let mut r = MatterRename::new();
            (r.node_id, r.endpoint, r.name) = (b.node_id, b.endpoint, name);
            let mut command = MatterCommand::new();
            command.command = Some(Command::Rename(r));
            screen_binder::send_matter_command(command);
        }
        None => log::info!("smarthome: {:?}: no Matter device for this tile, its name is the screen's until it restarts", sheet.device),
    }
    sheet.end_rename();
    sheet.refresh(devices, dash);
}

/// The Wi-Fi sheet while it is open.
fn on_sheet(wifi: &mut WifiSheet, osk: &mut KeyboardDock, node: &str, gesture: Gesture) {
    // a tap on the scrim closes the sheet, as for every sheet
    if node == "#wifi/scrim" {
        if matches!(gesture, Gesture::Up { inside: true, .. }) {
            wifi.form.close();
        }
        return;
    }
    // The list: a tap on a row chooses the network (open ones join at once, the others ask
    // for the password); a drag or a fling scrolls it (ui-lib ListView).
    if node == "#wifi/networks" || node.starts_with("#wifi/networks/") {
        // the row under the finger, or none (a touch on the slot between or below the rows)
        let row = node.strip_prefix("#wifi/networks/").and_then(|r| r.parse().ok());
        if let Some(ListEvent::Chosen(row)) = wifi.list.on(row, gesture, Instant::now()) {
            choose(wifi, row);
        }
        return;
    }
    // The form (ui-lib) owns the field and the focus and types through the screen's keyboard;
    // the sheet decides what an edit or Done means.
    if let Some(event) = wifi.form.on(node, gesture, Instant::now(), &mut osk.keyboard) {
        match event {
            FormEvent::Edited(_) => wifi.password_mut().helper = STATUS_ENTER.into(),
            FormEvent::Submitted(_) => connect(wifi),
            FormEvent::Focused(_) => {}
        }
        return;
    }
    match node {
        "#wifi/connect" => {
            if wifi.connect.on(gesture) == Some(ButtonEvent::Clicked) {
                connect(wifi);
            }
        }
        "#wifi/cancel" => {
            if wifi.cancel.on(gesture) == Some(ButtonEvent::Clicked) {
                match wifi.step {
                    // from the password back to the list (as Android does)
                    Step::Password => wifi.back_to_networks(),
                    // the form closes with its transition
                    Step::Networks => wifi.form.close(),
                }
            }
        }
        "#wifi/rescan" => {
            if wifi.rescan.on(gesture) == Some(ButtonEvent::Clicked) {
                log::info!("smarthome: Wi-Fi rescan");
                screen_binder::send_wifi_command(wifi_scan());
            }
        }
        "#wifi/reveal" => {
            if let Some(ToggleEvent::Toggled(shown)) = wifi.reveal.on(gesture) {
                wifi.password_mut().secure = !shown;
            }
        }
        _ => {}
    }
}

/// The Wi-Fi bundle's state of the connection: the sheet shows a failure on the password
/// card and goes back to the list once joined.
fn on_wifi_state(wifi: &mut WifiSheet, wifi_state: &WifiState) {
    wifi.state = Some(wifi_state.clone());
    if !wifi.form.is_open() || wifi.step != Step::Password {
        return;
    }
    match wifi_state.connection.enum_value_or_default() {
        WifiConnection::WIFI_FAILED => {
            let error = if wifi_state.error.is_empty() { "could not join".to_string() } else { wifi_state.error.clone() };
            wifi.password_mut().error = Some(format!("{error}: try again"));
        }
        WifiConnection::WIFI_CONNECTED if wifi.chosen().is_some_and(|n| n.ssid == wifi_state.ssid) => {
            log::info!("smarthome: joined {:?}", wifi_state.ssid);
            wifi.back_to_networks();
        }
        WifiConnection::WIFI_CONNECTING => wifi.password_mut().helper = format!("Joining {}…", wifi_state.ssid),
        _ => {}
    }
}

/// The answer to a connect: a failure shows on the password card (the state says the same
/// when the attempt started; a call that did not get through only says it here). Success
/// needs nothing: the state CONNECTED takes the sheet back to the list.
fn on_wifi_result(wifi: &mut WifiSheet, result: &WifiCommandResult) {
    log::info!("smarthome: Wi-Fi {} {:?}: ok {} {:?}", result.command, result.ssid, result.result.ok, result.result.error);
    if result.command != "connect" || result.result.ok || !wifi.form.is_open() || wifi.step != Step::Password {
        return;
    }
    if wifi.chosen().is_some_and(|n| n.ssid == result.ssid) {
        let error = if result.result.error.is_empty() { "could not join" } else { result.result.error.as_str() };
        wifi.password_mut().error = Some(format!("{error}: try again"));
    }
}

/// A network was tapped in the list: a saved or an open one is joined at once, the others
/// ask for the password.
fn choose(wifi: &mut WifiSheet, row: usize) {
    let Some(network) = wifi.networks.get(row).cloned() else { return };
    if network.connected {
        return;
    }
    if network.security.secured() && !network.saved {
        log::info!("smarthome: Wi-Fi network {:?} chosen, asking for the password", network.ssid);
        wifi.list.select(Some(row));
        wifi.step = Step::Password;
    } else {
        log::info!("smarthome: joining {:?}", network.ssid);
        wifi.list.select(Some(row));
        screen_binder::send_wifi_command(wifi_connect(&network.ssid, "", network.security));
    }
}

/// Connect with the password typed: the Wi-Fi bundle joins, the state comes back.
fn connect(wifi: &mut WifiSheet) {
    let len = wifi.password().text.chars().count();
    if len < MIN_LEN {
        // the field turns red until the next key
        wifi.password_mut().error = Some(format!("At least {MIN_LEN} characters ({len} so far)"));
        return;
    }
    let Some(network) = wifi.chosen().cloned() else { return };
    log::info!("smarthome: joining {:?} with a password of {len} characters", network.ssid);
    screen_binder::send_wifi_command(wifi_connect(&network.ssid, &wifi.password().text, network.security));
    wifi.password_mut().helper = format!("Joining {}…", network.ssid);
}

/// The command for the Wi-Fi bundle.
fn wifi_connect(ssid: &str, psk: &str, security: Security) -> WifiCommand {
    let mut connect = WifiConnect::new();
    connect.ssid = ssid.to_string();
    connect.psk = psk.to_string();
    connect.security = security.into_proto().into();
    let mut command = WifiCommand::new();
    command.set_connect(connect);
    command
}

/// A scan: the Wi-Fi bundle answers on the networks topic.
pub fn wifi_scan() -> WifiCommand {
    let mut command = WifiCommand::new();
    command.set_scan(WifiScan::new());
    command
}
