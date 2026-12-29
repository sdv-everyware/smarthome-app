/*
 * smarthome-app: state -> UI model, after every action.
 */

use everyware_catalog::weather::Weather;
use everyware_ui::symbol::Symbol;
use customizations::render_customizations::DisplayState;
use everyware_ui::{animation, list, scrollbar, slot, slot_shown, Component, ComponentItem, Meter, Position, ScreenView, Scrolled, Slot, Slotted, TapTarget, Variant};
use everyware_ui::tabs::Tabs;
use crate::devices::DeviceId;
use crate::weather::{bars, words, Picture};
use crate::agenda_card::{EventStep, EVENT_EFFECT};
use crate::state::{PrefsStep, State, PREFS_EFFECT, AUDIENCE_SCREEN, SCREEN, SCREENS, SCREEN_EFFECT};
use everyware_ui::dock::KEYBOARD_DOCK_H;
use crate::seats::{self, Count, Now, Places};
use everyware_ui::button::{Button, IconButton, IconButtonKind};
use crate::ui_model::UiModel;
use harry::presentation::Presenter;

pub struct UiModelPresenter;

impl Presenter<State, UiModel> for UiModelPresenter {
    fn present(model: &mut UiModel, state: &State) {
        model.title = "Hello, Smarthome".to_string();
        // What the other tabs show waits behind the Audience and is there again with the first
        // frame of the way back: a changed text costs harry a walk through the whole screen, seen
        // or not, and a scene changes many while the dawn moves.
        if !state.audience_shows() {
            present_overview(model, state);
            present_rooms(model, &state.rooms);
            present_automations(model, state);
        }

        // the header's and the bottom bar's controls, each in its slot
        let d = &state.dash;
        model.presence = slot("#status/presence", &d.presence);
        model.wifi_indicator = slot("#status/wifi", &d.wifi);
        model.game_button = slot("#status/game", &d.game);
        model.game_button_display = if crate::config::game() { DisplayState::Visible } else { DisplayState::Gone };
        model.door_details = slot("#door/details", &d.door_details);
        model.settings = slot("#settings", &d.settings);
        model.talk = slot("#intercom/talk", &d.talk);

        // the header's tabs and the screen of the chosen tab, with the screens' effect
        model.home_tabs = home_tabs(state);
        let screen = |i: usize| {
            let x = state.sizes.frame(SCREENS[i].1).map_or(0.0, |f| f.x);
            ScreenView::new(state.tabs.screen(i, SCREEN_EFFECT, SCREEN.0), x)
        };
        model.overview = screen(0);
        model.rooms = screen(1);
        model.automations = screen(2);
        model.audience = screen(AUDIENCE_SCREEN);
        present_audience(model, state);

        // while the keyboard dock is open the dialogs centre in the screen above it
        let free_height = if state.osk.open() { SCREEN.1 - KEYBOARD_DOCK_H } else { SCREEN.1 };
        let wifi = &state.wifi;
        // the card and the scrim move with the form's transition (ui-lib sheet.rs; the sheet's
        // variant is never set, see ui_model.rs); the step is the content's variant
        let slide = wifi.form.transition();
        model.wifi_step = Variant(wifi.step_variant());
        // the card hugs the step's content: its height from the design puts the card in the middle
        let sheet = wifi.form.sheet.with_content_height(state.sizes.height("#wifi-content", &wifi.step_variant()));
        model.wifi_card = Position::new(sheet.card_position(SCREEN, free_height), slide);
        model.wifi_scrim = Meter::new(wifi.form.sheet.scrim(), slide);
        model.wifi_scrim_taps = TapTarget(wifi.form.is_open());
        model.wifi_ssid = wifi.chosen().map(|n| n.ssid.clone()).unwrap_or_default();
        model.wifi_networks = list("#wifi/networks", &wifi.list);
        model.wifi_scrollbar = scrollbar("#wifi/scrollbar", &wifi.list);
        model.wifi_rescan = slot("#wifi/rescan", &wifi.rescan);
        model.wifi_password = slot("#wifi/password", wifi.password());
        model.wifi_connect = slot("#wifi/connect", &wifi.connect);
        model.wifi_cancel = slot("#wifi/cancel", &wifi.cancel);
        model.wifi_reveal = slot("#wifi/reveal", &wifi.reveal);

        // the device sheet: the card slides and the scrim fades with the sheet's transition
        // (no variant change, no new tree)
        let device = &state.device;
        let slide = device.container.transition();
        let container = device.container.with_content_height(state.sizes.height("#device-content", "state=default"));
        model.device_card = Position::new(container.card_position(SCREEN, free_height), slide);
        model.device_scrim = Meter::new(device.container.scrim(), slide);
        model.device_scrim_taps = TapTarget(device.container.is_open());
        // behind the Audience as the other tabs: a scene changes what a closed sheet says too
        if device.container.is_open() || !state.audience_shows() {
            present_device(model, state);
        }

        #[cfg(browser)]
        present_browser(model, state, free_height);

        // the settings: as the panel, the card from behind the right edge and the scrim
        let prefs = &state.prefs;
        let slide = prefs.sheet.transition();
        model.prefs_card = Position::new(prefs.sheet.card_position(SCREEN, free_height), slide);
        model.prefs_scrim = Meter::new(prefs.sheet.scrim(), slide);
        model.prefs_scrim_taps = TapTarget(prefs.sheet.is_open());
        model.prefs_close = slot("#prefs/close", &prefs.close);
        // the pages lie side by side in the design: each slides by the first one's width from
        // the first one's place
        let first = state.sizes.part("#prefs-content", "state=default", "#prefs/page-main");
        let (x, width) = first.map_or((0.0, 0.0), |f| (f.x, f.width));
        let page = |step: PrefsStep| ScreenView::new(prefs.pages.page(step as usize, PREFS_EFFECT, width), x);
        model.prefs_page_main = page(PrefsStep::Main);
        model.prefs_page_timezone = page(PrefsStep::TimeZone);
        model.prefs_back = slot("#prefs/back", &prefs.back);
        model.prefs_zones = list("#prefs/zones", &prefs.zone_list);
        model.prefs_zones_scrollbar = scrollbar("#prefs/zones-scrollbar", &prefs.zone_list);
        model.prefs_timezone = prefs.timezone.clone();
        model.prefs_hour24 = slot("#prefs/hour24", &prefs.hour24);
        model.prefs_units = slot("#prefs/units", &prefs.units);
        model.prefs_wifi = match state.wifi.state.as_ref() {
            Some(link) if !link.ssid.is_empty() => link.ssid.clone(),
            _ => "Not connected".to_string(),
        };
        model.prefs_look = crate::config::looks().label();
        model.prefs_about = prefs.about.clone();

        // an agenda event's panel: as the settings, the card from behind the right edge and the
        // scrim; an empty part out of the column; the body where the finger scrolled it
        let event = &state.agenda.event;
        let slide = event.sheet.transition();
        model.event_card = Position::new(event.sheet.card_position(SCREEN, free_height), slide);
        model.event_scrim = Meter::new(event.sheet.scrim(), slide);
        model.event_scrim_taps = TapTarget(event.is_open());
        model.event_close = slot("#event/close", &event.close);
        let d = &event.details;
        let shown = |text: &str| if text.is_empty() { DisplayState::Gone } else { DisplayState::Visible };
        model.event_title = d.title.clone();
        model.event_when = d.when.clone();
        (model.event_place, model.event_place_display) = (d.place.clone(), shown(&d.place));
        (model.event_link, model.event_link_display) = (d.link.clone(), shown(&d.link));
        (model.event_description, model.event_description_display) = (d.description.clone(), shown(&d.description));
        model.event_body = Scrolled::new(0.0, &event.body);
        // the steps are pages side by side in the design: each slides by the first one's width
        // from the first one's place (as the settings' pages)
        let first = state.sizes.part("#event-content", "state=default", "#event/page-details");
        let (x, width) = first.map_or((0.0, 0.0), |f| (f.x, f.width));
        let page = |step: EventStep| ScreenView::new(event.pages.page(step as usize, EVENT_EFFECT, width), x);
        model.event_page_details = page(EventStep::Details);
        model.event_page_qr = page(EventStep::Qr);
        model.event_page_calendar = page(EventStep::Calendar);
        model.event_page_confirm = page(EventStep::Confirm);
        // what each step offers (agenda_card.rs EventPanel)
        let gone = |on: bool| if on { DisplayState::Visible } else { DisplayState::Gone };
        let offers = &event.offers;
        (model.event_rsvp, model.event_rsvp_display) = (slot("#event/rsvp", &event.rsvp), gone(d.respond));
        (model.event_join, model.event_join_display) = (slot("#event/join", &event.join), gone(offers.join.is_some()));
        (model.event_directions, model.event_directions_display) = (slot("#event/directions", &event.directions), gone(offers.directions.is_some()));
        (model.event_delete, model.event_delete_display) = (slot("#event/delete", &event.delete), gone(offers.delete));
        (model.event_status, model.event_status_display) = (event.status_line().to_string(), shown(event.status_line()));
        (model.event_error, model.event_error_display) = (event.error.clone(), shown(&event.error));
        model.event_qr_title = event.qr_title.clone();
        model.event_qr_host = format!("Opens {}", event.qr_host);
        model.event_qr = event.qr_picture();
        model.event_back = slot("#event/back", &event.back);
        let (question, line) = event.confirm_texts();
        model.event_confirm_title = question.to_string();
        (model.event_confirm_text, model.event_confirm_text_display) = (line.to_string(), shown(line));
        model.event_cancel = slot("#event/cancel", &event.cancel);
        model.event_confirm = slot("#event/confirm", &event.confirm);
        model.event_access = event.access.clone();
        model.event_change_access = slot("#event/change-access", &event.change_access);
        model.event_disconnect = slot("#event/disconnect", &event.disconnect);

        present_routine(model, state, free_height);
        present_activity(model, state, free_height);
        present_game(model, state, free_height);

        // the screen's keyboard: the slot with the keys moves with the dock (ui-lib dock.rs)
        model.osk_keys_position = Position::new(state.osk.keys_position(SCREEN), state.osk.transition());
        model.osk_keys = slot("#osk/keys", &state.osk.keyboard);
    }
}

