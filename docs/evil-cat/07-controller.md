# Evil Cat • Building the project with Terran Supremacy

The operator reads the product notes. A worker receives the station graph, accepted speech, the selected action and a deployment contract. It can inspect the project's own files. The notes and reference application live outside that workspace. This separation lets us test whether a short human brief is enough to build a working product.

## Establish a baseline

Start with an empty workbench. Pick **Square → Dock API**. Repeat for Web, Postgres, Redis and Worker. The station places the services and connects adjacent responsibilities as they become available. Inspect the five routes. Web uses API. API writes Postgres and publishes to Redis. Worker reads Redis and writes Postgres.

From overview, press **Triangle** to open the whole project. From a focused station it opens that service. The left and right shoulder buttons move between the project and individual services. The D-pad moves between tabs horizontally and rows vertically. The right stick still orbits the station while choosing actions.

In **Brief**, use **Name project** and say “Evil Cat.” Press Cross to start, Cross to stop, and check the transcript. Cross accepts, Square retakes and Circle cancels. The microphone stops after 26 seconds. Voice supplies text only. Saying “build and start” in a requirement cannot launch a build.

Choose **Add requirement** or press Square in the brief. Speak one idea per take. Check critical words, lists, names and quantities before accepting. To remove an incorrect note, select the row, press Cross, read the complete note and press Square to confirm removal. A change elsewhere in the station cancels a pending note removal.

### Correct a few words

At **Review transcript**, tap D-pad Right to select the first word or Left to start from the end. Left and Right move the highlight. Down extends it by one word, Up shrinks it. Press Cross to say the replacement and Cross again to stop. Circle returns to the original transcript. Square while selecting deletes the highlighted words, provided some text would remain. Triangle undoes the most recent correction.

Read the complete result before accepting. Changing a selection, recording, deleting and undoing are draft operations. The correction uses the old phrase's ending punctuation. Capitalization still comes from the recognizer, so double-check identifiers. The same controls work for one-run instructions.

When the recognizer struggles with an identifier, select the wrong words and press **Triangle → Spell name**. The panel shows the radio alphabet. Say “capital Quebec, Whiskey, Echo, November, three” for `Qwen3` or “caps Oscar, November, November, X-ray” for `ONNX`. Stop with Cross. An unknown word gives you a chance to retry. Circle restores the original text.

Spelling starts in lowercase. “Capital” affects one letter. “Caps” and “lowercase” switch case for the rest of the name. Say “dot”, “dash” and “underscore” for separators. Check the corrected draft before accepting. At the transcript review, Triangle now means Undo. Radio words have no special meaning in normal dictation.

### Map responsibilities to structures

Use L1 or R1 to select a service. Look at its name and source folder. Select **Install module**, speak a short name and accept it after review. The same motion grows the object and adds a responsibility to its software description. Equipment can be refitted independently.

| Service | First modules | Why the service exists | Writable area for an individual worker |
| --- | --- | --- | --- |
| API | AI Factory, Model Registry | Validate requests, resolve models and coordinate work | `backend/` except `backend/db/` |
| Web | Studio, Motion | Describe an image, then use it in a sequence | `frontend/` |
| Postgres | Projects | Own the durable design, assets and job records | `backend/db/` |
| Redis | Job Queue | Agree on the delivery and retry protocol | `queue/` |
| Worker | Media Generation | Convert a job into an artifact | `worker/` |

Use project requirements for behavior that spans several services. Put layout constraints on Web, transaction boundaries on API and data invariants on Postgres. All services get the full context. The role limits where a proposed file can go. A module such as Model Registry stays inside its service and has no independent deployment.

### Assign one module

While focused on Web, API or Worker, press **L3** in Brief or Codex. Each press moves to the next independently addressable module and then back to the complete service. Selecting another service clears the module selection. A note recorded with a module selected stays with that module. Use short distinct names. “Image editor” and “Image-editor” would resolve to the same folder, so neither can be assigned independently.

With Studio selected on Web, **Codex → Implement** can write inside `frontend/src/modules/studio/`. The worker can read shared contracts and neighboring source. A second worker can change Motion at the same time. A service-wide Web implementation has to wait for both to finish. The data services keep one authoritative schema and one delivery protocol.

