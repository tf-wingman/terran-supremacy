# Terran Supremacy

**Draw a software architecture by building a station in orbit.** Fly through
the system, dock a new service, connect it to a database and turn the design
into a specification, plan or audit. One Bevy game runs on desktop and web.
Both clients share a local PostgreSQL station through the same Rust service.

## Play

Connect a DualShock 4 or compatible controller. With PostgreSQL configured as
described in `notes.md`, start the desktop game from the repository root.

```bash
scripts/play
```

For the browser, build with `scripts/web`, run the station service and open
http://127.0.0.1:7410/ in a browser. Press a controller button with the tab in focus.
The launcher selects hardware WebGPU when available and falls back to WebGL 2.
Both clients can use the same station at once.

## First flight

Port Meridian plans berths for arriving ships. Its **Backend** tag identifies
the software role. **Harbor Core** in the lower-left panel identifies the
specific Rust service. The other tags distinguish the frontend, API, Postgres,
SQLite, authentication, notifications, monitoring and queue.

1. Press **Cross** to inspect Harbor Core. Read its booking rule and follow
   one of the listed relationships to its neighbor.
2. Press **Square** and choose **Add structure**. Pick a type and technology.
   Each structure has six docking directions. **L1 / R1** cycle open docks.
   Use the left stick and triggers to place a structure anywhere in 3D.
3. Read the proposed relationship below the preview. **Triangle** cycles
   the relationship, including no route. **Square** reverses its direction.
   **Cross** saves the structure and route in one edit. **Circle** cancels.
4. Use **Cross → Add requirement** to attach a design note. Use **Square →
   Draw route** to connect two existing systems. Light pulses travel from
   the source to the destination.
5. Press **Triangle**, select **Specify** and choose the subject or the
   whole station under **Scope**. Confirm **Generate report**. Press
   **Square** in the reader to export a new Markdown file under
   `DIRECTIVES/SPECS/` in the configured project.

## Controls

| Control | In flight |
| --- | --- |
| Left stick | Fly and release the target lock |
| Right stick | Orbit a locked target or look around in free flight |
| L2 / R2 | Descend / ascend |
| L1 / R1 | Focus the previous / next structure |
| L3 | Focus the structure in the reticle |
| Cross | Focus or inspect |
| Circle or D-pad up | Fit the entire station into view |
| D-pad left / right | Zoom out / in |
| D-pad down | Toggle software tags |
| Square | Add, move, connect or remove structures and routes |
| Triangle | Open agent actions, or hold and flick the right stick to choose one |
| R3 | Hide the HUD for cinematic flight. Press a face button to restore it |
| Options | Background, runtime, report archive, flight manual and view settings |

In menus, use the D-pad to navigate, Cross to confirm and Circle to go back.
During placement the D-pad makes small adjustments. A red preview means the
hulls overlap or the position is invalid. Keyboard, mouse, voice and the
controller touchpad are unnecessary for this loop.

## What the agent reads

A station is a graph of structures and directed routes. Each structure has a
stable ID, name, type, specialization and notes. A route records **Depends on**,
**Reads from**, **Writes to** or **Publishes to**. Moving a structure keeps
its ID, relationships and notes. Removing it also removes its routes. These
edits only update the diagram.

| Structure | Available choices |
| --- | --- |
| Frontend | TypeScript, Slint, Electron |
| Backend | Rust, Python, TypeScript, Go |
| Database | PostgreSQL, SQLite |
| Module | Authentication, scheduling, notifications, search, analytics, storage, payments, messaging, monitoring, AI |

`station/src/brief.rs` extracts the selected system, its incoming and outgoing
routes, and the systems at the other ends. Station scope includes the entire
graph. The prompt excludes positions, the backdrop and display aliases.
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

This build supports one shared station, up to 64 structures and 192 routes,
and five animated backdrops. Choose a black hole, white hole, neutron star,
Earth or the Sun. Construction saves on confirmation. The recent reports
menu shows the last 24 reports.

The longer-term design includes free-form speech, spoken responses, model
selection, persistent agent conversations, code implementation and managed
project databases. The terminal client is deferred. The current build uses
preset notes and call signs and produces design documents. A Postgres module
in the station represents an architectural choice and never provisions or
changes a project database.

See `DIRECTIVES/SPECS/STACKS.MD` for the target stack and
`game/src/assets/CREDITS.md` for asset licenses. The original design
proposal remains available with `git show a89f6fc:README.md`.

## License

MIT © 2026 Task Force Wingman. See `LICENSE`.
