# Codebase map and target architecture

## What the desktop reference actually runs

| Layer | Evidence in the code | Responsibility |
| --- | --- | --- |
| Web build | Frontend manifest, Vite configuration, client and server entries | React 18, TypeScript, Vite 7, React Router 7, code splitting and selected prerendered pages under an app base |
| Design system | Theme, shared token files, shell, local and studio styles | Material UI 7, Emotion, CSS variables, Sora typography, dark and light, tool-specific states |
| Interaction | Tool directories, editor engine, local suite | Drag ordering, TipTap documents, canvas and shader stages, workers, browser media and project validation |
| Browser transport | Services and context providers | Versioned JSON HTTP, credentialed account requests, separate read-only demo access, upload tickets, server events and refresh coordination |
| Web API | Python application and version-one routers | FastAPI on Uvicorn, Pydantic contracts, dependencies for authentication and a database session, MCP session lifecycle |
| Persistence | Database SQL, migrations, model modules, SQL connector | PostgreSQL, SQLModel and psycopg, ordered Alembic revisions, domain schemas, durable accepted requests |
| Inference | AI factory, model definitions, provider registries, pricing and request services | Text and media contracts, dispatch, capabilities, accounting, normalized results, stored evidence |
| Work in the background | Dispatch, completion and general queue worker entry points | SQS delivery and visibility, blocking versus asynchronous execution, completion, reconciliation and storage events |
| Files and fan-out | Storage, media and events services, connectors | S3 objects, CloudFront delivery, FFmpeg analysis and rendition, Redis publication, authenticated server-sent events |
| Account integrations | Authentication, account access, payment and billing services | Password or federated access, refresh lifecycle, scoped delegated clients, subscription and credit accounting, Stripe events |
| Tests | Python tests, desktop browser tests and contract suites | Persistence races, model constraints, webhooks, provider failures, media, access boundaries, editor behavior and browser navigation |

## Web client boundaries

The client entry chooses the application base and a browser router. The shell owns navigation. Theme and auth providers wrap the application. Demo access is a separate state. Cancellation and character generation outlive an individual tool so leaving a page need not kill the work. Lazy routes prevent paying for a video editor or slide deck while opening a still image. A project provider scopes work to the active tool. The launch directory and the operational editor have very different scrolling behavior.

The useful split is between *document edits* and *remote operations*. Dragging a slider or editing a prompt is local and immediate. A committed edit can be debounced or batched. Generation, deletion and file upload have distinct command identities and visible progress. Keep a single event stream per active identity, coalesce overlapping reads, and key request caches by principal and project. Clear them on logout or scope changes. Do not let a later response for an earlier edit overwrite the user's current choice.

The source has separate helpers for authentication, billing, content, kits, voice, motion, uploads, history, stream reconnection and preview reconciliation. A file might be available while the waveform or playback proxy is still being prepared. Read a versioned snapshot, accept newer events, and fetch again after a gap. An event is a reason to refresh. The durable state also has to work on first load and through a missed event. The offline editors can share reusable file and undo infrastructure while keeping their own state shapes.

## Service boundaries in the reference

The web process validates pricing against installed models during startup, initializes cloud queue and object connectors, reconciles the payment catalog, starts media and LLM streaming resources and runs the agent session manager. Shutdown drains those resources. Keep a startup failure actionable. A misconfigured provider must not silently turn into a billed, unfulfillable generation.

HTTP handlers are grouped by resource. Authentication includes profile and access state. Project, kit and content handlers distinguish organization from physical files. Generation covers submit, request status, cancellation and paginated Studio history. Voice resources and library actions have their own lifetimes. Text responses can stream. Engage adapts writing interactions. Motion coordinates project state and Finalize creates a film. Discovery, public demo, media access, provider callbacks, pricing, payment and delegated agents have different access policies.

