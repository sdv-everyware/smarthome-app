# smarthome-app

The smart home panel on harry (1920 x 1080): the time and the weather, the rooms as tiles (the
lights, a dimmer, the fan, the climate), the camera (a still every few seconds or the stream in its tile, live
over the whole screen from its open button; drawn by the camera-app process into two zones,
`src/camera.rs`), the intercom, the front door, the agenda (a tap on an event shows its details at
the right, with a QR code of its meeting and of its place for the phone (the host the phone will
open under the code; a code only for an https link that reads as the host it opens), and, when
the owner gave the panel write access, Accept, Maybe and Decline on an invitation and Delete on
the account's own event; the agenda's header button opens the calendar's link: Change access and
Disconnect), the Wi-Fi settings and the settings in sheets, the Rooms tab (the house's
devices by the room the Matter bundle keeps for each, a tab per room, their tiles with their
controls: `src/rooms.rs`), the Automations tab (scenes, routines with their switches and the last
activity, all kept and run by the automations bundle: `src/automations.rs`; "+ Add" or a routine's
row opens the sheet where it is made, changed or deleted: `src/routine.rs`; "View all" opens the
whole activity log: `src/activity.rs`), the Audience tab (the phones of a talk's audience as
lights in a night sky, one of 200 seats each; the scene Good morning makes a dawn of it as on the
phones: points of light fly from the lights to the ring of the logo, the cat wakes up, the lights
turn gold; Good night is the way back. Only in a house whose audience bundle is configured:
`src/audience.rs`, `src/seats.rs`, the times of the dawn in `src/dawn.rs`),
and a game in a dialog: DOOM, run by the doom-app process, its picture in a zone of the dialog
and the dialog's buttons its keys over it (`src/game.rs`). The status row has the game's button
only in an image with the game (`ro.everyware.game=true`, set by doom-app's
`EVERYWARE_GAME=true`). It is written against the EveryWare UI library (`vendor/sdv-everyware/ui-lib`); the
house's data comes from the dashboard bundle over binder (`src/screen_binder.rs`). How the app is built, step by step: [`docs/harry-app-anatomy.md`](docs/harry-app-anatomy.md).

## The design

`data/smarthome.dcf` is the document the app ships. `design/*-patch.js` draw the dashboard, the
sheets, the keyboard and the screens on the Library with the kiwi tools of everyware;
`design/build.sh` builds `design/smarthome.fig`, the document to open in Figma, and the
`.dcf`; both are in git and change together. The names of the
layers (`#home/*`, `#device/*`, `#panel/*`, `#wifi/*`,
`#routine/*`, `#activity/*`, `#audience/*`, ...) are the contract with `src/ui_model.rs`:
rename both or neither.

The Audience tab (`design/audience-patch.js`) covers the whole screen with its sky, so it has the
header and the bottom bar a second time, in light ink; the app fades the dashboard's own out
while the tab shows, and a touch on a copy does what the dashboard's own does
(`src/audience.rs`, `TWINS`). By day the bar lies on bright land and is the dashboard's again. All
that moves there is opacity and position, which harry draws from its cache: the dawn builds no
tree. A look without `#audience` has no such tab.

What keeps the dawn smooth: harry makes a texture of every part that stands still beside one that
moves, and has 64 MiB for them. So what stands still together is one frame (the lights by night, the
cat), a part's frame is no larger than its picture, and the sky and the flying points are too wide
for a texture (`WIDE` in `design/audience-pictures.js`): they are quicker to draw than to keep. A
changed text costs a walk through the whole tree: the tab's texts wait until the dawn is over
(`Seats::dawning`), and those of the other tabs until they show (`src/presenter.rs`). The dawn starts
with the tap; the server's answer has the last word (`Audience::asked`).

## Looks

A look is another screen for the same app: a design of its own with the app's layer names, so
the code is one and the picture is another. `design/looks/<look>-patch.js` draws the screen on
the Library, the panel's own patches add the sheets, and `design/looks/<look>-theme.js`
recolours the whole file, the Library's controls too; `design/looks/build.sh <look>` builds
`design/looks/<look>.fig` and `data/looks/<look>/smarthome.dcf`.

| Look | What it is |
|---|---|
| `window` | the camera live over the whole screen, the time and one bar of glass over it |
| `poster` | only type: the hours over the minutes, the house as lines |
| `terminal` | a console in one monospaced face |
| `retro` | a desktop of the nineties: windows, a task bar |

| Window | Poster |
|---|---|
| ![The look Window](docs/images/looks-window.png) | ![The look Poster](docs/images/looks-poster.png) |
| **Terminal** | **Retro** |
| ![The look Terminal](docs/images/looks-terminal.png) | ![The look Retro](docs/images/looks-retro.png) |

The settings have the row Look (Display): a tap takes the next look. The running app reads
`<data_path>/looks/<name>/smarthome.dcf` and harry swaps its document for it: nothing starts
again, the zones' clients and the links to the bundles stay. While the settings are open the
next look's document is read ahead, so a tap starts with the swap (a second tap within about a
second and a half reads its look itself); it is one document more in memory, about 130 MB,
for as long as the settings are open. The name is kept in the file
`look` of the override directory for the next start (`src/config.rs`, `Looks`). A look draws what it
needs: a layer the design has not is left out, and what the code writes to it goes nowhere.
A design without controls on its screen has them in the device sheet (`#device/light`, ...),
and a tap on `#camera/tap` opens the camera's full view.

The looks are not in the APEX yet: an installed panel has the first look only, and the row
does nothing there. A run from `/data/local/tmp` with `data/looks` next to the document has
them all.

## Build and run on the RB3

```bash
# from the tree's top: build (sdv_media_db845c, out_rb3), deploy and run, with the logs
source device/rb3/sdv_media_db845c/tools/env.sh
vendor/sdv-everyware/everyware/scripts/run-smarthome-rb3.sh all
```

The script pushes the binary and `data/` to `/data/local/tmp`, stops what holds the display and
starts the app with the touch mapped to the HDMI mode. The product ships the panel as the APEX
`com.everyware.smarthome` (`apex/`), started by init; the script's run replaces it until a
reboot. The key in `apex/keys/` is a test key of this public repository, as AOSP's test keys
are: a product signs its APEX with a key of its own, never with this one.

Options: `--wayland-zones` serves Wayland clients and shows them in the zones of the design (the
camera tile and its full view; the game's picture; the browser panel only in a build with the experimental browser, `EVERYWARE_EXPERIMENTAL_BROWSER=true`, which nothing on the dashboard opens) through harry's Wayland bridge; `--zone-fps <n>` caps a client's
frame rate; `--zone-plane` puts a client on a display plane of its own (a board whose display
has no planes for that, such as Cuttlefish, turns it off with `ro.everyware.zone_plane=false`;
the dashboard then draws the zone, still only on a new client frame); `--zone-redraw
timer|frames` picks what redraws the dashboard for a zone. `--touch-size WxH` maps the touch
screen's units to the display. `SMARTHOME_LOG=debug|trace` for a diagnostic run.