**Audit code** and **Research options** can read the same scope while a writer is working. Each uses one of the five slots and sees only the approved files at launch. Check the input fingerprint before acting on a report. One disposable Docker check can run alongside the agents. Starting or changing the live deployment requires an idle workbench.

Press Triangle twice from flight to check the active runs. **Input** shows exactly which service and module were selected. Each new run also records a SHA-256 fingerprint of its starting source tree. **Earlier input** means the managed files have changed since that run. It is normal for the originating proposal to show that label after approval. Run tests again after applying other changes to establish coverage of the new tree.

### Short first pass

These are examples of what to say. Slight changes in wording are expected. No prompt needs the route or database details of the reference implementation.

1. “Build Evil Cat, a creative suite. Open on a dark navy launcher with a red cat logo and seven colorful tools in two rows.”
2. “The tools are Studio, Motion, Image Editor, Video Editor, Audio Editor, Engage and Slides. Give each a working editor and its own route.”
3. “Use React and TypeScript with a compact header, blue accents and a tool switcher. Put the art in the middle.”
4. “In Studio, pick a model, type a prompt and generate artwork. Save results in a project gallery. Let Motion turn the pictures into a film.”
5. “Edit and export real photos, video and audio. Show a waveform. Use Engage for social posts and Slides for presentations.”
6. “Use a Python API, a model registry and an AI factory. Start with an offline art generator. Show cost and progress. Never charge for a failed job.”
7. “Store projects and jobs in Postgres. Use Redis for a durable queue. A separate worker makes the media. Test the whole journey in Docker.”

For the baseline choose **Whole project → Codex → Implement**. Check the displayed model and reasoning effort, then press Cross again to run. This measures what one worker can do with a compact brief. No manual editing is part of the trial.

## Develop with several Codex instances

1. Use **Codex → Plan contracts** for the project. In **Runs**, press Cross and inspect **Input** to check what the agent received. Read **Changes**. Look for shared identifiers, API responses, error cases, schema columns, queue messages, media access and one check that crosses all five services. Accept the plan only when those interfaces agree.
2. Select one service at a time with L1 or R1. Launch **Implement** for services that belong to one team. For a service split across teams, start with **Build shared code**. For Web this builds navigation, themes, common controls and the interfaces used by the editors. The shared worker cannot change the module folders. Apply the foundation before assigning the editors with L3 and **Implement**. Distinct services and independent modules can run concurrently. Every job starts from the applied files available at launch. A project-wide writer needs all other writers to finish first.
3. Open each run. The summary gives its handoff. **Changes** shows a unified diff. The left stick scrolls, the right stick moves quickly and the shoulders jump between files. Look at dependencies, commands in Dockerfiles, permissions and test coverage. Press Cross from Changes, then confirm. Square offers to decline a proposal or cancel an active Codex worker. The second press confirms a specific decision.
4. **Audit code** reads the project and reports findings. **Fix failures** also receives recent test, build, audit and log output. Choose the smallest service that can own the repair. Choose the project when the fix crosses folders.
5. Use **Docker → Run tests** for a temporary deployment with fresh data. Check the output in Runs. **Build and start** publishes the user-facing website on the displayed loopback address. **Inspect logs** retrieves service output. **Stop containers** preserves the persistent data.

### Assign several modules at once

With the whole Web service selected on the Codex tab, check the model and reasoning effort. Press Square for **Assign modules**. Use the D-pad and Cross to mark the modules that are ready. Check the folder and number of requirements for each one. Square reviews the group. Circle returns to selection. Cross from the confirmation starts a separate implementation job for every selected folder.

The workbench has five slots. A team busy with the shared service must finish before that service's modules can start. Review and apply that team's proposal first. A graph or source change cancels an unconfirmed selection. If a slot is taken while the requests are in flight, check Runs for the jobs that did start. The game names the requests that failed and leaves retries to the operator. Each proposal gets a separate diff and decision.

The orbital overview counts active jobs and outstanding reviews on each station, including its modules. The central display also counts jobs that cover the whole project. Triangle twice returns to the detailed run list.

