# Terran Supremacy flight manual

The orbital and flat views edit the same 2D graph. You can describe services, connections and free notes, then give part of the graph to a coding agent. The local host saves the library, runs the agents and stores approved releases.

## Start on Linux

Use a current stable Rust toolchain, a Vulkan driver, a C toolchain, `pkg-config`, the development libraries for ALSA, udev, Wayland and X11, Bash, `curl` and `flock`. Put PostgreSQL 18 or newer on your path, including `pg_ctl`, `initdb`, `psql` and `createdb`. Install `zenity` or `kdialog` for native file dialogs.

Run commands from the repository root. Pick one launcher mode.

| Command | Result |
| --- | --- |
| `scripts/play` | Build and run the local host and native fullscreen game. |
| `TERRAN_WINDOWED=1 scripts/play` | Start in a window. F11 toggles fullscreen. |
| `scripts/play --server` | Run the local host. Web assets must already exist to play in a browser. |
| `scripts/play --web` | Build both browser renderers and serve the game on http://127.0.0.1:7420/ |

For smooth native play, use the optimized binaries. Both the host and editor must be in the same directory.

```sh
cargo build --release --locked -p terran-server -p editor
TERRAN_BIN_DIR="${CARGO_TARGET_DIR:-target}/release" scripts/play
```

