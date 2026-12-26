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

### Browser release checks

A disposable Chromium session drove the built application. Local fixtures covered an image with transparency, two channels at unequal levels, a 48 kHz WAV, and short H.264 and WebM sources. A separate Docker container decoded downloads, inspected levels and rendered the exported PDF. A visual pass included both themes, a 390-pixel-wide launcher and laptop and desktop widths. Fixture files, accounts and browser profiles stay outside this repository.

| Journey | Outcome after repair |
| --- | --- |
| Guest image | Rotating, cropping, applying a filter and adding “MILE 42” survived reload. Independent decodes produced a 280 × 300 PNG with a transparent corner and a JPEG with the same corner flattened to white. |
| Guest video | Split at frame 45. The second clip had a 10% left crop, half volume and a timed caption. The three-second 1280 × 720 VP9 and Opus file decoded to 90 frames on this run. Seeking worked. The two audio excerpts measured −21.1 and −27.1 dB. Browser recording runs in real time, so frame count can vary with load. |
| Guest audio | Trimmed a stereo clip to frames 24,000 through 119,999. Normalized, added fades, used undo and redo and reopened the draft. The PCM16 file held 96,000 stereo frames and peaked at −1 dBFS. The outer 20 ms on either side were quieter. |
| Guest Motion | Replaced a frame with a second local image. Duplicated and removed a shot, switched views and previewed a two-shot sequence with a dissolve and stereo audio. |
| Engage | Formatted the opening, attached a picture and selected the second sentence including its leading space. Rejected a proposed edit, approved a shorter version, copied the post and reloaded. The preview retained the space, formatting and picture. |
| Slides | Edited three slides, placed the Image Editor export on the second page, saved notes and tested the keyboard presentation. The independently rendered three-page PDF matched the presentation and excluded the notes. Each page contains a raster image. |
| Signed-in film | Reviewed a quote, generated a poster and sent it to Motion. Duplicated the shot, changed its camera and transition, generated a six-second score and added it to the timeline. Canceling the first film quote cost nothing. The confirmed export was a six-second H.264 movie with 180 frames, stereo AAC and 12 distinct half-second samples. After logout and login the download was byte-identical. |
| Project and account isolation | A new project started empty. Three voice candidates produced different WAVs. A saved preset generated a 3.815-second line of narration. The first project could not select the second project's voice. Another account created a same-named project with an empty gallery, no presets and a separate 20-credit balance. |

The first account's film used 1.000 test credit for the poster, 0.500 for music and 2.000 for the film. The balance went from 20.000 to 16.500 with no held credit. In a second account the operator canceled a 1.500-credit animation while it was rendering. The reservation returned, the canceled job survived reload and a confirmed retry settled once. The downloaded movie measured 1024 × 1024, six seconds and 180 frames.

### Defects that required another pass

- **Effects on selection.** Adding a slide or switching shots crashed two editors in current Chromium. Both returned a scrolling promise from a React effect, so React tried to call it as cleanup. Separate module assignments fixed both. Reload recovered the existing drafts. The new browser test option follows directly from these failures.
- **Real files versus fixtures.** A decoder warned that an open WebM cluster was inside a finite parent. The first repair replaced a warning with a blocked export. Inspection of a real download revealed a finite first cluster spanning three streaming clusters. A second spoken instruction described that shape. After the repair, decoding and seeking produced no warnings.
- **Whitespace.** The local writing assistant trimmed the leading space from the selection. The feed read “42.The”. A targeted instruction led to a regression test for spaces, line breaks and neighboring formatting.
- **Prompt coverage.** An underwater prompt initially produced a train. Two further requirements for Media Generation added reef, orbit, coast and abstract compositions. The same reef prompt with seed 971 then yielded a jellyfish poster with byte-identical output over two runs. An orbital scene and lighthouse exported at different aspects. The offline engine matches keywords to a finite set of illustrations.
- **Voice quality.** Feeding a narration export back to the workbench microphone produced an incorrect transcript for “platform eight”. The operator canceled that draft. This identifies a speech quality issue without separating synthesizer error from recognition error.
- **Repair coordination.** A read-only project audit raised ten concerns. The operator reproduced one by sharing a deck, creating an empty local draft and asking to reopen the shared document. The empty local draft appeared again. A separate fixture with 48,020 samples per channel showed how rounding asset duration to whole milliseconds could reject a valid clip. The operator selected the audit, recorded one instruction and split the work between API, Web and Worker. All three recorded inputs contained the start and end of the selected report and the shared instruction. The three owners proposed independent changes after 262, 490 and 310 seconds respectively.

### Releasing the repaired application

The approved build contained 312 files. The first Firefox job failed at registration and sign-out. Its test expected HTTP 200 on sign-out. The API returns 204. The next run reached the slide save check, where the test looked for a button named “Saved” and let typing race picture import. The Web owner changed the check to wait for painted pixels and read the visible status. It retained reload and pixel checks. The operator selected the report and dictated one focused request for each correction. No changes went directly into the application.

