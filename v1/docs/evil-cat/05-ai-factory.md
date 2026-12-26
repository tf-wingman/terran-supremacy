# AI factory • Contracts, registries and execution

## What the factory owns

The reference splits text inference and generative media. Both normalize a public request, resolve a specific model, validate inputs, translate into a provider call and translate the result back. They differ sharply in execution. A text answer can stream tokens and finish with usage. A video job can outlive a browser and end in multiple files. A voice action can create or remove a reusable resource. A single callable returning a URL would lose the information needed for billing, recovery and UI.

Treat the factory as a set of small pure decisions around a narrow execution boundary. An operation defines what a user can ask for. A provider binding defines how to perform it. A runtime talks to a provider. A service coordinates permission, persistence, charging, retries and delivery. The UI asks for supported choices and displays public state. None of these layers needs access to the operator's development machine.

## Four catalogs with different consumers

| Catalog | Identity | Contains | Consumer |
| --- | --- | --- | --- |
| Tool and feature | Tool and interaction mode | Labels, grouping, default medium, compatible capabilities, navigation, visible settings | Shell, Studio, Motion |
| Model operations | Public model key and capability | Validated parameter shape, file roles, output type and count, request kind, potential providers | API, discovery and quote |
| Provider bindings | Provider, model key and capability | Endpoints, encoder, decoder, runtime mode, factory, optional draft policy | Dispatch, callback and completion |
| Rates | Explicit pricing key and unit | Price and calculation inputs including dimensions, duration, tokens or eligible source footage | Quote, ledger, settlement and audit |

Provide stable unique IDs independent of display names. The same model may accept text alone and also edit an existing image. Those are two operations with different required fields. A provider implementing one does not automatically support the other. An endpoint is private execution metadata. A client must never select a provider endpoint, set a price or supply the result URL.

At startup build immutable lookup maps from independently testable definitions. Reject duplicate identities before converting a list to a map. Check that every declared provider triple has exactly one binding, every binding belongs to a declared operation, a dispatch lane exists for each execution mode, and a rate exists for every enabled operation. Reject incompatible input limits, orphan active rates, unknown encoders and missing decoders. Test these checks with deliberately broken registrations. A failure should identify the conflicting keys without printing secrets.

In the observed media registry a new submission resolves the first declared provider. That is a selection policy. It does not imply that a paid request can be sent to the next provider after a timeout. Store the resolved identity on acceptance. Completion, cancellation and replay must use that choice even after the defaults change. Make a separate explicit policy for future pre-submission failover.

## Media model definitions

The reference contains independent definitions for still generation and editing, text to video, starting or ending image to video, mixed references, video editing, upscaling, dialogue, narration, sound effects, music and lifecycle actions on voice resources. Examples include several still and video families, multiple variants within a family and different audio specialists. Provider directories cover fal, BytePlus, Google, OpenAI and ElevenLabs. Presence in that tree is evidence of an integration in the inspected revision. It makes no assertion about current external availability or entitlement.

For Evil Cat, describe each operation in terms a form can render and the server can enforce.

- **Public parameters** include a typed prompt, allowed ratios, resolutions, ranges and steps, supported durations, output count and optional controls. Reject unknown keys and incompatible settings. Validate both default and explicit choices using the same rule.
- **Attachment rules** identify sources, references, frames, masks, reusable subjects, voice identities and any mutual exclusion. Resolve public IDs under the current principal. Check active state, dimensions, measured duration, byte limits, content type, owner and availability. Handle mention indices after resolution. A renamed file remains the same reference.
- **Output contract** describes media family, multiplicity, whether a result is a preview or final, and whether the request creates content or changes a resource. A terminal response for a still must not be accepted as a video. Multiple outputs need stable, ordered slots.
- **Pricing projection** selects only the inputs that change cost. Recompute dimensions and source duration from trusted facts. A quote and submission should agree for identical accepted inputs. Display the units, the estimate and whether a later finish action will cost more.
- **Discovery** exposes the safe subset in a versioned catalog. Let the UI render known roles and controls, including file limits, model family and unavailable reasons. Keep endpoint templates, credentials, internal failures and provider-native responses out of this description.

## From a binding to a result

