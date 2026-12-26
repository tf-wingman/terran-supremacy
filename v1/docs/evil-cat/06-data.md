# Data model, accounting and recovery

## What must survive

A person can sign in more than one way. They own projects, files, generated resources and a wallet. A project groups creative decisions. A request records an accepted attempt. Content describes the creative item in a library. A file identifies immutable bytes. Those five concepts have different deletion, reuse and recovery rules.

DesignCat's canonical PostgreSQL schema, versioned migration snapshots, Python models and service transactions informed this design. The following is a semantic map for a fresh implementation. Keep the architecture understandable without pushing individual fields or HTTP routes onto the space diagram.

## Domain map

| Concern | Facts and relationships in the reference | Independent implementation rule |
| --- | --- | --- |
| Identity and profile | A person has a display identity, avatar and time zone. The account has status and sign-in history. Password and federated logins attach separately. Refresh, reset and verification records have their own expiry and use state. | Keep public identity separate from credential material. Hash stored tokens. Revoke a session without deleting a person. Separate failed sign-in audit from ordinary changes. |
| Access for external tools | Client metadata, consent grant, requested scope, state, redirect, resource, challenge and expiring credentials belong together. | A credential identifies an owner and scope. Revocation and expiry must be enforced per action. A read grant cannot create a project, spend or mutate media. |
| Projects | Tools have stages. A project belongs to a user and a tool, can be the active default and tracks its last open time. Stage membership associates content and order. Kits can appear in more than one project. | Enforce at most one live default per owner and tool. Select and refresh within the current principal. Do not infer ownership from the existence of a membership. |
| Creative inventory | An item has source, kind, category, owner, optional description, name, file link, accepted payload and optional draft ancestor. Kits group members and may choose a cover. | Separate type from origin. A video can be an upload, generated take or export. A user edits a caption without changing bytes. Removing a collection membership must not remove the original. |
| File storage | A file has owner, request, bucket and object identity, original filename, type, size, checksum, lifecycle and media properties. Processing has its own state, token, lease, retry, revision and error. | Keep bytes in private object storage or an isolated volume. Use generated object keys. Track download readiness separately from waveform, poster and playback readiness. |
| Voice | Provider identity and availability belong to a voice. User access and ownership belong on a relationship. Ordered request candidates retain the preview and link to the saved resource. | Treat auditioning, saving and speaking as three different commands. Expired candidates must never become a usable voice by ID alone. |
| Generation | Provider, operation, model, scope, key, intent digest, upstream ID, status, original request, result, error reason and resource or draft target are retained. | Keep public intent, execution evidence and safe presentation distinct. Make a retry distinguishable from a second intentional take. |
| Motion | Project settings hold frame and audio intent. Shots carry ordered plans, boundaries, picked media and mute choice. Audio segments attach content to a time, lane, volume and mute state. | Store timeline time in declared units. Reorder atomically. An export freezes the versions used. A change in a referenced take invalidates the old render fingerprint. |
| Credit accounting | Wallet balances distinguish periodic grants and bought credits. Each ledger entry carries deltas, balances after posting and an originating operation. | Use exact quantities. Audit by summing a ledger independently of current balance. Service retries cannot mint or destroy credits. |
| Payments | Customer, plan, subscription, charge or invoice, individual credit purchase, webhook, refund and dispute have independent external identities. | Real settlement belongs behind a configured payment adapter. No checkout is necessary for the local exercise. Label demo credit units and never represent them as real money. |

## Storage standards for Evil Cat

Use one PostgreSQL 18 database for the product with domain schemas. Keep singular snake-case names and descriptive relationship columns. New domain records use native UUIDv7 defaults. Keep external IDs distinct and unique in their own source. Time instants use time zones. Mutable entities record creation and update. Soft-deletable ones record deletion as well. Use active-row uniqueness where historical objects may legitimately share a name. Stable small lookup keys have fixed seeded codes. Check the shape of variable JSON and use typed columns for relations, money, ownership, state and clocks.

