# Evil Cat • Building a product from the diagram

Read the [product brief](01-product.md), [creation workflows](02-studio-motion.md), [editing workflows](03-editors.md), [architecture](04-architecture.md), [AI factory and registry](05-ai-factory.md) and [data responsibilities](06-data.md). Keep the reference implementation outside the project. The operator translates those notes into requirements on the diagram. Each Codex team gets the complete design, a bounded assignment and the Docker contract.

Start with a dedicated empty workbench. The first useful milestone is a guest opening a tool, changing a document, closing it and finding it again. Try that journey before filling in the rest of the map.

## Draw five services

From orbit press **Square**. Dock API, Web, Postgres, Redis and Worker. Check the automatic connections. Web calls API. API needs Postgres and Redis. Worker also uses both data services. The arrows express the direction of each dependency. The workbench uses the selected roles and connections when assembling the Docker environment.

| Station | Possible modules | A short requirement to say |
| --- | --- | --- |
| Web | Studio, Motion, Image Editor, Video Editor, Audio Editor, Engage, Slides | “Show seven tools in two rows. Open the last draft when I return to a tool.” |
| API | Projects, AI Factory, Model Registry, Credits | “Only offer models the project can use. Explain why a model is unavailable.” |
| Postgres | Membership, Documents, Assets, History | “Keep the original asset. Every saved revision must point to its project and author.” |
| Redis | Job Queue | “A worker can retry a task after a crash. Never charge twice.” |
| Worker | Media Processing, Export, Narration | “Keep a canceled job out of the gallery. Let me retry a failed export.” |

Press **Triangle** from overview to open the whole project or from a focused station to open that service. Use **L1 / R1** in Design to change owners. Use **Cross** on a service, module or link to move inside it. **Circle** moves back up the diagram. **L3** cycles through modules. The right stick orbits the selection. Hold **R2** over a module to see the bay.

Use **Name project** to say “Evil Cat.” Select **Install module** and say one responsibility at a time. The new bay is part of its parent service. Only dock another station for a separately running service. Data modules share one database or queue writer.

## Turn notes into spoken rules

Highlight an owner and press **Square**. Say one behavior. Press **Cross** to stop recording, check the transcript and press **Cross** again to save. **Square** records another take and **Circle** cancels. A recording lasts up to 26 seconds. Speech supplies text. Only controller confirmation saves a change or starts work.

Use the whole project for common behavior. Choose one module for a local interaction. Choose a link when two services must agree. These instructions can be recorded separately.

- **Project** — “Let me explore without signing in. Keep my local drafts when I join a shared project.”
- **Web** — “Use a dark navy launcher, a red cat mark, compact navigation and colorful artwork for each tool.”
- **Web / Slides** — “When I reorder slides, their speaker notes move with them. Keep that order after reload.”
- **Web → API** — “When I share an edit, show what will be sent and which project will receive it. Ask again if either changes.”
- **API / Model Registry** — “Show what each model accepts, what it returns, whether it is available and what a job would cost.”
- **API / AI Factory** — “Use a deterministic test double. Do not call a live provider or run a real model during these tests.”
- **API → Postgres** — “When two people edit the same version, let the second person compare both drafts before replacing anything.”

Record a constraint on the project when it should apply to every team. An instruction to use test doubles describes the desired implementation. Before running automated suites, establish which checks can invoke providers or local models. Use manual editing journeys and read-only assessments when generation is out of scope.

### Correct words with the controller

At **Review transcript**, tap Right to start at the first word or Left for the final word. Move left or right to choose a word. Use L1 and R1 to jump five words. Down extends the selection and Up shrinks it. **Cross** records a replacement. **Square** deletes the selected words if text would remain. **Circle** during a replacement returns to the selected words. Press it again to leave the selection. Check punctuation, names and numbers before accepting.

With words selected, **Triangle** starts spelling. Say “capital Echo, Victor, India, Lima” for “Evil”. Use “caps” or “lowercase” to change case and “dot”, “dash” or “underscore” for separators. Press **Cross** to stop spelling. At transcript review, **Triangle** undoes the last correction.

For an existing requirement, press **Cross** in Design to open the rule menu. **Cross** edits its words, **Square** removes the rule and **Circle** keeps it. On the editing screen, **Square** starts a fresh recording.

## Read the project as one spec

Go left from Design to **Spec**. Up and Down move through requirements. **L1 / R1** change sections. **L3** jumps to the next service. The selection in the diagram follows the text. A link appears once under its originating service. An empty section is a good place to decide what is missing.

**Cross** edits the current rule. **Square** adds one. **Circle** returns to the matching row in Design. Press **R3** to prepare implementation of that rule. The confirmation shows the owner and the selected requirement. Use **Square** to add one spoken instruction for this run. For example, “Check what happens if I reload after moving the third slide.” The saved rule stays intact. **Cross** starts work. **Circle** cancels.

Rule numbers belong to the current design revision. Adding or removing another requirement can move a number. A confirmation that has gone out of date needs a fresh selection.

## Check the product against the diagram

Start a preview or trial first. In Spec press **L2** for **Browser review**. Check the address in the lower right and open it in your browser. Left and Right switch between the preview and the trial when both exist. Up and Down move between rules. **L1 / R1** move between sections.

- Try the behavior. Press **Cross** for working or **Square** for an issue. Press the same button again to clear a verdict. Leave untried rules unchecked.
- **R3** jumps to the next unchecked rule. **L3** goes to the next issue. The camera follows the requirement.
- Press **Triangle** on an issue to prepare a repair. Check the rule and the attached deployment. A pending proposal goes to its original team. **Square** adds your spoken reproduction steps. Check the confirmation before sending.
- **Circle** leaves Browser review. The regular Spec controls return.

