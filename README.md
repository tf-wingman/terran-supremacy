# Terran Supremacy

**Build software by building a city in orbit.** Fly between the towers of your
backend, lay out a ring of database modules and draw a route from a screen to
the API that feeds it. Dock at either end, open the agent menu and ask what
would break if you changed the contract.

Terran Supremacy is an experimental AI coding tool in the Wingman family.
Air Command puts coding sessions at the center of the experience. Here, the
starting point is a 3D world you design with a PlayStation controller and your
voice. Take the satisfaction of tracing a production line in *Factorio*, the
scale of city planning in *Anno 2205* and the freedom to build by hand in
*Minecraft*. The thing you take away from a session is working software and a
place you know how to find your way around.

**Project status** — This repository contains the design and license. The
clients and coding integrations described below are planned. There is no
playable build yet.

## First flight over Port Meridian

Imagine you're building a docking scheduler. Ships need to reserve berths, and
the harbor master needs a live arrivals board.

1. **Build the database ring.** Place a Database megastructure, choose
   PostgreSQL and ask for a new instance in Docker. Name a schema “Harbor” by
   voice. Place two table modules along the ring, `berth` and `reservation`.
2. **Give the station a rule.** Focus on `reservation`, open **Bounce ideas**
   and say, “Two ships can request the same berth at the same time. How do we
   make sure only one gets it?” Ask the agent to compare approaches, then save
   the decision with the module.
3. **Build a control tower.** Place a Python Backend megastructure above the
   ring. Add a Reservations API. Draw a link to `berth` for reads and another
   to `reservation` for reads and writes. Ask for an implementation plan that
   includes a test for simultaneous bookings.
4. **Hang an arrivals board over the docks.** Build a TypeScript Frontend
   megastructure. Add an Arrivals screen and connect it to the API. Follow the
   route back down to see which tables supply the board.
5. **Put the design to work.** Review the plan, ask the agent to implement it
   in the project workspace and inspect the diff and test results. If the
   booking test fails, return to the reservation module and continue the
   conversation with the failure in view.

Later, fly up to the arrivals board and ask, “Can we show why a ship is
delayed?” The route you built gives you a way to explore that question one
stop at a time, from the screen through the API to the stored data.

## How the station maps to software

| In orbit | In the project |
| --- | --- |
| Station | A software project, its working directory and its saved world |
| Megastructure | A major part of the system, such as a frontend, backend or database |
| Module | A unit you can name, inspect, connect and discuss with an agent |
| Link | A directed relationship, such as a screen calling an API or a service writing to a table |

You decide the shape of the station. Cluster related modules around a hub,
stack services in towers or leave a gap in a ring for the next expansion.
Fly close to work on a single table. Pull back to see which systems depend on
the whole database.

To draw a link, select a source, trace a path through space and snap the other
end to a destination. Choose what the connection means and inspect it from
either end. A bend in the route is a visual choice. Changing its destination
is an architectural decision.

**Layout, design and implementation are separate.** Moving a tower preserves
its links and history. Drawing a new link records intent. The station should
show which connections are still proposals, which have code behind them and
what the latest checks actually verified. Removing a table from the layout
must never silently drop it from a database.

## What you can build

The initial design covers three kinds of megastructure. The technology choices
below describe the software you build inside the game.

| Megastructure | Initial technology choices | Example modules |
| --- | --- | --- |
| Frontend | TypeScript for web UIs | Screens, components, forms, API clients |
| Backend | Python, TypeScript, Go, Rust | APIs, jobs, external service connectors, AI model registries |
| Database | PostgreSQL, SQLite | A table, a group of tables or a PostgreSQL schema |

Desktop applications belong on the frontend side of the station. Planned
options include Slint with Rust and Electron with TypeScript, with room for
other desktop frameworks compatible with the supported languages.

### Bringing a database online

- **PostgreSQL** — Describe an existing service by voice, select the detected
  instance and verify the target. Alternatively, review and confirm a proposal
  to provision a new PostgreSQL container with Docker.
