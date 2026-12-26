# Local editing, writing and presentation

## A common contract for files

The observed entry screens for the three file editors have a compact central icon tile, a heading, one sentence, a primary file button, a secondary project button, supported types and a local privacy reminder. Audio adds microphone capture. The working view replaces that block with an editor. It keeps the global switcher. The roughly 320 pixel left panel holds editing decisions and scrolls on its own. The broad black or navy stage is for the artifact.

Opening a local file must work in an anonymous browser. Keep file bytes in the tab or explicitly chosen local storage. Keep the immutable source separate from the ordered edit decisions. A project describes its kind, schema version, source fingerprint, source properties and validated state. A small source may travel embedded. A large file can be relinked. Check identity before applying old edits to a replacement. Give the independent project formats new extensions.

The reference shares validation and file helpers, has an IndexedDB document store with quota checks, and handles editing, relinking and export separately in the three tools. In Evil Cat show dirty, saved, restored and unable-to-save states. Check the bounds of arrays, sizes, nested input, MIME and all time or coordinate values before replacing a good document. Reject a project for the wrong editor. A corrupted file or a canceled picker must leave the current work recoverable.

No permission dialog belongs on the launcher. Ask for the microphone only from a record action. Stop all tracks on completion, cancellation or navigation. Use a loopback or secure origin. During inspection, a remote plain HTTP page lacked a UUID function and failed image import. The same live frontend rendered all three local workspaces through a loopback connection. Report capability failures and provide file import even when recording is unavailable.

## Image

The reference puts an RGB histogram and four quick looks over a layer list. The original stays locked. A text overlay has corner placement, color, size and opacity. Adjustment panels cover color, light, detail and finishing. The stage centers the fitted photo. A floating bottom strip groups history, transform, crop, comparison, reset, zoom, saving, closing and export. Preserve a way to see the unmodified original while experimenting.

For Evil Cat, maintain one transform from source to crop to output and a separate transform for viewport zoom. A drag on a scaled preview must map back to the same source rectangle at full resolution. Store each completed gesture as one undo step. Start with rotation and flip, crop ratios, exposure, contrast, saturation, text, undo and redo. Expand to temperature, highlights, shadows, sharpening, blur, grain and vignette. The source uses shader stages for display and a worker for export. A smaller first implementation can share a canvas renderer across preview and export. Match their color and text geometry.

Read common still formats including JPEG, PNG, WebP and browser-supported AVIF. Offer PNG and lossy formats only where a real encoder is available. Respect transparency or offer a background for opaque export. Keep the source unchanged on disk. Test with asymmetric color bars, a rotated crop and a caption near a corner. Decode the downloaded file and compare dimensions and a changed region.

## Video

The uploaded movie occupies a broad stage above transport controls with a seek bar and time readout. A sequence list on the left shows selected clip, duration, split, duplicate, reorder and delete actions. A two-ended trim control acts on the selection. Captions begin at a playhead. Framing includes original, square, landscape and portrait. Rotation, mirrors, color, text watermark, placement, remove-audio, speed, frame rate, output size and quality are separate decisions.

Represent a cut as a half-open range of source time. Splitting and duplicating reuse source data. Map the edited timeline back to those ranges at playback speed. State whether captions travel with a clip or remain at absolute sequence times. Test a boundary exactly at a split, including a reordered clip. Avoid a black frame between consecutive slices.

The local editor targets browser-supported WebM capture and verifies the finished file. Keep server-side Motion export separate. Probe actual codec and audio capture support. A user who asks to retain sound must get sound or a clear explanation before saving. Give them the choice to proceed silently. Show rendering progress, cancellation and recovery. Compare expected and decoded duration, representative frames and audio tracks. The three-second synthetic test clip includes distinct motion and an audible tone for this purpose.

## Audio

The broad stage shows file identity, rate, channel count, amplitude envelope, playhead and a time range with handles. The left side combines clip sequencing and markers with gain, fades, pan, tone, dynamics, normalization, reverse, channel conversion and export settings. The reference supports microphone recording, opening existing files, silence trimming and a worker that produces PCM WAV.

Decode once. Build min and max sample envelopes at the display width so a single transient survives downsampling. Keep editing precise at sample boundaries. Derive the displayed time and transport from the same selection. Trim and reorder before applying effects. Define a repeatable render order, guard against clipping, and make fade lengths meaningful even for short clips. Reconcile a changed sample rate, selected channel count and the WAV header. Offer 16-bit first, then 24-bit if verified. Test a known tone with silence on both ends, a gain change, two markers, a reversed slice and a one-second export. Check frame count, sample values and channel metadata.

## Engage

The writing tool has a slim formatting ribbon, a collapsible feed preview at the left, a plain high-contrast central writing area and an assistant column at the right. The preview can switch desktop or phone and dark or light independently of the application. The mock social card shows the author, elapsed time, post, optional media and a visual reaction footer. It simulates the reading experience. Never publish or imply that preview interactions went to a social network.

Use a structured rich document so selections survive formatting. The reference uses TipTap. Support undo, redo, emphasis, lists, links, clear formatting, symbols and a visible 3,000 character counter. Preview the actual plain or styled text that will be copied, including truncation and an expand action. Unicode styling affects accessibility and search. Provide plain copy as an alternative. Only allow the supported image or video block at the end. Explain that copying text does not post media. Do not silently upload the attachment.

Persist drafts by project, with a short debounce and a final flush before switching. Restore selection of model and effort, preview preferences and panel state. A session with no account still needs useful authoring. The assistant should offer context, history, quick edits and an explicit prompt. Scope a suggestion to a selected span or the entire post. Save the original excerpt and document version, display the proposed change, and allow accept, reject or ask again. If the user typed in the target while the answer was running, resolve the conflict visibly. Keep applying a suggestion undoable.

## Slides

The reference starts a local narrative deck. A first toolbar carries the deck name, save state, export and presentation actions. A second row has editing commands for text, shapes, images, alignment, duplication and removal. Numbered thumbnails down the left frame the central 16 by 9 slide. Speaker notes sit below. A right inspector switches between design controls and assistant. The active selection determines whether the inspector describes the slide or an object. Give the independent starter deck its own visual narrative.

Model pages as ordered stable IDs with title, background, notes and ordered text, shape or image objects. Use a consistent design coordinate system, such as 1280 by 720, independent of the current viewport. Clamp positions and sizes, scale pointer deltas and ensure duplicate objects receive new IDs. Track undo and redo over document snapshots. Reorder or delete a page without losing the active selection. Warn on failed local autosave and offer a portable JSON export. Presentation mode needs previous, next and escape, a clean canvas, and reliable return to editing.

The source separates assistant settings, local proposals, integrated model calls and application of validated suggestions. Expose only the needed deck outline, selected text, active slide and recent history to a remote assistant with the user's knowledge. A response may propose text, notes or new pages. Validate the proposed objects, retain target IDs and compare the prior text or notes before insertion. Show the proposed result and an explicit acceptance action. A malformed result should be dismissible without touching the deck.

## Checks shared by all five tools

- Work in a clean profile and monitor requests. Verify local inputs stay local and that file object URLs and microphone tracks are released.
- Cancel an open, open a malformed project, try undo after reset, then export twice. Verify the current document stays usable.
- Change projects or return after refresh. Check local scope, real save status, a long filename and visible error recovery. Refuse an assistant change and ensure the document is byte-for-byte unchanged.
- Compare at desktop and compact sizes. A label that fits in the empty state may disappear when a long name, a running export or a selected range arrives.
