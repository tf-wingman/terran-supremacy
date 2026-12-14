# Terran Supremacy

**Build a software architecture as a city in orbit.** Each independently
placeable station represents one service. Its modules describe what the
service does. Transit bridges between stations show software dependencies.
The same Bevy game runs on desktop and web. Both clients share a city
through a local Rust server and PostgreSQL.

## Build an application

On Linux, open a dedicated empty directory in the workbench. Each service
has an owner in the source tree. Use a controller to select an action and
dictate the details. Review source changes before deploying to Docker.

```bash
export TERRAN_WHISPER_MODEL="$HOME/models/ggml-small.en.bin"
scripts/workbench "$HOME/projects/new-app"
```

Use the location of a local English whisper.cpp model. The IDE also opens
without a model for reviewing an existing project. The launcher needs Rust,
ALSA development files, libclang, the browser build tools listed in
[`notes.md`](notes.md), Docker with Compose and Buildx, curl and OpenSSL.
Build the two web clients after updates with `scripts/web`. Use `--server`
as the last launcher argument to run just the service. Open
http://127.0.0.1:7417/ in a local browser. The first build publishes the
application at http://127.0.0.1:7817/ by default.

The current worker launcher targets Linux installations with Bubblewrap at
`/usr/bin/bwrap`, Codex at `/usr/bin/codex` and an existing Codex login.
Use `codex login` outside the game. Model selection comes from that session.
The trusted CLI connects to Codex. The model can use scoped project file
tools. It receives the approved requirements, service graph and requested
task. Avoid putting secrets into notes, code or logs.

1. Press **Square** to dock Web and API. Add Postgres, Redis and Worker
   as needed. Connect services to define their dependencies.
2. Press **Triangle** for the workbench. Select the project or a service with
   **L1 / R1**. In **Brief**, press **Cross** to record, stop and finally
   accept a transcript. **Square** retakes a draft. Left and right select
   words. Down extends a selection. **Cross** records a replacement.
   **Circle** cancels. Use **L3** to pick a code module within a service.
3. Move right to **Codex**. Plan a contract, implement a scope, audit the
   files or repair failures. Choose **Build shared code** to prepare shared
   interfaces before assigning individual modules. At confirmation, press
   **Square** to add a spoken instruction just for this run. For a tricky
   name, select the misheard words and use **Triangle** to spell the name
   with the radio alphabet.
4. **Triangle** twice from flight jumps to **Runs**. Choose a job, read
   **Input** and **Changes**, then accept or decline the proposed files.
   **Triangle** on a completed research, audit or Docker summary attaches
   it to an implementation or repair. Check the scope, choose a service
   with **L1 / R1** or use **L3** to split the assignment among agents.
5. Use **Docker** to run isolated tests, build, inspect logs and stop.
   Compare **Full tests** and **Last deployment** against the approved
   files. These rows show the latest events in recent run history. A
   successful start records the version that passed startup checks.
   Use **Inspect logs** to investigate a later failure.
   Discard removes managed sources, patches and deployment volumes. Keep
   anything unrelated outside the managed directory.
6. In **Files**, inspect the approved source for a project, service or
   module. **Cross** opens a file. The sticks scroll. **L1 / R1** change
   files. A warning appears if another user applies changes while you read.
   Press **Cross** to reload the latest version.

The launcher creates a private state directory beneath `XDG_STATE_HOME`
(default `~/.local/state`) and a matching PostgreSQL 18 Docker volume.
The metadata service uses a random loopback port. Reuse the same directory,
state location and Docker daemon to reopen a project. Keep the server open
while jobs run. Set `TERRAN_PORT` and `TERRAN_APP_PORT` for a second project.
The IDE compares the managed files with its last snapshot before applying
changes, and stops if an external editor has changed them.

Read the [Evil Cat product notes](docs/evil-cat/01-product.md),
[controller walkthrough](docs/evil-cat/07-controller.md) and
[experiment results](docs/evil-cat/08-trials.md) for a worked example.

## Play the original diagram sandbox

Connect a DualShock 4 or compatible controller. With PostgreSQL configured as
described in `notes.md`, start the desktop game from the repository root.

```bash
scripts/play
```

To start in borderless fullscreen, run `TERRAN_FULLSCREEN=1 scripts/play`.
Use **Options → Toggle fullscreen** to switch back to a window.

For the browser, build with `scripts/web`, run the station service and open
http://127.0.0.1:7410/ in a browser. Press a controller button with the tab in focus.
The launcher selects hardware WebGPU when available and falls back to WebGL 2.
Both clients can use the same station at once.

### First flight

Port Meridian manages berth reservations. Five stations make up the starter
city. The **User App** and **Admin App** both use **Harbor Core**, the Rust
monolith. Harbor Core writes to **Postgres** and reads from **Redis**.
The floating **Backend** tag gives its architectural role. Its name stays
in the lower-left panel.

1. Press **Cross** to inspect Harbor Core. Read its booking rule and review
   the connected services. Press **Circle** to close the inspector.
2. Choose **Square → Modules → Add module**. Pick a responsibility such as
   **Accounts**. Preview a radar dish, solar array or cooling radiator with
   **L1 / R1**. Use the right stick to orbit and hold **R2** for a close-up.
   **Cross** installs the module and **Circle** discards the preview.