The application services own transactions and decisions. Connectors know about a queue, object storage, a database, key delivery, email and publication. Model code knows accepted inputs. An adapter knows a provider. Code for the user-facing service should not parse a vendor's webhook and reimplement billing in the handler. A typed failure gives the client a safe explanation and the operator an internal cause.

Three kinds of work make the asynchronous paths easier to follow.

1. **Accept and dispatch.** An API request is validated, priced and persisted. It has a stable identity before enqueue. A dispatch worker loads by ID and claims it. Slow blocking calls get their own capacity so a long render cannot starve quick submissions. Store the chosen provider and upstream handle before moving on.
2. **Observe and complete.** An authenticated callback or a reconciler wakes completion. The worker confirms authoritative provider state, acquires an expiring claim, stages results, records which files were ingested and commits completion or failure. A blocking result can follow the same completion path using a staged manifest. Retry from recorded facts.
3. **Prepare for playback.** Original availability and rendition state differ. A bounded job pool probes files, creates thumbnails, sprites, waveform peaks or a proxy, publishes metadata and retries recoverable failures. Another worker also reconciles abandoned uploads and text operations. Publish only after the associated change is durable.

In the reference, Redis carries notifications. SQS transports jobs. This matters for the independent design. A disconnected Redis subscriber misses a message. Plan a recovery path if collapsing infrastructure for a single-machine trial.

## Target for a new Evil Cat workspace

Use Docker for builds, type checking, tests, web delivery, background work, PostgreSQL and Redis. Make the smallest standalone station a running software service. A feature panel or table is a module inside its owner. Share a backend image between the HTTP and worker processes if that reduces build time. Draw a real link for every runtime dependency that the operator needs to understand.

| Station | Modules | Dependencies | Proof of life |
| --- | --- | --- | --- |
| Web | Shell, generation, timeline, library, local editors, writing and decks | API over same-origin proxy | Reload a deep link and receive the SPA, then read the API through that origin |
| API | Sessions, projects, registry, quotes, request acceptance, account, assets, events | PostgreSQL, Redis, private file storage | Authenticate, create, reject an invalid command, return authoritative state |
| Worker | Claim, dispatch, render, encode, index, notify, recover | PostgreSQL, Redis, same private storage | Complete an actual job after a restart and prove only one output |
| PostgreSQL | Schema, ledgers, manifests, ordered migrations | Private data volume | Recreate the containers and read the same project and job |
| Redis | Work notifications, event fan-out and bounded ephemeral data | Private service network | Demonstrate a wake-up and a missed-event recovery |

An initial worker can be a separately started process running the backend's worker module. For the smallest offline installation, keep file bytes on a Docker-managed volume shared only by API and worker. Give the file interface object semantics, so replacing the implementation with an object service later does not change project and content IDs. Keep PostgreSQL as the recovery source. Write a durable work row and accepted request together, wake via Redis, claim rows with a transaction and scan periodically for queued or expired claims. An alternative durable stream still needs idempotent consumers. Never require a hosted queue, email service or payment key simply to open the app.

Only publish the web entry on loopback. Use service DNS names within the private project network, distinct volume names and generated per-project credentials. Keep credentials out of the client bundle, model context and logs. Do not mount the Docker socket into project services. The controller should own start, stop, test and reset. Stopping preserves documents. A separately confirmed discard is for a failed trial only.

## Integration order

Start with a stable contract for identity, errors, sessions, project IDs, model discovery, quote, submit, status, library and media URLs. Specify units, allowed transitions and idempotency. The web station can build views against that contract while the data station prepares invariants and the API station implements them. The worker must know what to claim and where a successful artifact goes. Connect all stations before growing the tool list.

The browser, API and worker must agree on how to identify a take, an asset and a file. Exercise one successful path and one deliberate failure across the stack. Follow with real user workflows. Run the smallest local deployment first and record which production dependencies have been replaced for the experiment. Avoid representing a substitute as a functioning vendor service.