The first full run including the browser image stopped after 374 seconds. **Test browser only** reproduced the initial failure on an empty stack in 53 seconds with the build cache warm. The full release run on the repaired files finished in 289 seconds. These timings include container startup and cleanup. They cover different amounts of work.

- All 59 API and 63 worker tests passed along with the public Night Train journey and 11 Firefox checks. Firefox covered registration, cookie rotation, reload, guest editing, recovery after session loss, sharing a deck and keeping rejected post text private.
- The clean schema, ordered migrations and upgrade driver agreed on a fresh database. Four SQL fixtures ran on each path. An additional migration fixture kept the existing audio asset intact. Five more fixtures prepared an empty history, missing revision, future revision, incorrect checksum or partial schema. Each had to fail with the expected database error and retain the prepared state.
- The first live upgrade stopped after restoring its backup. A second attempt isolated two lines of schema drift in the rehearsal. Repeating that restore on a disposable baseline exposed the cause. PostgreSQL changed the parentheses it emitted for two constraints combining `BETWEEN` and `AND`. Terran now tests an upgrade from a restored copy too. When necessary, it lets PostgreSQL parse both schema dumps before comparing them. A separate fixture verifies that dropping a column still stops the rehearsal.
- The third upgrade verified the rehearsal, updated the original database and started the services in 42 seconds. The operator reopened the exact 48,020-frame draft that had failed to share, shared it, reopened the project document and reloaded. A separate decoder measured 48,020 stereo frames at 48 kHz. Opening the existing shared slide deck from a different blank local draft restored the title and notes. Canceling a subsequent replacement preserved the original deck.
- After signing back into the first account, the available balance was still 15.500. The old six-second movie downloaded with exactly the same bytes. Both its video and audio streams decoded completely.

The operator kept this build. It supports the seven editing workflows and cross-tool media use. The remaining differences include a restricted illustration vocabulary, synthetic voices and a raw document comparison that requires reading serialized data. The next iteration can target those gaps without erasing the projects used to test upgrades.

### Adding a second speech model

The operator asked **Research options** for a way to keep narration offline. The report preferred Piper. It could inspect the code but could neither download a candidate nor measure it. The operator chose to test Kokoro with three English speakers, leaving saved voices and the old default intact. A short recording set the choice and the price of 0.500 test credits.

The API owner extended the registry and documented its model and speaker contract. After review the operator selected the original research again, added the decision with Square and split the implementation between Web and Worker. Both received the same decision and research. Their separate proposals arrived in 124 and 182 seconds.

The first image build stopped at an intentional checksum check. The operator compared both SHA-256 values against independent downloads of the public release, attached the Docker failure to a repair and used L1 to narrow the pending job to Worker. The assignment retained the accepted voice instruction and both digests. The reviewed repair changed two checksum constants and one handoff document. This verifies which bytes the image contains. It does not establish who produced them.

The full run on 324 approved files took 592 seconds, including image builds. It passed the SQL and restored baseline checks, 62 API tests, 68 Worker tests, the public Night Train workflow and 13 Firefox checks. The Worker suite rendered the same short sentence with Heart, Bella and Michael in 11.99, 12.40 and 15.80 seconds from cold processes. A 400-character passage took 60.20 seconds. The Linux memory controller recorded a peak of 1,247,936,512 bytes for the disposable Worker container under a 2 GiB limit. The desktop showed the previous deployment until **Build and start** completed on the same approved files in 39 seconds.

In a disposable Chromium session the original voice preset was still available. The operator restored the same 67-character prompt, rendered it three times and downloaded three distinct 48 kHz mono PCM files. An independent decoder measured 4.325, 4.575 and 4.975 seconds. The wallet moved from 15.500 to 14.000 test credits with no outstanding hold. Playing the exports into Terran's virtual microphone recovered “platform eight” as “Platform 8” in all three new takes. The older preset gave “Glad for mate.” This is a comparison on a single line with one recognizer.

Two details still needed work. All three gallery rows said `natural-1.wav` and omitted the speaker. Restoring the second row did recover Bella. In Slides, the new comparison clearly separated the local and project titles and notes. Canceling and reloading preserved the original deck. A title change appeared under “Slide order” even though each deck had one slide.

### Revising behavior from the diagram alone

For the writing assistant, the operator switched to a stricter trial. From this point the operator used the controller, the voice transcript, the station's product summaries and the visible web app. A second agent could inspect a draft and return a private handoff to the next team. The operator saw only affected services, product behavior and check results. The previous experiments above included technical inspection and measurements.

The first Worker repair passed 68 API checks and 83 background checks on a private copy. Startup still failed. The operator asked a second agent if the change had weakened the checks or altered the meaning of the writing. The reviewer flagged a risk to accuracy and startup compatibility. A separate Web review raised questions about undo, private selections and a response arriving late.