3. Select an installed module to refit it or confirm removal. The station
   grows or shrinks in place and keeps its routes. If there is too little
   clearance for a new bay, move one of the neighboring stations first.
4. To create an independent station, choose **Square → Add service**, pick
   a family and choose its technology. **L1 / R1** cycle open docks on all
   three axes. Use the left stick and triggers for free placement.
5. **Triangle** cycles the proposed relationship, including no route.
   **Square** reverses its direction. **Cross** saves the service and its
   first route in one edit. **Circle** cancels.
6. Use **Cross → Add requirement** to attach a design note or **Square →
   Draw route** to link existing services. Pulses run from source to destination.
   Transfer capsules shuttle between stops on the longer bridge spans.
7. Press **Triangle**, select **Specify** and choose the service or the
   whole city under **Scope**. Confirm **Generate report**. Press **Square**
   in the reader to export a new Markdown file under `DIRECTIVES/SPECS/`
   in the configured project.

## Controls

| Control | In flight |
| --- | --- |
| Left stick | Fly and release the target lock |
| Right stick | Orbit a locked target or look around in free flight |
| L2 / R2 | Descend / ascend |
| L1 / R1 | Focus the previous / next service |
| L3 | Focus the service in the reticle |
| Cross | Focus or inspect |
| Circle or D-pad up | Fit the city into view |
| D-pad left / right | Zoom out / in |
| D-pad down | Toggle software tags |
| Square | Build, refit, move or connect services |
| Triangle | Open agent actions, or hold and flick the right stick to choose one |
| R3 | Hide the HUD for cinematic flight. Press a face button to restore it |
| Options | Background, runtime, report archive, flight manual and view settings |

On desktop, press **Options**, tap **D-pad up twice** to select **Toggle
fullscreen**, then press **Cross**. Repeat to return to a window. In Chromium
on Linux, **F11** toggles browser fullscreen. **R3** independently hides or
restores the HUD in either client.

In menus, use the D-pad to navigate, Cross to confirm and Circle to go back.
During placement the D-pad makes small adjustments. A red preview means the
hulls overlap or the position is invalid. Keyboard, mouse, voice and the
controller touchpad are unnecessary for this loop.

## What the agent reads

The city is a graph of services and directed routes. Each service has a stable
ID, name, type, technology, notes and up to 16 internal modules. A route
records **Depends on**, **Reads from**, **Writes to** or **Publishes to**.
Moving a service preserves its identity and routes. Removing it removes its
routes and modules from the diagram.

| Service | Technologies | Physical expansion per internal module |
| --- | --- | --- |
| Frontend | TypeScript, Slint, Electron | A laboratory bay on the truss between the two observation nodes |
| Backend | Rust, Python, TypeScript, Go | A pressure vessel and a matching transfer span on a larger ring |
| Database | PostgreSQL, Redis, SQLite | Another storage level with an exterior bay on alternating sides |

Modules have no independent position or routes. For example, adding **Search**
to the backend adds a section to that station. Building a separate search
service creates another station that can have its own dependencies.

`station/src/brief.rs` extracts the selected system, its incoming and outgoing
routes, and the systems at the other ends. Station scope includes the entire
graph. The agent sees module names under their owning services. Equipment,
positions, the backdrop and display aliases stay out of the prompt.
The station revision travels with the request and the archived result.

| Action | Purpose | Export folder under `DIRECTIVES` |
| --- | --- | --- |
| Research | Compare approaches and record open questions | `RESEARCH` |
| Specify | Draft responsibilities, constraints and acceptance checks | `SPECS` |
| Plan | Sequence implementation and verification | `PLANS` |
| Audit | Check dependencies, gaps and failure risks | `AUDITS` |
| Notes | Collect requirements and decisions | `NOTES` |
| Explain | Describe the system and its relationships | `NOTES` |

**Local outline** is the default. It summarizes the graph with deterministic
templates and checks. It never contacts a model, searches the web or runs
project code. **Codex** and **OpenCode** are optional local runtime adapters.
Selecting one and generating a report can send the scoped design to its
configured provider. See `notes.md` for configuration and current limitations.

## Project status

Each server hosts a shared city of up to 64 services and 192 routes.
The game includes five animated backdrops. Choose a black hole, white hole,
neutron star, Earth or the Sun. Construction saves on confirmation. The recent reports
menu shows the last 24 reports.

The diagram sandbox uses preset notes and call signs and produces design
documents. Its Postgres station records an architectural choice.

The workbench adds microphone dictation, model selection, code review and
Docker execution. Select a completed audit or check in Runs and press
Triangle to prepare a repair. At confirmation, Square adds a voice
instruction. Press L3 to assign the report to several services or modules.
Each agent reads an approved snapshot. Review and apply its proposal before
the next agent can build on it. Only Docker actions start the application
and its project database. Spoken responses, persistent conversational
threads and a terminal client remain future work.

See `DIRECTIVES/SPECS/STACKS.MD` for the target stack and
`game/src/assets/CREDITS.md` for asset licenses. The original design
proposal remains available with `git show a89f6fc:README.md`.

## License

MIT © 2026 Task Force Wingman. See `LICENSE`.