/// The Overview: the clock, the tiles' controls, the weather and the agenda.
fn present_overview(model: &mut UiModel, state: &State) {
    model.date = state.clock.date.clone();
    model.time = state.clock.time_text(state.prefs.hour24.value);
    model.sec = state.clock.sec_text(state.prefs.hour24.value);
    model.hours = state.clock.hours_text(state.prefs.hour24.value);
    model.minutes = state.clock.minutes_text();

    // the tiles: each control in its slot
    let d = &state.dash;
    model.climate_minus = slot("#climate/minus", &d.temp_minus);
    model.climate_plus = slot("#climate/plus", &d.temp_plus);
    model.climate_setpoint = format!("{}°", d.setpoint);
    model.climate_target = format!("Target · {}° indoors", d.setpoint);
    model.humidity_adjust = slot("#climate/humidity-adjust", &d.humidity_adjust);
    model.camera_open = slot("#camera/open", &d.open_feed);
    present_camera(model, state);
    model.entryway_light = slot("#entryway/light", &d.light);
    model.entryway_state = if d.light.value { "On" } else { "Off" }.to_string();
    // the tiles' titles: a device the house named shows that name
    model.climate_title = state.devices.tile_title(DeviceId::Climate).to_string();
    model.entryway_title = state.devices.tile_title(DeviceId::Entryway).to_string();
    model.bedroom_title = state.devices.tile_title(DeviceId::Bedroom).to_string();
    model.office_title = state.devices.tile_title(DeviceId::OfficeFan).to_string();
    model.bedroom_dimmer = slot("#bedroom/dimmer", &d.dimmer);
    model.bedroom_level = format!("{}%", d.dimmer.value.round());
    model.office_fan = slot("#office/fan", &d.fan);
    model.office_state = format!("On · {}", d.fan.value());

    present_weather(model, state.weather.as_ref(), state.house_link, state.prefs.units.value() == "°F");

    // the agenda (agenda.rs): the days' rows and their scrollbar, how old the agenda is when it is
    // not fresh; while no calendar is linked the card over them says so, with the setup page's
    // QR code when there is one and the house's data is linked
    let agenda = &state.agenda;
    let now = jiff::Timestamp::now();
    model.agenda = list("#agenda/list", &agenda.list);
    model.agenda_scrollbar = scrollbar("#agenda/scrollbar", &agenda.list);
    model.agenda_status = crate::agenda::status(agenda.agenda.as_ref(), state.house_link, now, &agenda.time_zone(), state.prefs.hour24.value);
    let card = crate::agenda::link_card(agenda.agenda.as_ref(), state.house_link);
    model.agenda_link = Meter::new(if card.is_some() { 100.0 } else { 0.0 }, None);
    model.agenda_qr = card.as_ref().and_then(|c| c.qr.as_ref()).and_then(|_| agenda.qr_picture());
    let card = card.unwrap_or(crate::agenda::LinkCard { title: String::new(), hint: String::new(), qr: None });
    model.agenda_link_title = card.title;
    model.agenda_link_hint = card.hint;
    model.agenda_account = slot_shown("#agenda/account", &agenda.account, agenda.linked());
}

