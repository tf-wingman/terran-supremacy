# Evil Cat • Workbench experiments

## Trial 1 • One implementer and seven short notes

**Question.** Can a human describe the suite at a high level and still get a functioning system? This trial measured the first useful build, including setup, code review, deployment and interaction with the result.

**Method.** On 14 December 2026 the operator read the independent descriptions in this folder, then used the native Bevy game with a virtual PS4-style Linux gamepad. Piper spoke short sentences into a dedicated PipeWire microphone. Whisper transcribed each take locally. The operator read the on-screen transcript and accepted or retook it with the gamepad. This exercises the real audio path, input bindings and confirmation flow. It does not measure background noise or the comfort of a physical controller. A separate disposable Chromium station exercised the browser's MediaRecorder path using an audio test stream.

The starting workspace contained zero files. At revision 20 the graph had five services, five directed links, seven project notes and seven modules. The operator chose **Implement → Whole project**, using GPT-6.3 Astra at medium reasoning effort. The generated job input was 5,685 characters. It included the graph, accepted speech and generic deployment rules. The worker could access its project tree through file tools. It had no access to the reference repository, screenshots or this notebook.

**Result.** The worker proposed 26 files in about six and a half minutes. The operator inspected the project input, file list, diff, Dockerfiles, dependencies and checks before applying the proposal with the controller. Build and start succeeded on the first attempt. The second, disposable deployment passed its Python checks. Both used Docker PostgreSQL 18 and Redis 8. The public service was a same-origin web server. No bind mount or host database was needed.

| Observed in the browser | Gap relative to the product |
| --- | --- |
| A red cat, dark launcher, seven routes and tool switcher. All pages fit 1440 by 900. | The launcher lacked theme, demo and account flows. Every editor required a project. |
| Two prompts generated original procedural images at 1280 by 720. The gallery retained them. The visible balance moved from 1000 to 998 credits. | A choice of two renderers covered still images only. No reference panel, dynamic parameters, voice design, music or model binding diagnostics. |
| Selecting the second image in Motion and rendering produced a playable four-second, 960 by 540 film. The balance decreased by another half credit. | One duration applied to every image. No per-shot editing, storyboard, character references, soundtrack or final assembly workflow. |
| Image adjusted brightness, rotation and monochrome. Video exposed start and duration. Audio showed a waveform for a three-second test file. | Selecting that file immediately sent it to the assets endpoint. No browser-local editing, layers, selection handles or edit history. |
| Engage and Slides offered editable title and body text, a background and PNG output. Slides also had presentation controls. | Engage rendered a poster instead of a post in a feed. Slides needed an editable deck, thumbnails, speaker notes and a portable document. |

**Why a passing test was insufficient.** The worker verified asset production, ranges, a real film, accounting, failure handling and persistence against its own interpretation. It could pass these checks while missing the product's distinct authoring workflows. The registry joined a model name, media kind and price. It did not distinguish operations, provider schemas, model capabilities and versioned bindings. A procedural landscape renderer also cannot establish learned image generation.

**Independent code audit.** A second, read-only Codex instance reported eight findings. Among them were a save acknowledgment overwriting the dirty indicator, job polling coupled to a project selected in a separate tab, export of a different image revision and an interrupted render leaving files behind. These are inspection findings. The browser test above did not reproduce every race. The audit also flagged that its attached checks did not carry a source version. A revision of the station alone cannot identify which approved changes were running.

### What changed in Terran

- The smaller recognizer heard “dark nitty” for “dark navy.” Retaking the sentence with a larger English model recovered the color. “Engage writes posts” became “engage rights posts.” Rephrasing worked. Brief edits should be short enough to repeat without losing other requirements.
- While a worker was still preparing its first patch, the review screen said “0 files.” The active view now shows model and effort, and the main flight screen shows the latest activity and a review count. Press Triangle twice to reach runs. Labels move around that display.
- The original build screen stayed on the Compose command for almost two minutes. The second deployment showed the service and step number while Docker was building. Only recognized labels reach the activity display.
- One service can contain most of the visible product. Splitting at the service boundary alone leaves one person responsible for seven editors, shared navigation, account flows and integration. Test smaller ownership areas within the Web station next.