For the browser build, install the matching WASM tools once.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
scripts/play --web
```

The browser selects WebGPU when available. To request WebGL 2 explicitly, use the WebGL address below.

http://127.0.0.1:7420/?webgl

Click in the game for keyboard focus and audio. Browser and operating system shortcuts can take priority. The crest in the top left opens the same command deck as Esc.

## Explore a diagram project

**Ctrl+K** searches the project and station inventory. The first diagram is the master. Double-click a ship marked with the small arrow to visit its detail diagram. Use **Alt+Left** or the back chevron beside the diagram title to return. **E** edits the link under **Detail diagram**, and **F2** renames the selected item.

The construction bays share 25 objects and six link types. **M** switches between the fleet and conventional symbols without changing the graph.

| Drawing | Construction bays | Editing |
| --- | --- | --- |
| Architecture | **Ships** for users, apps, services and storage. **Links** for bridges, dashed signals and references. | Drag between two ports on the same ship for a loop. Drag a route handle to move a bend. |
| Workflow | **Logic** for processes, gateways, models, buckets, wallets, decisions and outcomes. **Shapes** for frames and notes. | Press **E** to edit the name, technology and notes. |
| Data model | **Logic → Table** and **Links → Relationship** | Enter one field per line. Select the relationship and press **E** to set the multiplicity at each end. |
| Sequence | **Logic → Lifeline**, **Shapes → Phase** and **Links → Message** or **Reply** | Select a row on each stem. Pick two rows on the same stem for a local call. |

Opening, editing and exporting stations do not start agent work.

## Build a small app

1. Press **Ctrl+K**, find **Launch checklist** and open its master diagram. New libraries include this example and **Atlas Commerce**. The checklist has an operator, a browser app, a note with acceptance steps and two connections.
2. Select any ship, note or bridge and press **E**. Edit the requirements, stack or connection details. To dictate, focus the text field and toggle **F3**. Press **M** to compare the diagram with its underlying shapes.
3. Choose **Plan**, pick Codex or OpenCode and set the scope to the whole diagram. Give the agent a concrete goal, such as “Implement the checklist as a self-contained index.html with keyboard controls and a remaining count.” Confirm the lock and plan request.
4. Open **Fleet** to follow the assignment. Read **Scope**, **Specification**, **Plan**, **Directives** and **Checks**. Request a revision if needed. Only **Approve and implement** starts the build.
5. When the assignment says **Source ready**, inspect **Files** and choose **Open preview**. Add two items, finish the first and remove the second. The count should reach zero. Try a blank item and check that the list stays unchanged.
6. Choose **Export source ZIP** to get an editable copy of the complete source, including files inherited from earlier releases.

For a partial assignment, Shift-click the relevant items and request a plan for the selection. The lock includes bridges between the selected nodes. You can edit other areas and switch diagrams during planning or implementation. **Ctrl+L** toggles the selection lock or locks the diagram with nothing selected. **Ctrl+Shift+L** targets the whole diagram. Active assignments protect their scope. If a release changes while a plan awaits approval, request a new plan against the new source.

## Flight controls

**Cross** or **Enter** picks the nearest ship. Use the left stick or arrow keys to pick a neighbor. The gold ring shows the active target. For a quick tour, press **R1** or **]** to highlight one of its bridges, then **Cross** or **Enter** to travel to the other end. You can follow an inbound bridge in reverse without changing its arrows.

| Action | PlayStation | Keyboard |
| --- | --- | --- |
| Pick a target | Left stick or D-pad | Arrows. Tab cycles every object, including frames and bridges |
| Inspect, follow a bridge or open a detail | Cross | Enter |
| Cancel, step back or clear selection | Circle | Esc |
| Cycle attached bridges, or switch stations when clear | L1 / R1 | [ / ] |
| Open actions for the target or build on an empty selection | Square | R |
| Open quick orders | Triangle | Q |
| Pan and zoom | Right stick, L2 / R2 | WASD, + / − |
| Toggle precision cursor | L3 | Move the mouse to resume pointer control |
| Talk to Emma | Create / Share | F4 |
| Dictate text | R3 | F3 |
| Open the command deck | Options | Esc with no selection or panel |

**Wheels.** Aim with the stick or D-pad and press Cross. L1 and R1 rotate through available orders or change construction bays. You can also hold the wheel button, aim and release when the center says **Release to use**. Voice actions require a button press. On the keyboard, use arrows to aim, Page Up and Page Down to change bays and Enter to confirm. On the map, Emma’s **Talk** and **Dictate** buttons switch the two voice channels directly.

**Build.** Pick **Build** from quick orders, choose a ship, then position its hologram. From the action wheel **Move** repositions a ship and **Connect** starts a bridge. The keyboard shortcuts are **G** and **C**. During placement, L1 and R1 or the bracket keys set fine and wide steps. A red berth is occupied. When building from a selected ship, press **Square** or **Space** to add a bridge to the preview. Confirm once to deploy both, or cancel to leave the station untouched.

**Edit.** Press **F2** to rename and **E** for details. Focus a field and toggle R3 to dictate there. When positioning a new ship or bridge, dictation attaches to the preview. Confirm to save it or cancel to keep the transcript in Emma’s history. When moving an existing ship, the note and the movement have independent undo steps. Triangle opens the text keyboard. In name dialogs Cross accepts the name once the keyboard is closed. Hold Ctrl or Shift with an arrow to nudge a selection by 1 or 10 units. **Ctrl+Shift+N** creates a project. **Ctrl+N** adds a diagram.

**Mouse.** Right-click for actions. Drag a port to another ship or pin the endpoint by dropping it on a port. Automatic orbital bridges turn in 45° or 90° steps. Explicit curves and the flat diagram view (**M**) retain their own routing. **Snap to grid** aligns new ships with nearby rows and columns. Turn it off in **View and sound** for free placement with the mouse.

**Camera.** Space and drag pans. The wheel zooms toward the pointer. **Z** focuses the selection or returns to the previous view. At high zoom, click a destination marker to follow its bridge. **F** fits the diagram. **F10** hides the HUD while keeping the mic controls accessible. **F1** opens the manual. On supported native controllers, **Pad vibration** controls feedback on construction and blocked orders.

The gear opens **View and sound**. Switch between *Orbital Dawn* and *Voyage* without interrupting the map. The default mix plays *Orbital Dawn* at 66% with effects at 55%. Engine sounds follow camera movement across the stereo field. Music and effects fade down for speech. Desktop preferences live under `$XDG_CONFIG_HOME/terran-supremacy/v2/settings.json` or `~/.config/terran-supremacy/v2/settings.json`. Browsers store these choices per origin. Neither preference store enables a microphone.

## Emma and local agents

The map works offline with the local host. Voice, web research and generation send data to providers and may incur charges.

| Capability | Local setup |
| --- | --- |
| Codex | Install `/usr/bin/codex`, run `codex login` and use file-based authentication under `$CODEX_HOME` or `~/.codex`. |
| OpenCode | Install OpenCode v2 at `/usr/bin/opencode` and set an OpenAI key. |
| Both workers | Install Bubblewrap at `/usr/bin/bwrap` and enable unprivileged user namespaces. |
| Emma, dictation and search | Set `OPENAI_API_KEY` for the host or use `[ai.openai]` and `api_key` in the repository root's ignored `.env.toml`. The host also checks `.env.toml.example` as a local fallback. Keep both private. |
| Emma preview tests | Put `agent-browser` on the host's path and install `/usr/bin/chromium`. |

Click Emma’s portrait for text chat. Close the panel to keep drawing. **New reply** appears on her nameplate when she answers. **F4** starts live conversation. Press it again to stop the mic and continue typing. Choose **End session** in the panel to disconnect. **F3** transcribes speech without agent actions. The microphone starts off.

Try “Show me the connections to Orders API,” “Switch to Gravastar and set Orbital Dawn to 70 percent,” or “Ask Codex to plan the selected items.” Emma can operate the map, search public sources, coordinate assignments, read published code and interact with an isolated local preview. She cannot approve a build. See [Voice and Captain Emma](realtime.md) for data flow and transport details.

Each planning or implementation turn uses a fresh local CLI session. It receives the locked design, direction and current project source. The host validates the returned data and publishes approved files in a new read-only release. Workers have no shell or direct workspace access. A release is limited to 256 source files, 128 KiB per file and 512 KiB total. **Source ready** means the files were published. Run the acceptance checks to verify behavior.

The built-in preview serves a root `index.html` on a separate loopback port. Use classic JavaScript, relative CSS and local SVG or inline images. External requests, storage, workers, module loading and backend execution are unavailable inside the preview. For a project needing a backend, dependencies or a build step, review and extract the source ZIP and run the project in a suitable development environment.

## Storage and interchange

- The launcher creates a private PostgreSQL cluster and project directory under `${XDG_STATE_HOME:-$HOME/.local/state}/terran-supremacy-v2`. Set `TERRAN_DATABASE_URL` to use your own dedicated database. The service applies migrations and seeds a new library on startup. `TERRAN_PROJECTS` selects an absolute release directory.
- The default control and preview ports are 7420 and 7820. Override them with `TERRAN_PORT` and `TERRAN_PREVIEW_PORT`. Keep both services on loopback.
- **Saved** on the ribbon indicates that the host has acknowledged changes. Independent edits can merge automatically. For a conflict, click the status and choose **Keep local copies** when offered. This preserves the host originals and copies changed projects with new IDs. Otherwise export each edited project as JSON before discarding unsaved changes.
- **Ctrl+O** imports project JSON or compatible draw.io XML, including compressed pages, up to 8 MiB. Each import gets new IDs. **Ctrl+S** exports a multi-page draw.io file. Project operations also exports project JSON, Markdown and an SVG of the active diagram. Use JSON to preserve all Terran-specific data. Diagrams and source ZIPs are separate exports.

### Import a collection of diagrams

Run `cargo run --locked -p station --example assemble -- "My project" DIAGRAMS/*/*.drawio.svg > project.json` from the repository root and open the result with **Ctrl+O**. Supply editable SVGs with embedded draw.io models, or use `.drawio` files. The first page in filename order becomes the master. The command validates the assembled project and writes the inventory count for each page to stderr. It leaves the live library untouched.

## Verification

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
scripts/test-play
```

For integration checks, point `DATABASE_URL` at a disposable PostgreSQL 18 cluster whose user has `CREATEDB`. The following tests use simulated worker responses and local Chromium.

```sh
cargo test --locked -p terran-server --lib store::tests:: -- --ignored
cargo test --locked -p terran-server --test fleet_workflow -- --ignored
cargo test --locked -p terran-server --lib preview::tests:: -- --ignored
```

Other ignored tests include live provider calls. Read the individual test instructions before enabling them.