/// What the device sheet says and controls.
fn present_device(model: &mut UiModel, state: &State) {
    let device = &state.device;
    model.device_symbol = slot("#device/symbol", &Symbol::new(device.view.symbol));
    model.device_content = Variant(device.content_variant());
    model.device_title = device.view.name.clone();
    model.device_edit = slot("#device/edit", &device.edit);
    model.device_name = slot("#device/name", device.name_field());
    model.device_subtitle = device.view.subtitle.clone();
    model.device_close = slot("#device/close", &device.close);
    model.device_state = device.view.state.clone();
    model.device_state_detail = device.view.detail.clone();
    model.device_state_list = list("#device/state-list", &device.state_list);
    model.device_state_scrollbar = scrollbar("#device/state-list-scrollbar", &device.state_list);
    model.device_info_list = list("#device/info-list", &device.info_list);
    model.device_info_scrollbar = scrollbar("#device/info-list-scrollbar", &device.info_list);
    model.device_more = slot("#device/more", &device.more);
    // the device's control: the dashboard's component, shown for the sheet's device only
    let of = |id: DeviceId| if device.device == id { DisplayState::Visible } else { DisplayState::Gone };
    model.device_light = slot("#device/light", &state.dash.light);
    model.device_light_shown = of(DeviceId::Entryway);
    model.device_dimmer = slot("#device/dimmer", &state.dash.dimmer);
    model.device_dimmer_shown = of(DeviceId::Bedroom);
    model.device_fan = slot("#device/fan", &state.dash.fan);
    model.device_fan_shown = of(DeviceId::OfficeFan);
    model.device_minus = slot("#device/minus", &state.dash.temp_minus);
    model.device_minus_shown = of(DeviceId::Climate);
    model.device_plus = slot("#device/plus", &state.dash.temp_plus);
    model.device_plus_shown = of(DeviceId::Climate);
}

