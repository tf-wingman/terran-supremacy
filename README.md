# Terran Supremacy

**Build a software architecture as a city in orbit.** Each independently
placeable station represents one service. Its modules describe what the
service does. Transit bridges between stations show software dependencies.
The same Bevy game runs on desktop and web. Both clients share a city
through a local Rust server and PostgreSQL.

## Play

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

## First flight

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
| Frontend | TypeScript, Slint, Electron | A boarding pier between the two terminal concourses |
| Backend | Rust, Python, TypeScript, Go | A new section in the rotating wheel and a larger fixed docking track |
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

The longer-term design includes free-form speech, spoken responses, model
selection, persistent agent conversations, code implementation and managed
project databases. The terminal client is deferred. The current build uses
preset notes and call signs and produces design documents. A Postgres station
in the station represents an architectural choice and never provisions or
changes a project database.

See `DIRECTIVES/SPECS/STACKS.MD` for the target stack and
`game/src/assets/CREDITS.md` for asset licenses. The original design
proposal remains available with `git show a89f6fc:README.md`.

## License

MIT © 2026 Task Force Wingman. See `LICENSE`.
