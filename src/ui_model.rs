/*
 * smarthome-app: the UI model, one field per Figma layer the app writes to or taps.
 * Layer names: Figma file "Smart HOme ui" (key in vendor/sdv-everyware/everyware/scripts/figma-key);
 * the library components (#button, #input-field, #keyboard, ...) come from
 * vendor/sdv-everyware/ui-lib/design/components-patch.js, #wifi from keyboard-patch.js,
 * the dashboard's slots and the texts the app sets from dashboard-patch.js.
 */

use customizations::render_customizations::DisplayState;
use customizations::{Customizer, DesignDocument, DesignDocumentRoot, UpdatePolicy};
use derive_customizations::DesignDocument;
use har_platform_api::looper::DisplayId;
use crate::seats::{Count, CountCustomizer, Seats};
use har_ui_model_derive::HarUiModel;
use har_ui_model_derive::NoDesignTokensOrVariables;
use customizations::render_customizations::List;
use customizations::AnimationOverride;
use everyware_ui::{FollowOpacityCustomizer, FollowPositionCustomizer, Meter, Position, ScreenCustomizer, ScreenView, Scrolled, ScrolledCustomizer, Slot, SlotCustomizer, TapTarget, TapTargetCustomizer, Variant};
use customizations::render_customizations::RenderCustomization;
use customizations::{CustomizerOutput, ExternalImageContent, ImageContentData};
use std::collections::HashMap;
use std::time::Duration;

/// Zone tag of the camera tile: the content tag a Wayland client names in har_zone, not the
/// layer's name. camera-app binds it (camera.rs ZONE_TILE).
pub const ZONE_CAMERA_TAG: &str = crate::camera::ZONE_TILE;
/// Zone tag of the panel's browser (#panel/browser, experimental, built with the cfg browser):
/// with it every ordinary Wayland app (xdg-shell, the browser) binds to it (main.rs,
/// BridgeConfig::xdg_default_tag).
#[cfg(browser)]
pub const ZONE_BROWSER_TAG: &str = "#zone/browser";

/// Turns a node into a zone: every ~33 ms it re-applies ExternalImage(ZONE_CAMERA_TAG), so
/// harry puts an ExternalImage entry in the display list, the looper tells the Wayland bridge
/// the scene is visible and the bridge composites the client's frames there. With false the
/// node keeps its design fill.
#[derive(Clone, Debug, Default)]
pub struct ZoneCustomizer {}

impl Customizer<bool> for ZoneCustomizer {
    fn format(&mut self, enabled: bool) -> CustomizerOutput {
        zone(ZONE_CAMERA_TAG, enabled)
    }
}

/// The panel's browser (#panel/browser) as a zone, ZoneCustomizer's twin for ZONE_BROWSER_TAG.
/// The presenter turns it on only while the panel is open: without the tag in the display list
/// the looper reports the scene hidden and the browser gets no frame callbacks (idle).
#[cfg(browser)]
#[derive(Clone, Debug, Default)]
pub struct BrowserZoneCustomizer {}

#[cfg(browser)]
impl Customizer<bool> for BrowserZoneCustomizer {
    fn format(&mut self, enabled: bool) -> CustomizerOutput {
        zone(ZONE_BROWSER_TAG, enabled)
    }
}

/// The camera's full view (#camera-view/picture) as the zone camera::ZONE_LIVE: on while the
/// view rests on the screen and while it slides out (camera.rs CameraView), never switched in
/// the middle of a slide. Applied once, whatever --zone-redraw says, as the game's zone: the
/// camera's frames drive the redraws.
#[derive(Clone, Debug, Default)]
pub struct CameraViewZoneCustomizer {}

impl Customizer<bool> for CameraViewZoneCustomizer {
    fn format(&mut self, enabled: bool) -> CustomizerOutput {
        if enabled {
            CustomizerOutput::new_finished(RenderCustomization::ExternalImage(ExternalImageContent::new(crate::camera::ZONE_LIVE)))
        } else {
            CustomizerOutput::new_finished(RenderCustomization::Display(DisplayState::Visible))
        }
    }
}

/// The game's picture (#game/picture) as a zone of game::ZONE_TAG. On only while the game's
/// dialog is open and a game runs: closed, the looper reports the scene hidden and the game
/// pauses itself (doom-app). Applied once, whatever --zone-redraw says: the game's frames drive
/// the redraws, so an open dialog costs a redraw per game frame and no timer on top of it (the
/// timer is for the browser, whose touch it once seemed to need).
#[derive(Clone, Debug, Default)]
pub struct GameZoneCustomizer {}

impl Customizer<bool> for GameZoneCustomizer {
    fn format(&mut self, enabled: bool) -> CustomizerOutput {
        if enabled {
            CustomizerOutput::new_finished(RenderCustomization::ExternalImage(ExternalImageContent::new(crate::game::ZONE_TAG)))
        } else {
            CustomizerOutput::new_finished(RenderCustomization::Display(DisplayState::Visible))
        }
    }
}