/// The header's tabs in their slot, which the design draws for the three tabs of every house: the
/// bar with the Audience's is wider and lies over the slot's middle.
fn home_tabs(state: &State) -> Slot {
    const SLOT: &str = "#home/tabs";
    if state.tabs.labels.len() <= AUDIENCE_SCREEN {
        return slot(SLOT, &state.tabs);
    }
    tabs_with_audience(state, SLOT, Tabs::SET)
}

/// The bar of four tabs over the middle of the slot, in the look of `set`.
fn tabs_with_audience(state: &State, slot: &str, set: &'static str) -> Slot {
    let tabs = &state.tabs;
    let width = state.sizes.variant(Tabs::SET, &tabs.variant()).map(|(width, _)| width);
    let aside = state.sizes.frame("#home/tabs").zip(width).map_or(0.0, |(slot, width)| (slot.width - width) / 2.0);
    let item = ComponentItem::new(slot, set, tabs.variant()).animation(animation(tabs.transition())).cell(0, aside, 0.0);
    Slot::new(vec![tabs.parts(item)])
}

/// The Audience screen, only in a house that has an audience: the count, the connection, the two
/// scenes, a light for every phone and the sky. Behind another tab it stays as it was, so a phone
/// that joins there costs no frame.
fn present_audience(model: &mut UiModel, state: &State) {
    let audience = &state.audience;
    let there = state.tabs.labels.len() > AUDIENCE_SCREEN;
    let variant = Variant(if there { "state=shown" } else { "state=hidden" }.to_string());
    (model.audience_variant, model.audience_sky_variant) = (variant.clone(), variant);
    if !there {
        return model.audience_seats.clear();
    }
    let now = Now { lit: audience.lit(state.house_link), day: audience.day(), sky: seats::sky(&state.tabs, AUDIENCE_SCREEN) };
    model.audience_seats.set(now, || Places::of(&state.sizes));
    if !state.audience_shows() {
        return;
    }
    // the texts wait for the end of a dawn (Seats::dawning), unless there is nothing live to say
    let live = audience.live(state.house_link);
    let wait = model.audience_seats.dawning() && live && model.audience_count.live;
    if !wait {
        model.audience_count = Count { text: audience.count(state.house_link), live };
        model.audience_status = audience.status(state.house_link).to_string();
        model.audience_seats.labels = audience.buttons.each_ref().map(|button| button.label.clone());
    }
    // the components in light ink are sets of the app's design with the library's variants and
    // parts (design/audience-patch.js); the library has the icon buttons for a dark ground
    let light = |button: &IconButton| IconButton { kind: IconButtonKind::Scrim, ..button.clone() };
    let [morning, night] = [0, 1].map(|i| Button { label: model.audience_seats.labels[i].clone(), ..audience.buttons[i].clone() });
    model.audience_morning = slot_of("#audience/morning", "#audience-button", &morning);
    model.audience_night = slot_of("#audience/night", "#audience-button", &night);
    let d = &state.dash;
    model.audience_tabs = tabs_with_audience(state, "#audience/tabs", "#audience-tabs");
    model.audience_presence = slot_of("#audience/presence", "#audience-dropdown", &d.presence);
    model.audience_game = slot("#audience/game", &light(&d.game));
    model.audience_game_display = model.game_button_display;
    model.audience_wifi = slot("#audience/wifi", &light(&d.wifi));
    model.audience_talk = slot("#audience/talk", &d.talk);
    model.audience_door = slot("#audience/door", &light(&d.door_details));
    model.audience_settings = slot("#audience/settings", &light(&d.settings));
}