This exposed a gap in Terran. Sending the review to a repair team gave the team the approved version without the reviewed changes. Now Triangle on a proposal review gives the original team its draft and the selected report. The proposal remains private and can be tested until the player decides. Accepting a revision retires earlier drafts in that chain. Rejecting it leaves the earlier ones available.

The Web and Worker teams revised in parallel. The operator caught a mistranscription of “share” as “cheer” and repeated the sentence. The revised Web proposal reported a remaining consent risk involving the API. Both revisions were accepted into the working version for combined checks. This left the running preview alone.

The operator selected the link from Web to API and dictated a single rule. “For Engage project rewrites, send only words I select and confirm. Ask again if the selection or project changes.” Viewing the same link from API showed the rule once. Its implementation was assigned with a short request to test a project switch during confirmation. Both stations showed the active assignment. The link gives that agent access to the two endpoints only.

### Trying proposals before approval

The revised Worker proposal passed the database checks, 68 API checks, 96 background checks, startup and user workflows. The browser stage failed after 8 minutes 49 seconds. A separate browser run had failed before this Worker change. The operator accepted the Worker fix into the working version only. The live version stayed in place. Those observations narrow the investigation without proving which team caused the failure.

An independent review of the revised Web → API proposal flagged consent, sharing, retries, compatibility, undo and late replies. The operator opened that report and used Triangle to give the original team the proposal and the review together. The voice instruction was “Resolve the verified risks in this review. Send only my selected text. Keep undo safe and ignore late replies. Check the browser as well.” The team returned a replacement eight minutes later. A response marked “Addressed” is the team's assessment. It still needs an actual walk through the product.

Waiting through every suite to discover a browser failure made the loop slow. Publishing the change to try it would also have put the operator's projects in the experiment. Terran now has two independent paths from a proposal. R3 starts a temporary copy for a person to use. Triangle followed by R1 selects browser checks on a separate copy. Both paths keep the proposal pending. Checks on a proposal and isolated checks cannot certify the working release.

A Docker fixture exercised the trial mechanism independently of the product. It kept an original site online while running two successive trial versions, required clean storage at each startup, closed the trial and checked the original site again. The trial has a separate loopback host because cookies can be shared across ports on one host. Replacing a trial removes its server data. Use a fresh sign-in in the trial.

### Feedback from the browser

The first proposal trial could not start. The operator sent its result back through the station. With a later version running, Chromium showed a second problem. Confirming a selected passage reported that the post or selection had changed even though the operator had only pressed Confirm. The operator opened a failed browser check and described that exact interaction aloud. The Web and API team returned another draft. A browser check on a separate copy completed in 6 minutes 52 seconds.

On the trial site, the operator kept a private paragraph above a selected 76-character paragraph. The dialog correctly showed the selected text and destination. Canceling left project history empty. Confirming, accepting a shorter version and undoing the edit preserved both paragraphs. Project writing history showed the selected passage and the result. When the operator typed while waiting for a reply, the late result appeared as stale and could not overwrite the new text. A different project opened with an empty history.

These observations covered only the paths tried. An independent reviewer still flagged saving and undo history for further investigation. A longer invitation failed twice with an unhelpful verification message. A focused Worker check on a proposed repair failed after 3 minutes 54 seconds. The proposal stayed out of the working version. These trials used local models. Generation tests stopped here.

With 69 requirements, finding the right module by stepping through stations became slow. The **Spec** tab now presents the diagram in reading order. The operator jumped to a Worker rule, pressed R3 and spoke one extra instruction. The accepted rule and the one-time direction remained separate on screen. In Runs, several drafts for one issue had looked like several independent decisions. The latest draft now gets the review badge. Cross on a test, trial or assessment opens its exact proposal. Impact reports individual checks separately from full tests.

### Checking a proposal without generating content

At revision 94 the desktop showed five services, five routes and 69 rules across 30 sections. The **Spec** tab and the local text view at http://127.0.0.1:7417/spec.txt present the same accepted design. With a browser open alongside the game, the operator used **L2** to record observations against individual requirements. Three checks marked as working on one trial survived a workbench restart. Switching to the deployed app showed none of those marks. Replacing the trial gave the new build a fresh checklist.

The Web and API team proposed another change to shared drafts. Its **Try this** tab called out saving and undoing edits after a connection loss. In a disposable browser the operator edited a shared post offline. The status still read “Offline” after reconnecting. Opening the status menu and choosing **Save now** changed it to “Saved”. The extra sentence survived a reload. On a second pass, the operator typed offline, reconnected and pressed Undo. The second edit stayed gone after reload. Project writing history was empty.

This exercise covered text in one account. It did not establish what another collaborator could see, how attachments behaved or whether concurrent project renames were safe. The Web and API proposal remains isolated for review. The failed Worker proposal remains unapplied. The earlier deployment passed its full checks. Those results do not cover the newer drafts.