### Research a decision, then assign it

1. Open **Codex → Research options** for the relevant project, service or module. Press Square at confirmation. Ask something like “How could we add natural English narration offline? Compare two options. Keep my existing voices and prices.” Press Cross to stop, check the transcript, accept it, then confirm the job.
2. The researcher can list, search and read the approved sources. It gets the same service graph and requirements as the implementers. It cannot write files, run shell commands, check the web or benchmark a model. Read the assumptions and verify external dependencies separately.
3. Choose the target scope with L1 and R1, and L3 on the Codex tab for a particular module. Enter Runs, open the successful research summary and press Triangle for **Use research**. Check the report and current source fingerprints. Square records your decision, including any departure from the recommendation. Cross starts a single **Implement** job.
4. To start several workers, press L3 at the implementation confirmation before launching. Pick services for a project assignment or modules within one service. Select with Cross, review with Square and dispatch with Cross. The chosen report and decision travel with every job. Coordinating shared interfaces first makes independent edits easier to integrate.

The research stays advisory. It is attached only when you select it. Add any permanent requirements to the Brief. For an implementation without research, choose **Implement** directly and use the same split controls.

**Read the write scope at confirmation.** For an implementation or repair, the whole project gives a single agent access to propose changes in every service and in shared files. Use L1 or R1 to narrow the job to a service while keeping the selected report, model and spoken instruction. Check the displayed folder. L3 offers a split if several owners should work independently. A job prepared for an individual module stays there.

### Split one audit across owners

Open **Whole project → Runs**. Read a finished audit or Docker report. On its Summary press Triangle to attach that specific report to **Fix failures**. Check the source fingerprint. If other work has landed, ask the workers to verify each finding against the current files.

1. At confirmation, Square records one instruction for all selected workers. For example, say “Verify the attached audit. Fix the issues in your service and add regression tests. Leave the database migration for later.” Review the transcript and accept it with Cross.
2. Press **L3** to split the assignment. Starting in Whole project lists service owners. Starting with Web lists the individual editors. Choose a whole service for problems that also touch shared files. A single module already has one owner.
3. Use Up and Down to navigate. Cross toggles each owner. Choose API, Web and Worker for a defect spanning the UI, job API and queue consumer. Square shows the exact set, model and effort. Circle backs up. Circle again cancels the group.
4. Press Cross to start the jobs. Inspect **Input** on each run to see the shared audit and the accepted speech. Each worker receives its own write scope, reads the approved files and returns a separate proposal. Inspect the handoffs before applying them. Run the disposable suite on the combined result.

Each request starts independently. A busy owner or a changed source can prevent dispatch. Check Runs before retrying a failed start. No worker sees another worker's unapproved edits.

### Review a large change

The **Runs** tab shows each module and its action on separate lines, with the status and elapsed time alongside. Press Square to jump to the next proposal awaiting review. This skips active jobs and completed decisions, wraps to the newest proposal and leaves the decision to you.

Open **Runs**, select the proposal and press Cross. In **Summary**, L1 and R1 jump between report headings when available. Move right to **Changes**. The shoulders now move between files. The pinned path identifies the file as you scroll. Press Triangle here to list the patch by file, with added and removed source line counts. A long line wrapped over three display rows still counts once.

Use Up and Down to select a file. Left and Right jump ten files. Cross opens the selected change. Circle leaves the list at the previous reading position. Neither action applies the patch. Review any dependencies and executable scripts alongside the implementation. Press Cross from the diff and confirm only when you want the whole proposal.

### Run the disposable checks

The **Docker** tab compares the approved files with the most recent full test run and deployment actions in Runs. These comparisons use the entire source fingerprint. A change to any approved file can produce **Earlier files** even if the architecture is unchanged. A browser-only check or image build never counts as a full test pass. **Started** records a successful startup check. The panel does not continually probe the application.

To iterate on a failure, run the smallest check that can reproduce it. The Docker tab adds these actions as their entry points appear in approved files. Pick one with the D-pad, press Cross to review and press Cross again to launch. Each starts fresh. The preview stays online.