/// `component` in the slot frame `slot` as `slot()` has it, drawn with the variants of `set`.
fn slot_of<C: Slotted>(slot: &str, set: &'static str, component: &C) -> Slot {
    let item = ComponentItem::new(slot, set, component.variant()).animation(animation(component.transition()));
    Slot::new(vec![component.parts(item)])
}

/// The Rooms screen: the room tabs while there are two rooms or more, the chosen room's name and
/// summary, a tile per device; the slots without a device are hidden.
fn present_rooms(model: &mut UiModel, rooms: &crate::rooms::Rooms) {
    use everyware_ui::tile::Tile;
    model.rooms_tabs = match &rooms.tabs {
        Some(tabs) => slot("#rooms/tabs", tabs),
        None => slot_shown("#rooms/tabs", &Tabs::new(["", ""]), false),
    };
    let room = rooms.selected();
    model.rooms_title = room.map_or_else(|| "No devices yet".to_string(), |r| r.name.clone());
    model.rooms_summary = room.map_or_else(|| "Waiting for the house's devices".to_string(), |r| r.summary());
    let tiles = [
        &mut model.rooms_tile_1,
        &mut model.rooms_tile_2,
        &mut model.rooms_tile_3,
        &mut model.rooms_tile_4,
        &mut model.rooms_tile_5,
        &mut model.rooms_tile_6,
    ];
    let empty = Tile::default().sized(everyware_ui::tile::TileSize::Wide);
    for (i, field) in tiles.into_iter().enumerate() {
        let name = format!("#rooms/tile-{}", i + 1);
        *field = match room.and_then(|r| r.devices.get(i)) {
            Some(d) => slot(&name, &d.tile),
            None => slot_shown(&name, &empty, false),
        };
    }
}

