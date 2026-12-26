# Terran Supremacy development handoff

See `README.md` for a first flight and `DIRECTIVES/SPECS/STACKS.MD` for the
target stack. The desktop and web clients share a Bevy game, a station model
and a loopback service. Use a controller for the entire playtest.

## Prerequisites

Use Rust stable via rustup. For Linux desktop builds, install a native
compiler, pkg-config, Wayland or X11, xkbcommon, libudev and a Vulkan driver
for the active GPU. The desktop launch script uses Bash and curl. Run the
game in your graphical session. Connect a DualShock 4 by USB or Bluetooth.

```bash
rustup show
pkg-config --modversion wayland-client xkbcommon libudev
vulkaninfo --summary
pg_isready
```

## Station storage

Use PostgreSQL 18 with a dedicated role and database. The schema uses
`uuidv7()`. On a fresh host, create only the resources that are missing.

```bash
sudo -u postgres createuser --no-superuser --no-createdb --no-createrole terran_game
sudo -u postgres createdb --owner=terran_game terran_supremacy
psql -X -w -h /run/postgresql -U terran_game -d terran_supremacy -c 'SELECT current_user, current_database();'
```

The default connection uses the socket and role shown above. If your host
requires different authentication, supply `TERRAN_DATABASE_URL` to the
server through your environment. Keep credentials out of source control.
The server applies SQLx migrations from `backend/migrations/` at startup
and creates Port Meridian for each new save key. The current schema is in
`backend/db/terran_supremacy.sql`. Use the migrations for normal setup.

The default key, `services`, starts with five service stations. A previous
save under `meridian` stays separate. To reopen it alongside the default
city, use an unused port so the script starts a second server.

```bash
TERRAN_STATION=meridian TERRAN_PORT=7411 scripts/play
```

Older saves can have standalone module nodes with their own IDs and routes.
The loader treats each as a dedicated backend service. A missing module list
loads as empty. New construction offers only frontend, backend and database.
Changing a save requires a confirmed edit.

## Desktop

```bash
scripts/play
```

This builds the workspace and reuses a running service. When the script
starts a service itself, it shuts that service down when the game exits.
To use optimized binaries, run the following from the repository root.

```bash
cargo build --locked --workspace --release
TERRAN_BIN_DIR="${CARGO_TARGET_DIR:-target}/release" TERRAN_MAXIMIZED=1 scripts/play
```

Use `TERRAN_FULLSCREEN=1` in place of `TERRAN_MAXIMIZED=1` for borderless
fullscreen. Fullscreen takes precedence when both are set.

## Browser

Install the matching wasm-bindgen CLI once. Rebuild the web packages after
changing the game, shared station code or launcher.

```bash
rustup target add wasm32-unknown-unknown
cargo install --locked --version 0.2.130 wasm-bindgen-cli
scripts/web
cargo run --locked -p terran-server
```

Skip the final command if the service is already running. Open
http://127.0.0.1:7410/ and press a controller button with the tab in focus.
The launcher chooses the graphics backend. To isolate a rendering problem,
open http://127.0.0.1:7410/?webgl or http://127.0.0.1:7410/?webgpu directly.
`scripts/web webgl` and `scripts/web webgpu` rebuild a single backend.
Generated browser files live in the ignored `web/pkg/` directory.

## Service settings

| Environment variable | Effect |
| --- | --- |
| `TERRAN_PORT` | Loopback port, default 7410. Set the same value for the desktop client and server. |
| `TERRAN_STATION` | Save key for the city and its report archive. Defaults to `services`. |
| `TERRAN_WEB` | Static file directory. Defaults to the source tree's `web/` directory. |
| `TERRAN_PROJECT` | Working directory for agent requests and root for Markdown exports. Defaults to `$HOME/.local/share/terran-supremacy/port-meridian`. |

The server stores the station and reports in PostgreSQL. Changing the
project directory changes the export destination and runtime working
directory while keeping the same saved station. For an independent playtest,
choose a fresh save key, project directory and unused port. A separate
database also isolates schema migrations. Only one server should manage
a given key at a time. The desktop and browser clients share that server.