/// A node as the zone `tag`, or its design fill.
fn zone(tag: &str, enabled: bool) -> CustomizerOutput {
    if enabled {
        let image = RenderCustomization::ExternalImage(ExternalImageContent::new(tag));
        // --zone-redraw. timer (default): every 33 ms, as the cluster's ego car (harry-app-core
        // EgoCarCustomizer). It costs ~90 % of a core with an idle zone (the whole dashboard
        // redrawn ~30 times a second). frames: applied once (new_finished), the bridge's
        // client frames drive the redraws and an idle zone costs ~9 %. Tried once-only
        // 2026-11-07 on the RB3 and Cog seemed to ignore touch (synthetic input only), so
        // timer stays the default until a finger test says otherwise.
        match crate::config::zone_redraw() {
            crate::config::ZoneRedraw::Timer => {
                CustomizerOutput::new_update_in(image, Duration::from_millis(33))
            }
            crate::config::ZoneRedraw::Frames => CustomizerOutput::new_finished(image),
        }
    } else {
        CustomizerOutput::new_finished(RenderCustomization::Display(DisplayState::Visible))
    }
}

/// A picture the app made for a plain frame of the design (the agenda's QR code), or none.
pub type Picture = Option<ImageContentData>;

/// A picture on its frame, or without one the frame out of its column (display gone: the
/// texts under it move up). harry draws a picture on a plain frame only.
#[derive(Clone, Debug, Default)]
pub struct PictureCustomizer {}

impl Customizer<Picture> for PictureCustomizer {
    fn format(&mut self, picture: Picture) -> CustomizerOutput {
        match picture {
            Some(image) => image.into(),
            None => CustomizerOutput::new_finished(RenderCustomization::Display(DisplayState::Gone)),
        }
    }
}

/// First value of a UI model field, before the presenter runs.
trait Initial {
    fn initial() -> Self;
}

impl Initial for String {
    fn initial() -> Self {
        String::new()
    }
}

impl Initial for () {
    fn initial() -> Self {}
}

impl Initial for DisplayState {
    fn initial() -> Self {
        DisplayState::Visible
    }
}

impl Initial for Variant {
    fn initial() -> Self {
        Variant("state=closed".to_string())
    }
}

impl Initial for AnimationOverride {
    fn initial() -> Self {
        AnimationOverride::DisableAnimation
    }
}

impl Initial for TapTarget {
    fn initial() -> Self {
        TapTarget(false)
    }
}

impl Initial for Picture {
    fn initial() -> Self {
        None
    }
}

impl Initial for Count {
    fn initial() -> Self {
        Count::default()
    }
}

impl Initial for Slot {
    fn initial() -> Self {
        List::new(Vec::new())
    }
}