| Action | What runs | When to use it |
| --- | --- | --- |
| **Test schema only** | PostgreSQL installation, migrations, upgrade fixtures and SQL tests | A constraint, migration or restore failed |
| **Test API only** | `backend/unit.py` with the connected data services | A registry, billing or request check failed |
| **Test Worker only** | `worker/check.py` with the connected data services | A provider, queue or rendering check failed |
| **Test public workflows** | `backend/check.py` with the application running | A request, generated file or export failed through Web |
| **Test browser only** | `frontend/checks/Dockerfile` with the application running | An interactive workflow failed |

The API and Worker scripts must each prepare their own fixtures. A separate check starts without data from a previous run. Once the focused check succeeds, use **Run tests** to check the combined product.

To repair a particular check, select the service or module to work on in **Codex**, then press Triangle to enter **Runs**. Open an image build, deployment, test, log or code audit. Press Triangle from **Summary** to attach that report to a repair. Check the displayed scope and source, add an optional spoken instruction with Square, then press Cross to dispatch. Circle backs out. The worker receives the selected diagnostic and the latest approved files. The ordinary **Fix failures** action uses the three most recent diagnostics.

**Docker → Run tests** starts fresh containers and volumes separate from the preview. For PostgreSQL it installs the canonical schema and, when a migrations directory is present, builds another database from the migrations. It compares the schema dumps. Include tests for required lookup values in `backend/db/tests/*.sql`. The IDE runs each test against both installation paths. A schema dump alone cannot verify seed data.

Use **Docker → Check images** to build the approved sources without starting the services. This catches compilation and dependency errors before every team has finished. The result goes to Runs and the next repair job can read it.

One disposable check can run beside the five agents. It checks the approved source at launch. If you apply changes while the tests are running, the report will show **Earlier input**. Test the current source again before release.

Image builds can download dependencies. The disposable services use a private Docker network without a route to the internet. Bundle all runtime assets during the build. For a large public model, have the first build print its SHA-256 digests and stop before loading the files. Check them independently against the intended release. Attach the build report to a Worker repair and say “Pin only the two verified checksums in this report.” Check both values again in Changes. No one needs to dictate 64 hexadecimal characters.

With only the data services running, the IDE runs `backend/unit.py` and `worker/check.py` if supplied. This prevents a live queue consumer from taking jobs out of a test. The IDE removes the test data, starts all services on fresh volumes, then runs `backend/check.py` through the Web service. Package the scripts at their source paths under `/app` in the corresponding images. Each script must exit with a failure status on a failed check. The first error stops the sequence. Inspect the run before requesting a repair.

### Upgrade an existing project database

Applying a new schema file changes the approved source. An initialized PostgreSQL volume still has its earlier schema. For an upgrade, give Postgres a clear instruction to preserve the first migration, add the next revision, update the canonical schema and supply `backend/db/upgrade.psql`. The script must use its own transaction, check the installed history under lock, accept an already-current database and stop on an unknown revision. Review that script and all included migrations in Files. Coordinate the application changes that depend on the new columns.

1. Run the disposable suite. Terran compares the clean installation with ordered migrations. With an upgrade script, it also starts at the first migration, runs the script twice and tries it on a current database. It restores a dump of the baseline to exercise the path the live rehearsal will take. Check the SQL fixtures, application tests and source fingerprint.
2. Finish active work in the preview. Select **Docker → Upgrade and start**. Confirm with Square. Terran builds the replacement images before it stops the application. It saves a private PostgreSQL dump, restores it into a temporary database and applies the project script to that copy. A schema mismatch stops the operation before the script runs on the original database.
3. After a successful rehearsal, Terran applies the script to the project database and compares that schema too. It starts the services and checks the web and API endpoints. Verify both an existing document and a new edit.

The run report gives the dump path inside the project's Postgres volume. The backup covers PostgreSQL only. The original media volume remains attached to the project. Keep an independent backup for durable data. Discard deletes the managed volumes, including these dumps. If a step fails after shutdown, inspect the last completed step before resuming. A committed migration stays committed if a later application health check fails.