/// The Automations screen and the scenes of a room: a card or a line without a scene or an event
/// is gone, a scene on its way says so in place of its arrow.
fn present_automations(model: &mut UiModel, state: &State) {
    use everyware_ui::button::{Button, ButtonKind};
    let automations = &state.automations;
    let shown = |on: bool| if on { DisplayState::Visible } else { DisplayState::Gone };
    let cards = [
        (&mut model.automations_scene_1, &mut model.automations_scene_1_title, &mut model.automations_scene_1_subtitle, &mut model.automations_scene_1_run),
        (&mut model.automations_scene_2, &mut model.automations_scene_2_title, &mut model.automations_scene_2_subtitle, &mut model.automations_scene_2_run),
        (&mut model.automations_scene_3, &mut model.automations_scene_3_title, &mut model.automations_scene_3_subtitle, &mut model.automations_scene_3_run),
        (&mut model.automations_scene_4, &mut model.automations_scene_4_title, &mut model.automations_scene_4_subtitle, &mut model.automations_scene_4_run),
    ];
    for (i, (card, title, subtitle, run)) in cards.into_iter().enumerate() {
        let scene = automations.card(i);
        *card = shown(scene.is_some());
        let (name, note, running) = scene.unwrap_or_default();
        (*title, *subtitle) = (name.to_string(), note.to_string());
        *run = if running { "…" } else if i == 0 { "Run ↗" } else { "↗" }.to_string();
    }
    let lines = [
        (&mut model.automations_activity_1, &mut model.automations_activity_1_event, &mut model.automations_activity_1_time),
        (&mut model.automations_activity_2, &mut model.automations_activity_2_event, &mut model.automations_activity_2_time),
        (&mut model.automations_activity_3, &mut model.automations_activity_3_event, &mut model.automations_activity_3_time),
    ];
    let mut activity = automations.activity(jiff::Timestamp::now(), &state.agenda.time_zone()).into_iter();
    for (line, event, time) in lines {
        let next = activity.next();
        *line = shown(next.is_some());
        (*event, *time) = next.unwrap_or_default();
    }
    model.automations_routines = list("#automations/routines", &automations.routines);
    model.automations_routines_scrollbar = scrollbar("#automations/routines-scrollbar", &automations.routines);
    let empty = Button::new(ButtonKind::Secondary, "");
    for (i, field) in [&mut model.rooms_scene_1, &mut model.rooms_scene_2, &mut model.rooms_scene_3].into_iter().enumerate() {
        let scene = automations.room_scenes.get(i).filter(|_| state.rooms.selected().is_some());
        *field = slot_shown(&format!("#rooms/scene-{}", i + 1), scene.unwrap_or(&empty), scene.is_some());
    }
}

/// The sheet of the activity log: a dialog with the list, its scrollbar and the close button.
fn present_activity(model: &mut UiModel, state: &State, free_height: f32) {
    let activity = &state.activity;
    let slide = activity.sheet.transition();
    let sheet = activity.sheet.with_content_height(state.sizes.height("#activity-content", "state=default"));
    model.activity_card = Position::new(sheet.card_position(SCREEN, free_height), slide);
    model.activity_scrim = Meter::new(sheet.scrim(), slide);
    model.activity_scrim_taps = TapTarget(activity.is_open());
    model.activity_close = slot("#activity/close", &activity.close);
    model.activity_list = list("#activity/list", &activity.list);
    model.activity_scrollbar = scrollbar("#activity/scrollbar", &activity.list);
}