The canonical DDL belongs at `backend/db/evilcat.sql`. The initial migration gets its own frozen copy. Preserve released history and advance it with ordered migrations. A test needs two empty databases in containers. Install one from current DDL and migrate the other from the initial revision. Compare application objects, defaults, constraints, indexes and lookup seeds after normalizing irrelevant dump differences. Keep test databases separate from the running project. Never run migrations against a host server.

Choose indexes to serve a page of a user's creations, the latest projects for a tool, a project's ordered shots, active upload processing, claimable work and abandoned leases. Unique constraints should cover request identity within its actor and operation, provider handle within its provider, file location within its store and settlement within its originating operation. Use foreign keys to express what may be retired, cascaded or retained for audit.

## Example transaction trace

1. Resolve the authenticated actor. Check project access, selected operation, account state, attachment readiness and estimated cost. Normalize defaults. Compute a digest of the accepted public command and require a client operation key.
2. In a transaction, look up that key in its actor and command scope. A matching retry returns the saved receipt. Reject a changed command with the same key. Prevent racing inserts with a unique constraint and handle the loser by rereading the winner.
3. Lock the relevant wallet before committing the debit or reservation. Write the accepted request, snapshot, pending output identities, any placement decision and durable queue entry together. Refuse insufficient funds without partial rows. Do not hold locks during provider calls.
4. After commit, publish the job ID. A worker claims an eligible row for a bounded period. Its token guards completion. A stale worker that lost the claim cannot publish a new result. Save an external handle or inline result before attempting expensive file processing. Persist recovery facts for potentially ambiguous provider sends.
5. Write a validated original under a generated key. Verify actual type, checksum and byte count. Commit file metadata, ready content, terminal job state and settlement once. Publish events after commit. Start independent work on derivatives. Reconcile unused staging objects for crashes between storage and the database.
6. For a confirmed failure or an eligible cancellation, reclaim pending slots and post a compensating ledger entry once. Preserve the request and reason. A duplicate callback, late completion or late cancellation must leave a single terminal outcome. The client may retry with a new key after showing what happened.

## Charges and practical edge cases

The reference debits media usage on accepted work and has refund paths for dispatch failure, completion failure and cancellation. Text responses reserve predicted usage and settle based on final usage. A wallet contains separate subscription and purchased balances. Purchased batches expire and consumption can be attributed to individual lots. A simple local trial can start with one grant and one ledger. Demonstrate that a duplicate request and a failed generation preserve the correct net balance. Add separate expiring balances before simulating subscription behavior.

The inspected schema bounds a shot plan to one through six direction entries, an audio track index to zero through four and volume to zero through one. These are product decisions. Pick supported limits for the new implementation and enforce them at the database and editor. If the UI only offers one music lane, it should never silently drop a second lane supplied by an API client.

Preserve a distinction between edited content, immutable input parameters and historical projections. If a board image changes its display name, the accepted prompt still identifies the original file. If access changes later, check current authorization before revealing the asset again. An external provider ID or an opaque UUID is never sufficient authorization.

## Recovery drills

| Injected event | Required observation |
| --- | --- |
| Network response lost after acceptance | Same operation key yields one job and at most one effective charge |
| Redis notification lost or Redis restarted | A queued job is rediscovered and a refreshed page converges |
| Worker gone mid-render | Another worker can recover an expired local claim without accepting a stale result |
| Corrupt file or failed decode | No broken original presented as ready, a safe error, settlement and a retry path |
| Two users reference the same identifier | Private metadata and bytes remain inaccessible to the other user |
| A completed image has no thumbnail yet | Original can be retrieved, the derivative can retry, an older event cannot undo progress |
| Account switches during an open stream | Old events and cached results no longer populate the new view |
| Containers removed and recreated without discard | Jobs, users, file checksums, project order and balances survive |