**Local outline** works without any coding tool. For **Codex**, install and
sign in to the Codex CLI on the server's PATH. The service starts an
ephemeral read-only app-server thread over standard input and output.
For **OpenCode**, run a local OpenCode 2 service and set
`TERRAN_OPENCODE_PORT` and `OPENCODE_SERVER_PASSWORD` in the station
service environment. OpenCode uses its own tool permissions. Use a trusted
workspace and check the runtime before generating a report. A model request
may send design data to a provider and incur charges.

## From software to geometry

The station snapshot is the source of truth. `station/src/modules.rs` defines
the three envelopes, their growth pitches and the 16-module limit. A module
has a software name and a cosmetic fitting. Only its owning service has a
graph ID. `station/src/brief.rs` passes module names to report generation and
keeps fittings, meshes and game coordinates out of agent context.

Each station in `game/src/shipyard/` has permanent utilities and room to grow.

- A frontend extends the truss between two observation nodes. Each new
  laboratory bay adds 1.82 units of span. Its power wings move out with it.
- A backend has eight utility sectors and one pressure vessel per software
  module. Each addition increases the radius by 0.31 units. The two decks
  stay bolted together. A bridge docks at a port on the lower truss. The
  workshop turns the whole station to show the selected sector in isolation.
- A database extends its vertical spine by 1.28 units for each rack. Racks
  alternate sides, with coolant manifolds on the spine and radiators behind it.
  Each occupied side has an inspection arm. It folds before moving along
  the rail to the next rack.

The route builder supplies the same docking points to previews and saved
bridges. Signal lights travel toward the dependency. The capsules travel
both ways on rails outside the pressure tube, pausing at each end.

Moving a station can also change the path of a bridge between its neighbors.
`routes/clearance.rs` tests each span against the other services and tries
four detours around any obstruction. It keeps the shortest clear candidate.
A bend adds no software relationship. A crowded site can prevent all four
detours, in which case the span stays straight. Bridges can cross each other.

### Physical references and limits

The trusses, blanket pairs, folding joints and deployment masts take cues
from ISS hardware. Each wing has a photovoltaic face and a separate back
sheet. In `scene.rs` one changing light direction drives both the tracking
shafts and the illumination. The movable cooling panels turn edge-on to that
light. Dishes scan independently around their feed supports.

The game compresses time and distances for the diagram. It checks station
clearances and models the motion of the fittings. It does not calculate
structural loads, power budgets, radiation exposure or orbital stability.
The white hole is speculative.

- NASA, Integrated Truss Structure
  https://www.nasa.gov/international-space-station/integrated-truss-structure/
- NASA, Reference Guide to the ISS, electrical power system
  https://www.nasa.gov/wp-content/uploads/2022/06/508318main_iss_ref_guide_nov2010.pdf#page=92
- NASA, Station Solar Arrays
  https://www.nasa.gov/podcasts/houston-we-have-a-podcast/station-solar-arrays/
- NASA, radiator orientation and thermal control
  https://ntrs.nasa.gov/citations/20000032541
- Anno 2205 Orbit, visual reference for the spacing of separate stations
  https://store.steampowered.com/app/500370/Anno_2205_Orbit/

## Verification

```bash
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

Check the same city in both clients with **Local outline** selected.

1. Verify that the floating tag reads **Backend** and the lower-left panel
   reads **Harbor Core**. Select **Square → Modules → Add module**. Preview
   **Accounts** with each fitting, zoom with R2, orbit and cancel. The
   second client should still show six modules on a fresh save.
2. Install Accounts. Confirm the wheel gets one more sector, its center
   stays open and all four bridges still dock at the rim. Refit the bay and
   verify that both clients show the same equipment.
3. Use **Triangle → Specify** on Harbor Core. Export with Square and verify
   the new file under `DIRECTIVES/SPECS/`. Check the revision, the Accounts
   responsibility and the four service relationships. Equipment names
   should be absent.
4. Remove Accounts and confirm that the other modules and routes survive.
   Expand a frontend and a data station. Verify that the former gets a new
   lab bay and the latter gains a deck. Add a service above another station
   and verify the vertical route from the other client.
5. Move a third station across a long bridge in the placement preview.
   Check that the path bends around it and returns when you cancel.
6. On desktop, open Options and press Up twice, then Cross. Verify that
   the view fills the display and repeat to restore the previous window.
