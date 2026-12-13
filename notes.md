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
and seeds Port Meridian on its first run. The current schema is in
`backend/db/terran_supremacy.sql`. Use the migrations for normal setup.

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
| `TERRAN_WEB` | Static file directory. Defaults to the source tree's `web/` directory. |
| `TERRAN_PROJECT` | Working directory for agent requests and root for Markdown exports. Defaults to `$HOME/.local/share/terran-supremacy/port-meridian`. |

The server stores the station and reports in PostgreSQL. Changing the
project directory changes the export destination and runtime working
directory while keeping the same saved station. To run an isolated
playtest, use a separate database, project directory and port.

**Local outline** works without any coding tool. For **Codex**, install and
sign in to the Codex CLI on the server's PATH. The service starts an
ephemeral read-only app-server thread over standard input and output.
For **OpenCode**, run a local OpenCode 2 service and set
`TERRAN_OPENCODE_PORT` and `OPENCODE_SERVER_PASSWORD` in the station
service environment. OpenCode uses its own tool permissions. Use a trusted
workspace and check the runtime before generating a report. A model request
may send design data to a provider and incur charges.

## Verification

```bash
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

For a manual check, open both clients. With Harbor Core selected, confirm
the floating tag reads **Backend** and the lower-left panel reads **Harbor
Core**. Add a structure above an existing one and verify that the route
appears in the second client. Use Triangle to specify the selected subject
with Local outline. Confirm the report identifies its source revision.
Press Square to export and verify the new file under `DIRECTIVES/SPECS/`.