/// The sheet of a routine: a dialog as the Wi-Fi sheet, its pages side by side as the settings';
/// a field the trigger does not have is not shown.
fn present_routine(model: &mut UiModel, state: &State, free_height: f32) {
    use crate::routine::{PAGE_CHOICES, PAGE_FORM};
    let routine = &state.routine;
    model.automations_add = slot("#automations/add", &routine.add);
    let slide = routine.form.transition();
    let sheet = routine.form.sheet.with_content_height(state.sizes.height("#routine-content", "state=default"));
    model.routine_card = Position::new(sheet.card_position(SCREEN, free_height), slide);
    model.routine_scrim = Meter::new(sheet.scrim(), slide);
    model.routine_scrim_taps = TapTarget(routine.is_open());
    let first = state.sizes.part("#routine-content", "state=default", "#routine/page-form");
    let (x, width) = first.map_or((0.0, 0.0), |f| (f.x, f.width));
    let page = |i: usize| ScreenView::new(routine.pages.page(i, PREFS_EFFECT, width), x);
    model.routine_page_form = page(PAGE_FORM);
    model.routine_page_choices = page(PAGE_CHOICES);
    model.routine_title = routine.title().to_string();
    let slots = [
        &mut model.routine_when,
        &mut model.routine_value,
        &mut model.routine_sensor,
        &mut model.routine_device_1,
        &mut model.routine_action_1,
        &mut model.routine_device_2,
        &mut model.routine_action_2,
    ];
    for ((field, row, shown), slot) in routine.fields().zip(slots) {
        *slot = slot_shown(field.node(), row, shown);
    }
    model.routine_name = slot("#routine/name", routine.form.field(0));
    model.routine_message = routine.message.clone();
    model.routine_cancel = slot("#routine/cancel", &routine.cancel);
    model.routine_save = slot("#routine/save", &routine.save);
    model.routine_delete = slot_shown("#routine/delete", &routine.delete, routine.is_edit());
    model.routine_back = slot("#routine/back", &routine.back);
    model.routine_choices_title = routine.choices_title.clone();
    model.routine_choices = list("#routine/choices", &routine.choices);
    model.routine_choices_scrollbar = scrollbar("#routine/choices-scrollbar", &routine.choices);
}

/// The weather widget. Before the first message it says so; the chart and the icon keep the
/// design's preview until then. Without the house link the values stay and the details line
/// says the data is not live.
fn present_weather(model: &mut UiModel, weather: Option<&Weather>, house_link: bool, fahrenheit: bool) {
    // the settings' unit (°C or °F); the bundle sends °C
    let t = |c: f64| if fahrenheit { c * 9.0 / 5.0 + 32.0 } else { c };
    let Some(w) = weather else {
        model.weather_place = String::new();
        model.weather_temp = "–".to_string();
        model.weather_condition = "Waiting for the weather".to_string();
        model.weather_details = if house_link { "from the weather bundle" } else { "no link to the house's data" }.to_string();
        return;
    };
    model.weather_place = w.place.clone();
    model.weather_icon = slot("#weather/icon", &Picture::of(w.code));
    model.weather_temp = format!("{:.0}°", t(w.temperature_c));
    model.weather_condition = words(w.code).to_string();
    model.weather_details = if house_link {
        format!("Feels {:.0}° · {:.0} % · {:.0} km/h", t(w.apparent_c), w.humidity_percent, w.wind_kmh)
    } else {
        format!("Last reading {} · no link to the house's data", w.time)
    };
    let chart = bars(w.hourly.iter().map(|h| (h.temperature_c, h.precipitation_percent)));
    model.weather_chart = slot("#weather/chart", &chart);
    // the times under the bars: the first, the middle and the last hour
    let label = |i: usize| w.hourly.get(i).map(|h| format!("{:02}:00", h.hour)).unwrap_or_default();
    model.weather_t1 = label(0);
    model.weather_t2 = label(12);
    model.weather_t3 = label(23);
}