- **SQLite** — Select an existing database file or dictate a name for a new
  file in the project. SQLite needs no server or container.

Once connected, inspect the database and choose how much detail to give each
module. A small schema might fit in one module. A busy part of the system
might deserve a whole district with one module per table. Keep credentials
out of voice transcripts, agent conversations and station labels.

## Playing with a controller and voice

The **PS4 DualShock 4** defines the entire control scheme. A PS5 DualSense
uses the equivalent controls. Every client requires a controller and a
microphone. Keyboard, mouse and controller trackpad input are intentionally
unsupported. All free-form text comes from speech, including project names,
paths, identifiers, prompts and corrections.

### Proposed flight controls

| Control | Action |
| --- | --- |
| Left stick | Fly forward, backward or sideways |
| Right stick | Look around or orbit the selected object |
| L2 / R2 | Descend / ascend |
| L1 / R1 | Cycle nearby targets or switch tabs in a panel |
| Cross / Circle | Select or confirm / cancel or back out |
| Square | Open the build menu to place, move or connect structures |
| Triangle | Open agent actions for the current selection |
| D-pad | Navigate choices or page through a document |
| L3 | Center the view on the selected object |
| R3 | Hold to speak a command or dictate into the active field |
| Options | Open station settings, including model and audio choices |

In build mode, fly a preview into position and press Cross to place it.
While drawing a route, Cross sets a waypoint or attaches the endpoint.
Circle backs up one step. The same buttons work in a confirmation panel.

For exact text, say “reservation underscore id,” check the preview for
`reservation_id` and confirm with Cross. If speech recognition gets a path or
name wrong, select the mistaken part and dictate or spell the replacement.

## Talking to agents

Press Triangle on a module, link, megastructure or the station itself. The
menu shows what the agent will be discussing. A question about one table can
stay local to that table or expand to include its callers and related plans.

| Action | What you get |
| --- | --- |
| Bounce ideas | A conversation about alternatives and trade-offs |
| Research | Findings, sources and open questions saved with the subject |
| Plan | A proposed sequence of changes and checks |
| Implement | Work in the project directory with changes available for review |
| Audit | Findings about the design or code, with supporting evidence |
| Voice chat | An ongoing spoken conversation about the selection or any other topic |

**Voice chat** keeps the conversation open as you fly. The current subject
stays visible until you switch it, so passing another object won't change the
topic. Use the controller to mute the microphone or leave the conversation.

Ask for a spoken reply, open the full text in a reading window or use both.
For a long audit, listen to the summary while paging through the findings.
Return to the object later to reopen the report and pick up the discussion.

## Three ways to play

| Client | View of the same station |
| --- | --- |
| Command line | A live terminal rendering of the station with a targeting reticle, routes, menus and reading panes |
| Native desktop | A full 3D game with free flight, spatial construction and close-up inspection |
| Web app | A browser-based 3D view with the same building tools, controller actions and voice interactions |

A station belongs to the project across all three clients. Start a design on
the desktop, reopen it in the terminal and review the resulting plan in the
browser. Each client must support the whole loop with the controller and
microphone, including setup, review and recovery from errors.

## Local coding runtimes and project memory

Terran Supremacy follows Air Command's approach to native coding sessions.
It connects directly to the **Codex app-server** and the **OpenCode background
service** on the player's machine. Choose a runtime and one of the models it
reports as available. Choose a reasoning level when that runtime and model
expose the option. Otherwise the runtime's default applies.

Terran Supremacy owns its configuration and a private database for saved
worlds, object identities, links, conversation history, context, decisions
and reports. It associates that history with the relevant project files and
native agent sessions. Renaming a module or moving it across the station
keeps those associations intact.

This database is separate from every database you build in orbit. Terran
Supremacy runs independently of Wingman and Air Command. It requires no
Wingman services, fleet configuration, shared database or conversation store.

## License

[MIT](LICENSE) © 2026 Task Force Wingman