**Decision.** Discard this baseline through the IDE and retain its architecture and accepted notes. The missing workflows, local-file behavior and model architecture justify a new implementation. The next pass needs a reviewed contract, service-specific speech, distinct module responsibilities and browser checks covering the full product.

**Reset check.** After the controller confirmation, the managed directory was empty. No containers, volumes, networks or locally built images for the first deployment remained. The graph and requirements survived. Old run records still described the experiment, with the patches cleared. The next trial therefore starts from the same user intent with no inherited source files.

## Trial 2 • Shared contracts and editor teams

**Voice friction.** The recognizer produced “tablets” for “templates” and “renovations” for credit reservations. “Starter layouts” and “credit holds” worked. A busy team needs to fix two words without losing the rest of the note.

In a live desktop check at revision 80, “seeded layouts” became “seated layouts.” The operator first deleted “with audio” and restored it with Triangle. They then selected the two incorrect words with the D-pad and dictated “different layouts for each random seed.” The server still had revision 80. One press of Cross saved the corrected sentence to the Media Generation module as revision 81. The transcript kept a capital D from the second take. The operator can judge this on the combined draft before committing it.

### From a station to parallel work

At revision 85 the station had 60 accepted requirements, five services, five links and 19 modules. The operator spoke at project, service and module level. A project planner using GPT-6.3 Astra at high effort wrote a contract in 426 seconds. One extra spoken instruction made the train poster to movie journey the release check. The operator reviewed the plan on the desktop and applied it to the empty project. Implementation jobs used the same model at medium effort.

| Assignment | Elapsed per job | What the team owned |
| --- | ---: | --- |
| Postgres and Redis | 234 s and 97 s | One team per service kept the schema and the delivery protocol coherent. |
| API, Web and Worker foundations | 605 s, 875 s and 376 s | Shared types, service entry points, dependencies and handoff notes. The worker foundation started after the API and queue contracts were available. |
| Five API modules | 139–358 s | Accounts, AI Factory, Model Registry, Credit ledger and Media Library. |
| Seven Web modules | 327–424 s | Each team implemented one whole editor, including controls, state and tests. |
| Four Worker modules | 129–234 s | Media Generation, Rendering, Voice synthesis and Text Assistant. |

These times include the model's own file reads and changes. Several jobs overlapped. They exclude controller review, Docker and later repairs. The first three API jobs started together from the same approved files. The operator also tried assigning a Web editor while the shared Web team was active. Terran blocked that choice. Canceling a two-team selection at confirmation started no jobs.

### What integration revealed

- Reading the Web foundation required navigating 46 changed files. A file index with line counts and a persistent path made it possible to find the server, dependencies and module interfaces directly. Square from Runs now skips to the next proposal. A jump to a file never confirms a change.
- The first image check covered 201 approved files, while the last five teams were still writing. TypeScript found an invalid dimension type in the shared contracts and a potentially missing canvas context in video playback. The same errors recurred when all seven editors were present. The operator opened that second report in the Web scope, pressed Triangle, added a spoken instruction about editor tests and confirmed. The recorded input contained that compiler report and the voice instruction. The unrelated database failure was absent.
- The first PostgreSQL install stopped at a reserved index name. The operator selected Postgres and explained that revision one had never shipped. That team fixed the canonical file and the independent initial snapshot, updated their checksum and added tests for expiry and duplicate session tokens. The two files matched byte for byte. A fresh database and a migrated database had matching schemas and passed the SQL fixtures.
- An active queue consumer can take the job that a transaction test just created. Local suites now run before the long-lived processes start. An independent Docker fixture wrote a marker in those suites and checked that a live worker was absent. When all services started, the worker was present and the first marker was gone. This verifies separation of test and public workflow data.
- The initial worker test entry point covered shared code only. Each module supplied its own tests, which went undiscovered. An additional spoken instruction asked the worker team to run all four groups and fail on missing coverage. The team also found a mismatch between identifiers for private output files and the assets in PostgreSQL.