An encoder receives validated intent and resolved references. Produce a private prepared request, with one endpoint choice, serializable arguments and a separate manifest of file uploads. Resolve short-lived download access as late as possible. Check size and checksum while transferring. Never treat arbitrary user text as a local path, command, unsigned callback or unrestricted fetch target.

An asynchronous adapter submits once, saves the external job handle and observes it until terminal. Accept authenticated provider notifications as an invitation to observe the known job. Deduplicate events, verify the matching provider and reload its current state. A blocking adapter finishes within a bounded worker and may return bytes without a remote job. Both go through a common completion path.

A decoder turns provider evidence into a structured result. Valid possibilities include an allowed remote object needing controlled ingestion, an already staged object with a receipt, inline data, binary files, a draft, a resource candidate or a classified failure. Keep native evidence private and bounded. Enforce download origins, redirects, timeouts, byte ceilings, expected media type and a successful decode. Stage the original once and persist ingestion progress. Repeated completion should continue from the receipt. Cleanup unreferenced staging objects after a safe interval.

The difference between three errors changes how money moves.

1. A definite pre-submit rejection means no provider work occurred. Fail safely or retry according to the classified problem.
2. A temporary capacity problem before dispatch can be rescheduled with backoff. Release only the current claim.
3. An ambiguous send may have started a paid job. Retain the dispatch record and reconcile with the provider. Never send again merely because the network response was lost. A confirmed failure can then release funds exactly once.

A draft stores its source request, provider, native identity, allowed finish parameters, lineage and expiration. Finishing one twice should return the existing completion or an explicit conflict. Preserve the draft when a finish fails. A voice design request returns ordered candidate identities and previews. Saving a candidate binds a resource to an owner. Import and deletion require different permissions. Synthesis references an active resource, never a guessed upstream ID.

## Text model registry and suggestions

The observed text path separates public contracts, normalized messages and attachments, exact model definitions, provider integrations and the service that runs them. OpenAI, Anthropic and Google adapters translate the same high-level request. Each model declares its public name, private provider model and endpoint, pricing key, context and output limits, accepted modalities and file types, number and size of attachments, allowed reasoning settings, streaming support and text or structured output modes.

Validate the selected model before resolving bytes. Normalize messages in their original order and preserve the distinction between instructions, user content and prior assistant messages. Only include attachments the user selected and can access. Reject an unsupported effort, a JSON shape the implementation cannot honor or a context whose measured input plus planned output exceeds the limit.

Prepare matching count and execution requests. Measure input, reserve the maximum eligible charge, then start the call. Normalize provider events to started, text changes and terminal completion or failure. Store authoritative usage alongside the result. A dropped browser stream need not discard completed work. A replay can return a stored response. Reconcile abandoned reservations. Cached input, cache writes and output may have different rates. The inspected service caps a final charge at the reservation and settles failures. Use exact decimal arithmetic.

Engage needs a before and after revision bound to the source selection. Slides needs one of a text edit, notes edit or a batch of well-formed slides. Validate the result against the requested output schema and current document version. A model supplies a proposal. Only the editor's explicit accept applies it. Neither assistant should have filesystem, shell, account management or arbitrary network tools.

## A useful local implementation

Start with a declared local provider capable of producing actual files without external keys. An original procedural renderer can make a deterministic poster from the brief, aspect, palette and seed. A second operation should transform the selected poster or render a short timed clip. Store its real bytes and an honest provenance label. This tests the factory and downstream tools. It is a renderer and does not demonstrate learned image generation. A locally hosted model can implement another registered provider if the installation can support it. Show unconfigured remote models as unavailable or omit them. Do not borrow a vendor name for a stand-in.

For text, wire a real optional model through the same registry and implement a labeled local editing aid that can run without credentials. An edit such as removing a repeated phrase has a deterministic expected result. Require the review step for both paths. Do not send a real user's private file to an outside inference service during this trial.

### Registration exercise

Add a second provider implementation to a test registry and point an existing capability at it. The HTTP handler and editor should be unchanged. Verify selection, provider-specific translation, validation, tariff, ownership, and output before and after a restart. Change the default while one job is pending. The old job must finish under its original binding. Then remove one required binding and confirm startup fails clearly. These tests distinguish a working registry from a static model dropdown.