/// The camera (camera.rs): the tile's zone, chip and offline state, and the full view with its
/// zone while it is open.
fn present_camera(model: &mut UiModel, state: &State) {
    let camera = &state.camera;
    let shown = |b: bool| if b { DisplayState::Visible } else { DisplayState::Gone };
    // camera-app draws the zones while it is connected; without it the panel says offline
    let zones = crate::config::wayland_zones() && camera.zones();
    model.camera_zone = zones;
    model.camera_live = shown(camera.link.on);
    model.camera_offline = shown(!zones);
    model.camera_live_feed = zones && camera.always_live;
    // the view slides with the library's overlay transitions; its zone is on while it rests on
    // the screen or slides out (camera.rs CameraView)
    model.camera_view = Position::new((0.0, camera.y()), camera.overlay.transition());
    model.camera_view_zone = crate::config::wayland_zones() && camera.live_zone();
    model.camera_view_offline = shown(!zones);
    model.camera_view_live = shown(camera.link.on);
    model.camera_view_close = slot("#camera-view/close", &camera.close);
}

/// The game's dialog: the card from below, the scrim, the zone of the game's picture while the
/// dialog is open (closed, the game pauses), the keys' buttons.
fn present_game(model: &mut UiModel, state: &State, free_height: f32) {
    let game = &state.game;
    let slide = game.sheet.transition();
    // the card hugs the content: its height from the design puts the card in the middle
    let sheet = game.sheet.with_content_height(state.sizes.height("#game-content", "state=default"));
    model.game_card = Position::new(sheet.card_position(SCREEN, free_height), slide);
    model.game_scrim = Meter::new(game.sheet.scrim(), slide);
    model.game_scrim_taps = TapTarget(game.sheet.is_open());
    model.game_close = slot("#game/close", &game.close);
    model.game_status = game.status.clone();
    // the zone only while a game runs: a game that ended leaves no frozen frame over the status
    model.game_zone = crate::config::wayland_zones() && game.sheet.is_open() && game.reach.runs();
    let [up, down, left, right] = &game.pad.buttons;
    model.game_up = slot("#game/up", up);
    model.game_down = slot("#game/down", down);
    model.game_left = slot("#game/left", left);
    model.game_right = slot("#game/right", right);
    model.game_fire = slot("#game/fire", &game.fire);
    model.game_use = slot("#game/use", &game.use_key);
}

/// The browser's panel (built with the cfg browser): the card from behind its edge, the scrim
/// fading, with the sheet's transition; the browser's zone and its loader.
#[cfg(browser)]
fn present_browser(model: &mut UiModel, state: &State, free_height: f32) {
    use everyware_ui::transitions::{Change, ComponentKind};
    let panel = &state.panel;
    let slide = panel.transition();
    model.panel_card = Position::new(panel.card_position(SCREEN, free_height), slide);
    model.panel_scrim = Meter::new(panel.scrim(), slide);
    model.panel_scrim_taps = TapTarget(panel.is_open());
    let browser = &state.browser;
    model.panel_title = browser.title();
    model.panel_close = slot("#panel/close", &browser.close);
    // the browser's zone only once its page shows: while it loads Cog gets no frame
    // callbacks and draws nothing, the loader stands in its place (no white flash)
    model.browser_zone = crate::config::wayland_zones() && panel.is_open() && !browser.is_loading();
    model.panel_loading = if browser.is_loading() {
        Meter::new(100.0, None)
    } else {
        Meter::new(0.0, everyware_ui::transitions::transition(ComponentKind::Skeleton, Change::Hide))
    };
    model.panel_skeleton_1 = slot("#panel/skeleton-1", &browser.skeletons[0]);
    model.panel_skeleton_2 = slot("#panel/skeleton-2", &browser.skeletons[1]);
    model.panel_skeleton_3 = slot("#panel/skeleton-3", &browser.skeletons[2]);
    model.panel_skeleton_4 = slot("#panel/skeleton-4", &browser.skeletons[3]);
}
