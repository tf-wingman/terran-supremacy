# Voice and Captain Emma

Set `OPENAI_API_KEY` on the server. A local checkout can also read
`[ai.openai].api_key` from `.env.toml` at the repository root, with
`.env.toml.example` as a fallback. Git ignores both files. Keep the key
out of project notes, chat messages, screenshots and exported diagrams.

The editor starts with its microphone off. Give the browser permission on
localhost when you first enable voice. A headset helps in a noisy room,
particularly on desktop. OpenAI processes microphone audio while a voice
mode is active. These sessions can incur API charges.

| Mode | What the gateway sends to OpenAI | What comes back |
| --- | --- | --- |
| Dictation | Microphone audio for `gpt-transcribe` | Text after a pause. No agent tools or project context. |
| Emma | Microphone audio, editor context and requested tool results | Spoken responses, transcripts and editor actions. |
| Text | Typed turns, editor context and requested tool results | Silent text responses and editor actions. No microphone. |

Press **F4** during a voice conversation to turn off the microphone and
continue by typing. Closing the panel leaves the connection open. Use
**End session** in the captain’s channel to disconnect and stop playback.
Your draft and recent messages stay in the editor until you quit or reload.
The next conversation starts with fresh project context. Fleet assignments
keep running independently.

For dictation, focus the destination before speaking. If you switch fields
or diagrams while a phrase is being transcribed, the editor checks where
you began speaking. When it cannot identify the destination safely, it
keeps the transcript in Emma for you to copy.

Emma uses `gpt-realtime-2.1` with the synthetic Coral voice. Her conversation
can continue across diagram changes. A project name or active selection
can be part of the context. Tool results can include notes, code and browser
snapshots. Keep private information out of public search requests.

Try “Switch to the Auth diagram”, “Add a Postgres database called Accounts”,
or “Ask Codex to plan just the selected nodes”. Only a person can approve
implementation. Emma can prepare a plan and report on progress.

## Transport

Both clients stream mono 24 kHz signed PCM16 little-endian samples. The
Axum gateway opens a separate upstream connection for each local socket.
It waits for OpenAI to acknowledge the session before sending `ready`.

- `/api/dictate` uses server voice activity detection. Stopping capture
  releases the device immediately. The socket stays open briefly to receive
  a final transcript. The gateway orders transcripts by audio turn and
  matches each item ID to its speech start time. Each socket has its own
  audio clock, so two stopped sessions can finish in either order.
  Destination tokens stay in the editor. It checks the full detection
  window, including 320 ms of preceding audio, against the captured targets.
  Token zero marks an ambiguous or missing destination.
- `/api/voice` uses semantic turn detection. Talking over Emma stops playback.
  The gateway estimates the played portion from audio delivery time unless
  a client supplies an exact cursor. It discards unfinished tool calls and
  requests one follow-up after all results for a turn arrive.
- The editor attempts to reopen a previously healthy microphone connection
  after interruption or expiry. A reconnect starts a new conversation. The
  editor sends fresh context without replaying requests or tool results.
  Permission, authentication and quota failures require operator action.

## Verify

Run these from the repository root to check protocol behavior without using the OpenAI API.

```sh
cargo test --locked -p terran-server --lib realtime::
cargo test --locked -p editor voice::
```

The optional live test needs the configured API key, `espeak-ng` and
`ffmpeg`. It sends a synthetic utterance to each mode, checks the transcript,
and verifies that Emma asks to navigate to the expected diagram and speaks
after a simulated editor acknowledgement. It uses a fictional project. No
real project is modified and no microphone is opened.

```sh
cargo test --locked -p terran-server --lib realtime::live::dictate_and_navigate_by_voice -- --ignored --exact
```
