# Terran Supremacy technology stack

**Decision — Locked.** Build the native desktop game first. The web client
follows the desktop experience as closely as browsers allow. **The CLI is
deferred.** This specification covers Terran Supremacy itself. Projects
players build in orbit can use the languages and databases listed in the
[README](../../README.md).

## Implementation stack

| Area | Technology | Responsibility |
| --- | --- | --- |
| Workspace | Rust, Cargo workspace | Shared crates, native binaries and WebAssembly builds |
| Game | Bevy ECS | World representation, selection, construction and player actions |
| Desktop (flagship) | Bevy, Vulkan | Native 3D rendering, flight, construction tools and agent interfaces |
| Web | Bevy, WebAssembly (WASM), WebGPU | Browser build of the 3D game |
| Backend | Rust, Axum, Tokio | Shared service for all clients, world state and agent orchestration |
| Persistence | Local PostgreSQL, SQLx | Saved worlds, project context, conversations, agent runs and results |
| Client protocol | REST over HTTP, WebSocket | Commands and snapshots over HTTP, live updates over WebSocket |
| Controller | Bevy input, gilrs on desktop | DualShock 4 controls and equivalent DualSense mappings |
| Voice | CPAL for native capture, whisper-rs for recognition | Microphone audio and speech transcription |
| Agent integration | Rust, JSON-RPC, HTTP | Local Codex app-server and OpenCode service adapters |
| CLI (deferred) | Rust, Ratatui, Crossterm | Retro terminal rendering of the same world |

## Shared game and client boundaries

Keep world objects, links and player actions independent of rendering.
Desktop and web share Bevy gameplay systems, scenes and assets. Each client
handles camera movement, placement previews and animation locally. The
backend validates and persists confirmed changes and publishes updates to
connected clients.

The web build uses a small HTML launcher and generated JavaScript bindings
for WASM. Use browser APIs for gamepad and microphone access. The application
requires no TypeScript, handwritten JavaScript, Python or Node.js runtime.
The native desktop game runs without Steam, Proton or DirectX.

Every client uses a controller and microphone. Design around the PS4
DualShock 4 without its trackpad. Leave keyboard and mouse controls unbound.
Use speech for all free-form text. Send audio to the backend for shared
transcription. Spoken agent replies are required, with the speech synthesis
engine still to be selected.

## Backend ownership

Use the existing local PostgreSQL server with a dedicated Terran Supremacy
database. Keep configuration, history and storage independent of Wingman,
Air Command and the databases represented by player-built modules.

The backend connects directly to the local Codex app-server over JSON-RPC
and the OpenCode background service over HTTP. Offer models and reasoning
levels according to the capabilities reported by each runtime. Keep agent
sessions and project access on the backend so every client can resume work
on the same station.

## CLI — Deferred

Leave terminal implementation out of the initial release. Preserve the shared
game and protocol boundaries now. Later, render the station as a 2.5D
isometric space game using pixel-art sprites, Unicode half-blocks and a
limited color palette. Reuse the same controller actions, voice service,
world state and agent workflows.