/// The fields as `name: type = "layer" [interactive] [["Customizer"]] [= initial];`: one line per
/// layer, and new() gives every field its initial value (the type's, or the one given: a
/// variant whose set has more properties than the library's `state`). A field may have
/// attributes before it (`#[cfg(browser)]`): they go on the field and on its initial value.
/// The type is a single token (`tt`, not `ty`): a `ty` fragment reaches the derive macros
/// wrapped in an invisible group, which DesignDocument does not accept as a field type.
macro_rules! ui_model {
    (@init $ty:tt) => { <$ty as Initial>::initial() };
    (@init $ty:tt, $init:expr) => { $init };
    (nested { $($nested:ident: $nested_ty:tt;)* } $($(#[$attr:meta])* $field:ident: $ty:tt = $node:literal $($interactive:ident)? $([$customizer:literal])? $(= $init:expr)?;)*) => {
        #[derive(DesignDocument, Debug, HarUiModel, NoDesignTokensOrVariables)]
        #[DesignDocument(root)]
        pub struct UiModel {
            customizers: UiModelCustomizers,
            display_map: HashMap<DisplayId, String>,
            $($(#[$attr])* #[Design(node = $node $(, $interactive)? $(, customizer = $customizer)?)] pub $field: $ty,)*
            $(#[Design(nested = true)] pub $nested: $nested_ty,)*
        }

        impl UiModel {
            pub fn new(display_map: HashMap<DisplayId, String>) -> Self {
                UiModel {
                    customizers: Default::default(),
                    display_map,
                    $($(#[$attr])* $field: ui_model!(@init $ty $(, $init)?),)*
                    $($nested: Default::default(),)*
                }
            }
        }
    };
}

ui_model! {
    // many nodes that say the same, one field: what moves on the Audience screen (seats.rs)
    nested { audience_seats: Seats; }
    title: String = "#home/title";
    date: String = "#home/date";
    time: String = "#home/time";
    sec: String = "#home/sec";
    // the hours and the minutes apart, for a look that sets them on two lines (the others
    // draw #home/time and have no such nodes)
    hours: String = "#home/hours";
    minutes: String = "#home/minutes";

    // status row: library components in their slots (everyware_ui): harry clones the
    // component into the slot and customizes the clone on its own; taps come by the slot's name
    presence: Slot = "#status/presence" ["SlotCustomizer"];
    wifi_indicator: Slot = "#status/wifi" ["SlotCustomizer"];
    // the game button, left of the Wi-Fi indicator (design/game-patch.js); out of the row (gone)
    // when the image has no game (config::game)
    game_button: Slot = "#status/game" ["SlotCustomizer"];
    game_button_display: DisplayState = "#status/game" = DisplayState::Gone;

    // climate
    climate_minus: Slot = "#climate/minus" ["SlotCustomizer"];
    climate_plus: Slot = "#climate/plus" ["SlotCustomizer"];
    climate_setpoint: String = "#climate/setpoint";
    climate_target: String = "#climate/target";
    humidity_adjust: Slot = "#climate/humidity-adjust" ["SlotCustomizer"];

    // camera, rooms, door, settings, intercom
    camera_open: Slot = "#camera/open" ["SlotCustomizer"];
    // a tap target of the camera for a design without the open button (a line, a chip)
    _camera_tap: () = "#camera/tap" interactive;
    entryway_light: Slot = "#entryway/light" ["SlotCustomizer"];
    entryway_state: String = "#entryway/state";
    bedroom_dimmer: Slot = "#bedroom/dimmer" ["SlotCustomizer"];
    bedroom_level: String = "#bedroom/level";
    office_fan: Slot = "#office/fan" ["SlotCustomizer"];
    office_state: String = "#office/state";
    // the tiles' headers: a tap opens the device's sheet (#device)
    // the tiles' titles: the house's name for the device, else the design's text
    climate_title: String = "#climate/title";
    entryway_title: String = "#entryway/title";
    bedroom_title: String = "#bedroom/title";
    office_title: String = "#office/title";
    _climate_header: () = "#climate/header" interactive;
    _entryway_header: () = "#entryway/header" interactive;
    _bedroom_header: () = "#bedroom/header" interactive;
    _office_header: () = "#office/header" interactive;
    door_details: Slot = "#door/details" ["SlotCustomizer"];
    settings: Slot = "#settings" ["SlotCustomizer"];
    // The header's tabs and the screens behind them (design/screens-patch.js; ui-lib tabs.rs,
    // screens.rs). Rooms and Automations are instances of sets with state=hidden/shown: shown
    // once, then the screens' effect fades (or moves) each screen; at opacity 0 a screen is not
    // drawn and takes no taps.
    home_tabs: Slot = "#home/tabs" ["SlotCustomizer"];
    overview: ScreenView = "#overview" ["ScreenCustomizer"] = ScreenView { opacity: Meter::new(100.0, None), x: None };
    rooms: ScreenView = "#rooms" ["ScreenCustomizer"] = ScreenView::default();
    rooms_variant: Variant = "#rooms" = Variant("state=shown".to_string());
    automations: ScreenView = "#automations" ["ScreenCustomizer"] = ScreenView::default();
    // The Rooms screen (rooms.rs): the room tabs (hidden with fewer than two rooms), the chosen
    // room's name and summary, its devices' tiles (the slots without a device hidden)
    rooms_tabs: Slot = "#rooms/tabs" ["SlotCustomizer"];
    rooms_title: String = "#rooms/title";
    rooms_summary: String = "#rooms/summary";
    rooms_tile_1: Slot = "#rooms/tile-1" ["SlotCustomizer"];
    rooms_tile_2: Slot = "#rooms/tile-2" ["SlotCustomizer"];
    rooms_tile_3: Slot = "#rooms/tile-3" ["SlotCustomizer"];
    rooms_tile_4: Slot = "#rooms/tile-4" ["SlotCustomizer"];
    rooms_tile_5: Slot = "#rooms/tile-5" ["SlotCustomizer"];
    rooms_tile_6: Slot = "#rooms/tile-6" ["SlotCustomizer"];
    // the scenes for one room, under its tiles (automations.rs)
    rooms_scene_1: Slot = "#rooms/scene-1" ["SlotCustomizer"];
    rooms_scene_2: Slot = "#rooms/scene-2" ["SlotCustomizer"];
    rooms_scene_3: Slot = "#rooms/scene-3" ["SlotCustomizer"];
    automations_variant: Variant = "#automations" = Variant("state=shown".to_string());
    // The Audience screen (audience.rs), empty (state=hidden) until the house has an audience: the
    // count, the connection, the buttons of the two scenes; the lights and the sky are
    // audience_seats. In its sky the header and the bottom bar are there again in light ink: the
    // slots of both
    audience: ScreenView = "#audience" ["ScreenCustomizer"] = ScreenView::default();
    audience_variant: Variant = "#audience" = Variant("state=hidden".to_string());
    audience_count: Count = "#audience/count" ["CountCustomizer"];
    audience_status: String = "#audience/status";
    audience_morning: Slot = "#audience/morning" ["SlotCustomizer"];
    audience_night: Slot = "#audience/night" ["SlotCustomizer"];
    audience_sky_variant: Variant = "#audience/night-sky" = Variant("state=hidden".to_string());
    audience_tabs: Slot = "#audience/tabs" ["SlotCustomizer"];
    audience_presence: Slot = "#audience/presence" ["SlotCustomizer"];
    audience_game: Slot = "#audience/game" ["SlotCustomizer"];
    audience_game_display: DisplayState = "#audience/game" = DisplayState::Gone;
    audience_wifi: Slot = "#audience/wifi" ["SlotCustomizer"];
    audience_talk: Slot = "#audience/talk" ["SlotCustomizer"];
    audience_door: Slot = "#audience/door" ["SlotCustomizer"];
    audience_settings: Slot = "#audience/settings" ["SlotCustomizer"];
    // The Automations screen (automations.rs): the scene cards (a tap runs the scene; its run text
    // says when it is on its way), the last events, the routines with a switch each and their
    // scrollbar (a drag may start between the rows)
    automations_scene_1: DisplayState = "#automations/scene-1" = DisplayState::Gone;
    _automations_scene_1_tap: () = "#automations/scene-1" interactive;
    automations_scene_1_title: String = "#automations/scene-1/title";
    automations_scene_1_subtitle: String = "#automations/scene-1/subtitle";
    automations_scene_1_run: String = "#automations/scene-1/run";
    automations_scene_2: DisplayState = "#automations/scene-2" = DisplayState::Gone;
    _automations_scene_2_tap: () = "#automations/scene-2" interactive;
    automations_scene_2_title: String = "#automations/scene-2/title";
    automations_scene_2_subtitle: String = "#automations/scene-2/subtitle";
    automations_scene_2_run: String = "#automations/scene-2/run";
    automations_scene_3: DisplayState = "#automations/scene-3" = DisplayState::Gone;
    _automations_scene_3_tap: () = "#automations/scene-3" interactive;
    automations_scene_3_title: String = "#automations/scene-3/title";
    automations_scene_3_subtitle: String = "#automations/scene-3/subtitle";
    automations_scene_3_run: String = "#automations/scene-3/run";
    automations_scene_4: DisplayState = "#automations/scene-4" = DisplayState::Gone;
    _automations_scene_4_tap: () = "#automations/scene-4" interactive;
    automations_scene_4_title: String = "#automations/scene-4/title";
    automations_scene_4_subtitle: String = "#automations/scene-4/subtitle";
    automations_scene_4_run: String = "#automations/scene-4/run";
    automations_activity_1: DisplayState = "#automations/activity-1" = DisplayState::Gone;
    automations_activity_1_event: String = "#automations/activity-1/event";
    automations_activity_1_time: String = "#automations/activity-1/time";
    automations_activity_2: DisplayState = "#automations/activity-2" = DisplayState::Gone;
    automations_activity_2_event: String = "#automations/activity-2/event";
    automations_activity_2_time: String = "#automations/activity-2/time";
    automations_activity_3: DisplayState = "#automations/activity-3" = DisplayState::Gone;
    automations_activity_3_event: String = "#automations/activity-3/event";
    automations_activity_3_time: String = "#automations/activity-3/time";
    // "View all" (a frame around the text, as high as a finger): the sheet of the whole log
    _automations_activity_all_tap: () = "#automations/activity-all" interactive;
    automations_routines: Slot = "#automations/routines" interactive ["SlotCustomizer"];
    automations_routines_scrollbar: Slot = "#automations/routines-scrollbar" ["SlotCustomizer"];
    automations_add: Slot = "#automations/add" ["SlotCustomizer"];
    // The sheet of a routine (routine.rs): #routine, the library's #sheet as a dialog with
    // #routine-content in it (design/routine-patch.js); the form and the choices of a field are
    // pages that slide, as the settings'. Each field is a row of its own in a slot.
    routine_scrim: Meter = "#routine/scrim" ["FollowOpacityCustomizer"] = Meter::new(0.0, None);
    routine_scrim_taps: TapTarget = "#routine/scrim" ["TapTargetCustomizer"];
    routine_card: Position = "#routine/card" ["FollowPositionCustomizer"] = Position::new(crate::routine::ROUTINE_LAYOUT.closed(crate::state::SCREEN), None);
    _routine_card_tap: () = "#routine/card" interactive;
    routine_page_form: ScreenView = "#routine/page-form" ["ScreenCustomizer"] = ScreenView { opacity: Meter::new(100.0, None), x: None };
    routine_page_choices: ScreenView = "#routine/page-choices" ["ScreenCustomizer"] = ScreenView::default();
    routine_title: String = "#routine/title";
    routine_when: Slot = "#routine/when" ["SlotCustomizer"];
    routine_value: Slot = "#routine/value" ["SlotCustomizer"];
    routine_sensor: Slot = "#routine/sensor" ["SlotCustomizer"];
    routine_device_1: Slot = "#routine/device-1" ["SlotCustomizer"];
    routine_action_1: Slot = "#routine/action-1" ["SlotCustomizer"];
    routine_device_2: Slot = "#routine/device-2" ["SlotCustomizer"];
    routine_action_2: Slot = "#routine/action-2" ["SlotCustomizer"];
    routine_name: Slot = "#routine/name" ["SlotCustomizer"];
    routine_message: String = "#routine/message";
    routine_cancel: Slot = "#routine/cancel" ["SlotCustomizer"];
    routine_save: Slot = "#routine/save" ["SlotCustomizer"];
    routine_delete: Slot = "#routine/delete" ["SlotCustomizer"];
    routine_back: Slot = "#routine/back" ["SlotCustomizer"];
    routine_choices_title: String = "#routine/choices-title";
    // interactive: a drag may start between the rows
    routine_choices: Slot = "#routine/choices" interactive ["SlotCustomizer"];
    routine_choices_scrollbar: Slot = "#routine/choices-scrollbar" ["SlotCustomizer"];
    // The sheet of the activity log (activity.rs): #activity, the library's #sheet as a dialog
    // with #activity-content in it (design/activity-patch.js).
    activity_scrim: Meter = "#activity/scrim" ["FollowOpacityCustomizer"] = Meter::new(0.0, None);
    activity_scrim_taps: TapTarget = "#activity/scrim" ["TapTargetCustomizer"];
    activity_card: Position = "#activity/card" ["FollowPositionCustomizer"] = Position::new(crate::activity::ACTIVITY_LAYOUT.closed(crate::state::SCREEN), None);
    _activity_card_tap: () = "#activity/card" interactive;
    activity_close: Slot = "#activity/close" ["SlotCustomizer"];
    // interactive: a drag may start between the rows
    activity_list: Slot = "#activity/list" interactive ["SlotCustomizer"];
    activity_scrollbar: Slot = "#activity/scrollbar" ["SlotCustomizer"];
    // --wayland-zones: the tile's picture shows camera-app's still (a zone) while camera-app is
    // connected (camera.rs). A frame, not a rectangle (dashboard-patch.js): harry draws an
    // external image only on a plain frame. The scrim and the caption with #camera/open are
    // drawn after it, on top of the client's frames.
    camera_zone: bool = "#camera/feed" ["ZoneCustomizer"] = false;
    // the tile's LIVE chip while the camera delivers; its offline state while no camera-app is
    // connected (camera-app draws its own into the zone when the camera is missing)
    camera_live: DisplayState = "#camera/live" = DisplayState::Gone;
    camera_offline: DisplayState = "#camera/offline";
    // the camera live on the screen itself, for a design whose background it is: the zone
    // ZONE_LIVE, on while the camera app is connected (camera.rs always_live)
    camera_live_feed: bool = "#camera/live-feed" ["CameraViewZoneCustomizer"] = false;
    // The camera's full view (design/camera-patch.js): the whole screen, below it while closed;
    // it slides in and out as a sheet's card (camera.rs CameraView). Its picture is the zone
    // ZONE_LIVE (live video, while the view rests or slides out); the band with the chip and
    // close over it.
    camera_view: Position = "#camera-view" ["FollowPositionCustomizer"] = Position::new((0.0, crate::camera::CLOSED_Y), None);
    camera_view_zone: bool = "#camera-view/picture" ["CameraViewZoneCustomizer"] = false;
    camera_view_offline: DisplayState = "#camera-view/offline" = DisplayState::Gone;
    camera_view_live: DisplayState = "#camera-view/live" = DisplayState::Gone;
    camera_view_close: Slot = "#camera-view/close" ["SlotCustomizer"];
    talk: Slot = "#intercom/talk" ["SlotCustomizer"];

    // weather (Open-Meteo): the widget in place of the energy one
    weather_place: String = "#weather/place";
    weather_icon: Slot = "#weather/icon" ["SlotCustomizer"];
    weather_temp: String = "#weather/temp";
    weather_condition: String = "#weather/condition";
    weather_details: String = "#weather/details";
    weather_chart: Slot = "#weather/chart" ["SlotCustomizer"];
    weather_t1: String = "#weather/t1";
    weather_t2: String = "#weather/t2";
    weather_t3: String = "#weather/t3";

    // The Wi-Fi sheet: #wifi, the library's #sheet (design/keyboard-patch.js) with the
    // content component #wifi-content swapped in. The app never sets a sheet's variant: harry
    // would take the variant from the Library and lose the instance's names and content. It
    // moves #wifi/card from behind the edge and fades #wifi/scrim (display-only, ui-lib
    // sheet.rs). The step is the content's variant, switched without an animation.
    wifi_step: Variant = "#wifi/content" = Variant("step=networks".to_string());
    wifi_step_animation: AnimationOverride = "#wifi/content";
    wifi_scrim: Meter = "#wifi/scrim" ["FollowOpacityCustomizer"] = Meter::new(0.0, None);
    wifi_scrim_taps: TapTarget = "#wifi/scrim" ["TapTargetCustomizer"];
    wifi_card: Position = "#wifi/card" ["FollowPositionCustomizer"] = Position::new(crate::state::WIFI_LAYOUT.closed(crate::state::SCREEN), None);
    _wifi_card_tap: () = "#wifi/card" interactive;
    wifi_password: Slot = "#wifi/password" ["SlotCustomizer"];
    wifi_connect: Slot = "#wifi/connect" ["SlotCustomizer"];
    wifi_cancel: Slot = "#wifi/cancel" ["SlotCustomizer"];
    // the networks step: the list of #network rows and Rescan; the chosen name on the password card
    // interactive: a drag may start between the rows or below the last one
    wifi_networks: Slot = "#wifi/networks" interactive ["SlotCustomizer"];
    // the right column: the agenda (agenda.rs), its rows (a drag may start between them) and
    // their scrollbar; over them the card that links the calendar, shown while none is linked
    // (opacity 0 in the design), its QR code a picture the app makes
    agenda: Slot = "#agenda/list" interactive ["SlotCustomizer"];
    agenda_scrollbar: Slot = "#agenda/scrollbar" ["SlotCustomizer"];
    agenda_link: Meter = "#agenda/link" ["FollowOpacityCustomizer"] = Meter::new(0.0, None);
    agenda_qr: Picture = "#agenda/qr" ["PictureCustomizer"];
    agenda_link_title: String = "#agenda/link-title";
    agenda_link_hint: String = "#agenda/link-hint";
    agenda_status: String = "#agenda/status";
    // the header's button that opens the calendar's link in the event's panel, while one is linked
    agenda_account: Slot = "#agenda/account" ["SlotCustomizer"];

    // An agenda event's panel: #event, the library's #sheet (design/event-patch.js) with
    // #event-content in it, at the right edge; the card and the scrim moved by the app, as #prefs.
    // A part with no text is out of the body's column (display gone); the body moves up as it
    // scrolls (a fling stepped frame by frame, ui-lib Scrolled), the drag starts on #event/scroll.
    event_scrim: Meter = "#event/scrim" ["FollowOpacityCustomizer"] = Meter::new(0.0, None);
    event_scrim_taps: TapTarget = "#event/scrim" ["TapTargetCustomizer"];
    event_card: Position = "#event/card" ["FollowPositionCustomizer"] = Position::new(crate::agenda_card::EVENT_LAYOUT.closed(crate::state::SCREEN), None);
    _event_card_tap: () = "#event/card" interactive;
    event_close: Slot = "#event/close" ["SlotCustomizer"];
    event_title: String = "#event/title";
    event_when: String = "#event/when";
    event_place: String = "#event/place";
    event_place_display: DisplayState = "#event/place";
    event_link: String = "#event/link";
    event_link_display: DisplayState = "#event/link";
    event_description: String = "#event/description";
    event_description_display: DisplayState = "#event/description";
    event_body: Scrolled = "#event/body" ["ScrolledCustomizer"] = Scrolled::default();
    _event_scroll_tap: () = "#event/scroll" interactive;
    // The panel's steps are the content's pages (the details, the QR code, the calendar's link,
    // the confirmation): they slide (agenda_card.rs EventStep, ui-lib Pages), the details shown
    // at the start. The details: Accept, Maybe and Decline in the body's column under the place,
    // out of it (display gone) when the event takes no answer; the bottom row Join on phone and
    // Directions (a row that closes up), Delete at the right.
    event_page_details: ScreenView = "#event/page-details" ["ScreenCustomizer"] = ScreenView { opacity: Meter::new(100.0, None), x: None };
    event_page_qr: ScreenView = "#event/page-qr" ["ScreenCustomizer"] = ScreenView::default();
    event_page_calendar: ScreenView = "#event/page-calendar" ["ScreenCustomizer"] = ScreenView::default();
    event_page_confirm: ScreenView = "#event/page-confirm" ["ScreenCustomizer"] = ScreenView::default();
    event_rsvp: Slot = "#event/rsvp" ["SlotCustomizer"];
    event_rsvp_display: DisplayState = "#event/rsvp";
    event_join: Slot = "#event/join" ["SlotCustomizer"];
    event_join_display: DisplayState = "#event/join";
    event_directions: Slot = "#event/directions" ["SlotCustomizer"];
    event_directions_display: DisplayState = "#event/directions";
    event_delete: Slot = "#event/delete" ["SlotCustomizer"];
    event_delete_display: DisplayState = "#event/delete";
    // what the panel waits for and why a change failed, above the buttons of the steps (the same
    // names on three pages: set once for all)
    event_status: String = "#event/status";
    event_status_display: DisplayState = "#event/status";
    event_error: String = "#event/error";
    event_error_display: DisplayState = "#event/error";
    // the QR step: what the code is for, the code (a picture the app makes), the host the phone
    // will open, Back
    event_qr_title: String = "#event/qr-title";
    event_qr: Picture = "#event/qr" ["PictureCustomizer"];
    event_qr_host: String = "#event/qr-host";
    event_back: Slot = "#event/back" ["SlotCustomizer"];
    // the confirmation step: the question, a line (out of the step when empty), Cancel, the action
    event_confirm_title: String = "#event/confirm-title";
    event_confirm_text: String = "#event/confirm-text";
    event_confirm_text_display: DisplayState = "#event/confirm-text";
    event_cancel: Slot = "#event/cancel" ["SlotCustomizer"];
    event_confirm: Slot = "#event/confirm" ["SlotCustomizer"];
    // the calendar's link: the access Google granted in words, Change access, Disconnect
    event_access: String = "#event/access";
    event_change_access: Slot = "#event/change-access" ["SlotCustomizer"];
    event_disconnect: Slot = "#event/disconnect" ["SlotCustomizer"];
    wifi_scrollbar: Slot = "#wifi/scrollbar" ["SlotCustomizer"];
    wifi_rescan: Slot = "#wifi/rescan" ["SlotCustomizer"];
    wifi_ssid: String = "#wifi/ssid";
    wifi_reveal: Slot = "#wifi/reveal" ["SlotCustomizer"];

    // The device sheet: #device, the library's #sheet with #device-content in it, as #wifi. The
    // scrim closes it on a tap, so it takes taps while the sheet is open (closed, it lies
    // transparent over the screen); a tap on the card between its parts stays on the card.
    device_scrim: Meter = "#device/scrim" ["FollowOpacityCustomizer"] = Meter::new(0.0, None);
    device_scrim_taps: TapTarget = "#device/scrim" ["TapTargetCustomizer"];
    device_card: Position = "#device/card" ["FollowPositionCustomizer"] = Position::new(crate::state::DEVICE_LAYOUT.closed(crate::state::SCREEN), None);
    _device_card_tap: () = "#device/card" interactive;
    device_symbol: Slot = "#device/symbol" ["SlotCustomizer"];
    // the content's variant: the name as a text with the pencil (state=default) or as the field
    // (state=rename), switched without an animation, as the Wi-Fi sheet's step
    device_content: Variant = "#device/content" = Variant("state=default".to_string());
    device_content_animation: AnimationOverride = "#device/content";
    device_title: String = "#device/title";
    // a tap on the name starts the rename too
    _device_title_tap: () = "#device/title" interactive;
    device_edit: Slot = "#device/edit" ["SlotCustomizer"];
    device_name: Slot = "#device/name" ["SlotCustomizer"];
    device_subtitle: String = "#device/subtitle";
    device_close: Slot = "#device/close" ["SlotCustomizer"];
    device_state: String = "#device/state";
    device_state_detail: String = "#device/state-detail";
    // the lists: a drag may start between the rows
    device_state_list: Slot = "#device/state-list" interactive ["SlotCustomizer"];
    device_state_scrollbar: Slot = "#device/state-list-scrollbar" ["SlotCustomizer"];
    device_info_list: Slot = "#device/info-list" interactive ["SlotCustomizer"];
    device_info_scrollbar: Slot = "#device/info-list-scrollbar" ["SlotCustomizer"];
    device_more: Slot = "#device/more" ["SlotCustomizer"];
    // the control of the sheet's device, at the right of its state: the dashboard's own
    // component in a second slot (a design without controls on its screen has them here); the
    // controls of the other devices are gone
    device_light: Slot = "#device/light" ["SlotCustomizer"];
    device_light_shown: DisplayState = "#device/light" = DisplayState::Gone;
    device_dimmer: Slot = "#device/dimmer" ["SlotCustomizer"];
    device_dimmer_shown: DisplayState = "#device/dimmer" = DisplayState::Gone;
    device_fan: Slot = "#device/fan" ["SlotCustomizer"];
    device_fan_shown: DisplayState = "#device/fan" = DisplayState::Gone;
    device_minus: Slot = "#device/minus" ["SlotCustomizer"];
    device_minus_shown: DisplayState = "#device/minus" = DisplayState::Gone;
    device_plus: Slot = "#device/plus" ["SlotCustomizer"];
    device_plus_shown: DisplayState = "#device/plus" = DisplayState::Gone;

    // The panel of the browser (built with the cfg browser): #panel, the library's #sheet
    // (design/panel-patch.js) with #panel-content in it, at the right edge; the card and the
    // scrim moved by the app, as #wifi. Without the cfg the app binds none of it: the closed
    // sheet stays behind the edge.
    #[cfg(browser)]
    panel_scrim: Meter = "#panel/scrim" ["FollowOpacityCustomizer"] = Meter::new(0.0, None);
    #[cfg(browser)]
    panel_scrim_taps: TapTarget = "#panel/scrim" ["TapTargetCustomizer"];
    #[cfg(browser)]
    panel_card: Position = "#panel/card" ["FollowPositionCustomizer"] = Position::new(crate::state::PANEL_LAYOUT.closed(crate::state::SCREEN), None);
    #[cfg(browser)]
    _panel_card_tap: () = "#panel/card" interactive;
    // the title bar: the page's title, close; under it the browser's zone
    #[cfg(browser)]
    panel_title: String = "#panel/title";
    #[cfg(browser)]
    panel_close: Slot = "#panel/close" ["SlotCustomizer"];
    #[cfg(browser)]
    browser_zone: bool = "#panel/browser" ["BrowserZoneCustomizer"] = false;
    // the loader over the browser while the page loads: skeletons sweeping, then a fade
    #[cfg(browser)]
    panel_loading: Meter = "#panel/loading" ["FollowOpacityCustomizer"] = Meter::new(0.0, None);
    #[cfg(browser)]
    panel_skeleton_1: Slot = "#panel/skeleton-1" ["SlotCustomizer"];
    #[cfg(browser)]
    panel_skeleton_2: Slot = "#panel/skeleton-2" ["SlotCustomizer"];
    #[cfg(browser)]
    panel_skeleton_3: Slot = "#panel/skeleton-3" ["SlotCustomizer"];
    #[cfg(browser)]
    panel_skeleton_4: Slot = "#panel/skeleton-4" ["SlotCustomizer"];

    // The settings: #prefs, the library's #sheet (design/prefs-patch.js) with #prefs-content in
    // it, at the right edge; the card and the scrim moved by the app, as #panel.
    prefs_scrim: Meter = "#prefs/scrim" ["FollowOpacityCustomizer"] = Meter::new(0.0, None);
    prefs_scrim_taps: TapTarget = "#prefs/scrim" ["TapTargetCustomizer"];
    prefs_card: Position = "#prefs/card" ["FollowPositionCustomizer"] = Position::new(crate::state::PREFS_LAYOUT.closed(crate::state::SCREEN), None);
    _prefs_card_tap: () = "#prefs/card" interactive;
    prefs_close: Slot = "#prefs/close" ["SlotCustomizer"];
    // the content's two pages, the settings and the time zone list: they slide (state.rs Pages)
    prefs_page_main: ScreenView = "#prefs/page-main" ["ScreenCustomizer"] = ScreenView { opacity: Meter::new(100.0, None), x: None };
    prefs_page_timezone: ScreenView = "#prefs/page-timezone" ["ScreenCustomizer"] = ScreenView::default();
    prefs_back: Slot = "#prefs/back" ["SlotCustomizer"];
    // interactive: a drag may start between the rows
    prefs_zones: Slot = "#prefs/zones" interactive ["SlotCustomizer"];
    prefs_zones_scrollbar: Slot = "#prefs/zones-scrollbar" ["SlotCustomizer"];
    // the rows: a tap target with its value, or a control in a slot
    _prefs_timezone_tap: () = "#prefs/timezone" interactive;
    prefs_timezone: String = "#prefs/timezone/value";
    prefs_hour24: Slot = "#prefs/hour24" ["SlotCustomizer"];
    prefs_units: Slot = "#prefs/units" ["SlotCustomizer"];
    _prefs_wifi_tap: () = "#prefs/wifi" interactive;
    prefs_wifi: String = "#prefs/wifi/value";
    // the look's row: a tap takes the next look
    _prefs_look_tap: () = "#prefs/look" interactive;
    prefs_look: String = "#prefs/look/value";
    prefs_about: String = "#prefs/about";

    // The game: #game, the library's #sheet as a dialog (design/game-patch.js) with #game-content
    // in it; the card and the scrim moved by the app, as #device. The picture is a zone the game
    // process draws (game.rs); under it the status until the game's first frame. The pad's and
    // Fire's and Use's buttons are the game's keys while they are held.
    game_scrim: Meter = "#game/scrim" ["FollowOpacityCustomizer"] = Meter::new(0.0, None);
    game_scrim_taps: TapTarget = "#game/scrim" ["TapTargetCustomizer"];
    game_card: Position = "#game/card" ["FollowPositionCustomizer"] = Position::new(crate::state::GAME_LAYOUT.closed(crate::state::SCREEN), None);
    _game_card_tap: () = "#game/card" interactive;
    game_close: Slot = "#game/close" ["SlotCustomizer"];
    game_status: String = "#game/status";
    game_zone: bool = "#game/picture" ["GameZoneCustomizer"] = false;
    game_up: Slot = "#game/up" ["SlotCustomizer"];
    game_down: Slot = "#game/down" ["SlotCustomizer"];
    game_left: Slot = "#game/left" ["SlotCustomizer"];
    game_right: Slot = "#game/right" ["SlotCustomizer"];
    game_fire: Slot = "#game/fire" ["SlotCustomizer"];
    game_use: Slot = "#game/use" ["SlotCustomizer"];

    // The screen's keyboard: an instance of #keyboard-dock, the library's keyboard in its slot
    // (labels, pressed keys, taps). The app never sets the dock's variant (a variant switch
    // rebuilds the tree on every frame of the animation): the instance stays closed and the
    // slot moves, as a sheet's card does (ui-lib dock.rs keys_position).
    osk_keys_position: Position = "#osk/keys" ["FollowPositionCustomizer"] = Position::new(everyware_ui::dock::KeyboardDock::new().keys_position(crate::state::SCREEN), None);
    osk_keys: Slot = "#osk/keys" ["SlotCustomizer"];
}

impl DesignDocumentRoot for UiModel {
    fn get_root_node(&self, display_id: u32) -> Option<String> {
        self.display_map.get(&DisplayId::new(display_id)).cloned()
    }
}
