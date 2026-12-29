<h1 align="center">TERRAN SUPREMACY</h1>

<p align="center">
  <strong>Fly the diagram. Ship the code.</strong>
</p>
<p align="center">
  A visual IDE that plays like a space strategy game.<br>
  Map your architecture, brief Captain Emma by voice, and put Codex or OpenCode to work.<br>
  Command the fleet with GPT-Realtime-2.1 or dictate the Codex worker with GPT-Transcribe.
</p>

[![Watch the trailer. Fly a REST connection, deploy a queue, scope a Codex plan and inspect a working OpenCode release.](notes/flight.webp)](https://htmlpreview.github.io/?https://github.com/tf-wingman/terran-supremacy/blob/main/notes/trailer.html)

<p align="center">
  <a href="https://htmlpreview.github.io/?https://github.com/tf-wingman/terran-supremacy/blob/main/notes/trailer.html"><strong>▶ &nbsp; Watch with sound · 30s</strong></a>
  &nbsp; / &nbsp; <a href="notes/terran-supremacy.mp4?raw=true">Download 1080p</a>
  &nbsp; / &nbsp; <a href="#launch">Launch</a>
  &nbsp; / &nbsp; <a href="notes/flight-manual.md">Flight manual</a>
</p>

## The map is the architecture

The carrier is your Rust API. The glowing silo is PostgreSQL. Follow the SQL bridge between them or press **M** to turn the fleet into a flat system diagram. Both views edit the same graph.

Open **Atlas Commerce** and select **Orders API**. Press **Z** to fly in or **Enter** to open the checkout flow. **Alt+Left** takes you back to the master map. Open **CloudFront** to see the infrastructure behind the storefront.

## Give the fleet a problem

A customer taps **Pay**. The charge succeeds. The connection drops before the receipt comes back.

1. **Draw the retry path.** Deploy a queue and connect it to **Orders API**. Select the **Charge** bridge and press **E** to add a requirement.

   > Reuse the original idempotency key on every retry. Two attempts must produce one order and one charge.

2. **Lock the scope.** Shift-click the queue, **Orders API** and **Payments**. Choose **Plan** and confirm the selection. Terran includes the bridges between them. Keep drawing elsewhere while Codex or OpenCode prepares a proposal.
3. **Review the mission.** In **Fleet**, read the scope, specification, plan, directives and acceptance checks. Request a revision or choose **Approve and implement**. Only you can authorize implementation.
4. **Check the result.** Inspect the files, run the checks and export the source ZIP. For a first build you can run in the built-in preview, try the [Launch checklist walkthrough](notes/flight-manual.md#build-a-small-app).

## Launch

With an [installation package](packaging/README.md), open **Terran Supremacy** from your desktop or run `terran-supremacy`. The packages include the native editor, local host and both browser renderers.

To build from source on Linux, install stable Rust, PostgreSQL 18+, Vulkan drivers and the [system dependencies](notes/flight-manual.md#start-on-linux).

```sh
git clone https://github.com/tf-wingman/terran-supremacy.git
cd terran-supremacy
scripts/play
```

The launcher starts a private PostgreSQL cluster, the local host and the fullscreen game. **F1** opens the manual. **Ctrl+K** finds a project or diagram. You can draw, save and export without an AI account.

For the browser edition, [install the WebAssembly tools](notes/flight-manual.md#start-on-linux), run `scripts/play --web` and open http://127.0.0.1:7420/

## Take the controls

| Action | PlayStation | Keyboard |
| --- | --- | --- |
| Target a ship | Left stick or D-pad | Arrows |
| Browse bridges, then follow one | L1 / R1, then Cross | `[` / `]`, then Enter |
| Target actions / quick orders | Square / Triangle | R / Q |
| Talk to Emma | Create or Share | F4 |
| Dictate a note | R3 | F3 |

**Dictation** puts speech into the current field. **Conversation** lets Emma operate the editor, search the web, coordinate agents and test a local preview. Try *“Emma, open the Launch checklist project.”* The microphone starts off. [Set up voice](notes/realtime.md)

## Inside the engine

| Module | Engineering |
| --- | --- |
| [Station](station/) | A typed 2D graph with 25 object types, six link types and automatic 45°/90° routing. Import draw.io or JSON. Export draw.io, JSON, SVG or Markdown. |
| [Game](game/) | Rust, Bevy and egui render the 2.5D fleet and flat diagram. Grid snapping, radial menus and free mouse placement share one editor. |
| [Launcher](launcher/) | A WebAssembly bootstrap selects WebGPU or WebGL 2 for the browser client. |
| [Host](backend/) | Axum, Tokio, SQLx and PostgreSQL handle persistence and assignments. WebSockets connect Emma to OpenAI Realtime. |
| [Agents](backend/src/runtime/) | Bubblewrap isolates Codex app-server and OpenCode ACP sessions. Workers return structured changes. The host validates them and publishes a read-only release. |

The built-in preview runs static web apps with a root `index.html`. Export the source to run a backend or build step elsewhere. Voice, search and coding agents can send data to providers and incur charges. See [agent setup and release limits](notes/flight-manual.md#emma-and-local-agents).

[MIT license](LICENSE) · [Art and music](game/assets/ART.md) · [Verification](notes/flight-manual.md#verification)