For upgrade-specific tests, put a fixture in `backend/db/tests/upgrade.psql`. It gets a separate empty database. Install the original migration, add sample records, run the driver, then check that every required field survived. For a refusal case, put just the setup in `backend/db/tests/reject/*.sql`. Start each file with `-- expect: ` followed by the exact error text. The IDE installs a private copy of the first migration, runs the setup, and calls the driver in a separate session. It checks the error message and compares database dumps before and after. Any committed change or unexpected error fails the run.

### Test the browser on the same build

Assign Web an instruction such as “Add a disposable browser test for sharing a deck and opening it again after I start another draft.” Review the proposed `frontend/checks/Dockerfile` and test sources. The build context starts at the project root. Install the test browser in this image and supply a non-root default command. The runner should open the environment variable `WEB_URL`, use synthetic data, exit with an error on failure and print a count such as `Ran 5 tests`. Keep credentials and private content out of output.

**Run tests** discovers the Dockerfile and runs it after the public checks. The browser shares the test Web service's loopback interface at http://127.0.0.1:8080/ inside Docker. It receives no project volumes, published ports or database credentials. The runner is absent from **Build and start** and **Check images**. A project without the test Dockerfile ends its suite after the public workflow. Check the final report for the browser stage before claiming UI coverage.

When the test image is present, **Docker → Test browser only** runs the same browser suite without the other checks. It starts a fresh copy of the approved services on empty volumes. The suite should create all of its own users and projects, independent of the public workflow. A failure can be sent directly to Web with Triangle from the run summary. Check the build fingerprint and use **Run tests** before deploying.

### Read the approved implementation

From Brief press Left to wrap to **Files**. Use L1 and R1 to choose Web and L3 to select an editor. Each entry shows its folder. The lower panel shows the complete path, the number of files in that scope and a short source fingerprint. Postgres owns its schema separately, so those files disappear when the scope is API.

Press Cross to open the selected file. The left stick scrolls slowly and the right stick scrolls quickly. Up and Down move by twelve displayed rows. Wrapped lines keep the same source number. Use L1 or R1 to open a neighboring file in this scope. If the workspace changes, check the **Earlier source** warning, then press Cross to reload the same path. Circle goes back to the list.

Move the gold cursor with Left and Right to select a line, then press Triangle for **Audit here**. Check the service, file and line before dispatch. Square adds a spoken question. Cross submits a read-only review. The job records the source fingerprint, path and line, so a change made while the question is being recorded requires a fresh selection. If another agent has since changed a caller, check the source fingerprint on the resulting report before assigning a fix.

For example, open Web → Engage and choose `Assistant.tsx`. Find the call that requests an edit. Ask “Can the project assistant ever send unselected text or share a selection with the wrong project?” The agent can follow calls into the shell, API and tests even though the starting point is one editor. Check the paths in the answer before choosing the service that should fix it.

### Give one agent a short instruction

Use the **Brief** for behavior the product should keep. Use a run instruction for a particular investigation. For example, choose Web, press L3 until Motion appears, then choose **Codex → Fix failures**. At the confirmation screen press Square. Say “The second shot disappears after I switch projects and come back. Check that save.” Stop with Cross. Read the transcript and press Cross to attach it. The screen returns to the confirmation with the instruction, scope and model. Cross starts the worker. Square replaces the instruction. Circle backs out.

The instruction stays in the run's **Input** for review. It never becomes a station requirement. Subsequent workers can still see the applied change or diagnostic results. To hand down a rule such as “save each shot's duration,” add it to Motion in the brief. Keep secrets and personal data out of both kinds of speech.

## Decide whether the trial survives

Create something and try to use it in the next tool. Can a generation survive a refresh and become a shot? Does an exported file open outside the editor? Can someone change a post and return to it? Does a second project stay independent? Check a narrow laptop as well as a larger screen. Record missing behavior, confusing controls and speech errors separately.

If a trial is too far off, record the failures and use **Docker → Discard build**. Read the warning and press Square only when the selected project is disposable. This removes the managed working tree contents and deployment volumes. The server clears historical patches and declines pending proposals. The station, brief, job inputs, file names and result messages survive. Confirm an empty workspace before sending the next plan. Never dictate passwords or access tokens.