A mark is a human observation about one deployment. It has no effect on automatic checks, approvals or release status. A rule moving to another position keeps its result. Rewording a rule, moving it to another owner or replacing a deployment starts a fresh check. Marks are shared by clients on the same workbench.

## Divide the work

Go right from Design to **Codex**. Choose a model and reasoning effort from the available account. For a first experiment, give the entire project to one agent. For the larger build, use the following order.

1. Choose **Plan contracts**. Review the proposal in **Runs** before accepting it. This gives teams a shared agreement about data, interfaces and integration. It does not produce a runnable product by itself.
2. Choose **Build foundation** on a complete Web, API or Worker service to set up the parts its modules share. For Web, ask for the navigation, sign-in state, launcher and common editor controls. Accept the foundation before assigning its modules.
3. On a service in Codex, press **Square** to assign modules. Choose owners with the D-pad and Cross. Press **Square** to review the selection, then **Cross** to start. A service with several teams needs distinct module names. Names differing only in punctuation may map to the same location and prevent independent assignment.
4. Use **Implement** on a complete service for work that crosses its modules. For two sides of one interaction, use the link. To divide a project assignment between services or a service assignment between modules, press **L3** on an eligible confirmation. Review the highlighted owners before starting them.
5. Check each outcome. Teams start independently. An unavailable owner can leave other assignments running. Return to Runs before retrying. Each team sees the accepted version at launch. If a dependency changes, ask the integrating team to check both sides again.

There are five Codex slots. A writer working on a whole service reserves its modules. A link reserves both services. Read-only assessments can run alongside writers. An independent Docker check can also run while teams work. Wait for active jobs to finish before changing the live deployment.

## Ask for evidence

Use **Research options** before deciding how a feature should work. Add a one-run question such as “Compare two ways to keep a local draft when a project version changes.” The researcher can examine the approved implementation and the design. It has no browser or shell. Open the completed research in Runs and press **Triangle** to attach it to a new implementation. Add your choice with **Square**.

Use **Audit behavior** on an approved area or **L3** on a pending proposal to get a second assessment. Ask for a concrete failure case. A useful question is “Can saving or undoing a change put private draft text in shared history?” The game shows product topics, affected teams and the reviewer's assessment. The next team receives the technical handoff privately. An agent saying a problem was addressed is a claim to check.

## Play through a proposal

Press **Triangle** in the workbench to jump to **Runs**. **Square** cycles through pending decisions. Earlier drafts remain in history. **Cross** opens an outcome. Use the D-pad for tabs and pages, **L1 / R1** for headings and the sticks to scroll.

1. On a pending proposal, press **R3** to prepare a browser trial. Confirm the replacement only when the previous trial's temporary data can be lost. Wait for the trial result and open its address in a browser. The default address is http://127.0.0.2:7818/ on Linux. The regular preview uses http://127.0.0.1:7817/ by default.
2. Use a fresh test account. Check the visible product. Try a blank project, a saved document, an interrupted edit, an undo and a reload. Use synthetic data. Server storage resets between trials. The browser may still have local drafts under the trial address.
3. If a behavior fails, open the trial result and press **Triangle**. **Square** records a short explanation. “I moved slide three to the front. After reload, the old order came back. Keep my order.” Check which team will receive the report and confirm.
4. The original team can revise its pending proposal using the report. A service-wide repair can also target a selected service with **L1 / R1** when the assignment allows it. **Cross** on a linked report returns to the exact proposal.
5. Open **Impact** before deciding. Review the affected owners, data changes, checks and packaging. **Cross** prepares approval, **Square** prepares rejection and **Circle** cancels. Confirm the decision separately. Accepting a revision retires its earlier drafts. Declining a revision preserves the prior draft.

Approval changes the working version. The live preview stays on its previous deployment. Choose **Docker → End browser trial** and confirm with **Square** to remove the temporary deployment and its data.

## Check and release

**Triangle** on a pending proposal prepares a check on a disposable copy. Use **L1 / R1** to choose the suite and **Cross** to start it. The Docker tab also offers checks on the approved working version. Available actions depend on the project. A failed result can be attached directly to a repair with **Triangle**.

| Check | Question it answers |
| --- | --- |
| Check images | Can the team package its services? |
| Test schema only | Do fresh and upgraded databases agree and pass the data checks? |
| Test API only | Do the service's own request and business rules pass their tests? |
| Test Worker only | Does the background team pass its job checks? |
| Test public workflows | Do the services work together through the public application? |
| Test browser only | Does the interactive browser suite pass? |
| Run tests | Does the complete set of configured checks pass on a clean stack? |

An individual check covers its own stage. A proposal run checks a candidate. Only a full run on the current working version establishes the complete release result. Compare **Full tests** and **Last deployment** in Docker. A deployment result describes startup at that time. **Collect diagnostics** can give a repair team evidence from a later failure.

**Build and start** publishes the working version at the preview address. If an existing database needs an upgrade, first ask the data owner for a migration and a test that reopens an existing document. Check the disposable upgrade path. Finish any active edits, then use **Upgrade and start** and confirm with **Square**. Terran rehearses on a restored copy before changing the original database. Its database backup does not cover the media volume. Check an existing project after the upgrade.

Use **Stop containers** to stop the deployment. Reserve **Discard build** for an experiment whose managed work and deployment data can be destroyed. Keep unrelated files outside the workbench. Record what failed in the trial before starting over.

See [the trial record](08-trials.md) for the decisions from the Evil Cat experiment.
