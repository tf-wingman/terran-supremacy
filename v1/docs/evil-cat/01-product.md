# Evil Cat • A creative suite you can build from a controller

## The job

A small creative team needs to turn one idea into a set of usable campaign materials. A designer experiments with stills, a director sequences the useful ones into a film, a writer adapts the story for a professional feed, and a founder presents the pitch. The same person might do all four in an afternoon. A camera original must stay available while crops, captions and audio edits change. A render should survive closing the tab. The team needs to know what a generation will cost and what it produced.

This is a specification for an independent implementation. The observations come from the desktop web client, Python services and SQL at DesignCat revision 27f3f1d, plus a separate visit to the live web app on 14 December 2026. Live deployment and source can differ. Guest and read-only demo data are enough to study the flows. A visible button is evidence of intent. Only a tested data change is evidence of behavior. Never transfer source, fixtures, artwork, credentials, account data or prompt templates. Give Evil Cat its own cat mark, sample campaign, illustration and wording. Use the name **Evil Cat** throughout.

These notes are the human operator's reference. Keep them outside the build workspace. The operator chooses stations and speaks requirements in small pieces. A worker should only learn the product through the accepted brief, its assigned role, the graph, and the work produced in that project.

## Three design decisions

**Visual thesis.** A dark blue editing desk frames the work. Use a geometric sans with generous counters, a small vivid red wordmark beside an original cat symbol and restrained electric blue selection. Reserve saturated pink, orange and green for a selected creative tool, price or status. Keep the middle of the screen quiet enough to judge media.

**Content plan.** The launcher answers which tool to open. Every tool then gives the artifact the largest surface, puts navigation on the left and puts the controls that affect that artifact next to it. The header preserves project and account context. Reference panels and history can move out of the way.

**Interaction thesis.** Pick a tool, open or create a project, change the work, see feedback on that same surface, then save, reuse or export. A return trip should preserve selection, document state and real jobs. Expensive or destructive work needs an explicit action. Editing a local file needs no account.

## Desktop shell and entry points

At 1440 by 900 the reference uses a roughly 56 pixel, edge-to-edge header. The home link lives at the far left. Inside a tool, a compact selector beside the mark switches workspaces. Generation tools also have a guide link. A centered folder control and create, rename and delete actions appear where projects make sense. Theme, demo and sign-in controls live on the right. The signed-in variant makes the balance, billing, profile and sign-out reachable. A logo click returns home. Preserve deep links, browser history and keyboard focus after a panel closes.

Home is a directory. A short blue heading and one line of help sit over seven left-aligned tiles. The observed desktop grid has four columns of about 230 pixels with about 20 pixels between columns. Three tiles start the second line. Each contains a distinct illustrated glyph on a small square, a bold short name and no more than two lines of explanation. A small beta annotation belongs to Slides. Let narrower windows fold to two columns, then one. There is an understated footer with support and policy links. Never invent reachable contacts or claim links to the reference company.

The dark interface uses an almost black navy page, lighter slate panels, cool narrow rules and pale text with muted blue-gray secondary labels. At the reference size, editor controls are generally 12 to 14 pixels. Corners are softer on the containing frame than on inputs. The light variant uses warm white surfaces with stronger blue ink. Expose variables for page, worktop, panel, border, focus, primary text and subdued text. Give icon buttons labels, focus outlines and usable hit areas. A hover lift belongs to a launcher tile. Motion in an editor should explain a changed selection, processing or a drawer opening. Reduce it for users who opt out.

The header stays in view. Tools own the remainder of the viewport, with scrolling in the panel that overflows. Test a laptop at 1280 by 720 and a 1440 by 900 desktop, including an expanded history and a long project name. Allow an inspector to collapse before squeezing the editor. Home and billing can scroll as pages.

## Product map

| Tool | User's first meaningful action | Durable result | Scope |
| --- | --- | --- | --- |
| Studio | Choose a medium and model, describe it, add references | Original media, parameters and a generation record | Account and project |
| Motion | Arrange frames, shots and audio on a sequence | Ordered project and downloadable film | Account and project |
| Image Editor | Open a local photo and make reversible changes | Edited image and reopenable project | Browser first |
| Video Editor | Mark in and out points, change framing or captions | Rendered clip and edit decisions | Browser first |
| Audio Editor | Open or record audio and manipulate a waveform | WAV and edit decisions | Browser first |
| Engage | Write rich text and inspect its feed representation | Copyable post and locally restored draft | Local authoring with account assistance |
| Slides | Rearrange a short presentation, change text and present | Saved deck, notes and portable export | Local authoring with optional assistance |

A single tool catalog should carry stable identifier, label, icon, access policy, navigation order, route prefix, default route, project behavior and layout. Derive the launcher, switcher and deep-link resolution from it. In the reference these decisions span the catalog, home, route table and shell. Studio and Motion share generation controls. Motion and Engage have explicit project selection. Studio displays project context and can resolve a default automatically. The image editor has an optional account bridge. Video and audio work independently. Slides has a document toolbar instead of the global project bar. Distinguish a tool's ability to use a project from whether a project picker is visible.

## Three ways into the suite

1. **Guest.** A person sees useful workspaces immediately. They can try local editors, write a post or edit a deck. A sample sequence can explain Motion. Saving to a private library or starting a billed job explains the sign-in requirement before any data leaves. Keep the current tool and draft across the transition.
2. **Explore.** The live demo opens populated projects. Navigation, preview and filtering remain useful. Keep example data separate from private content. A read-only demo cannot create, delete, upload, spend or reserve credits. Cancel requests and clear the previous scope's cached media when leaving. A reference implementation may provide a local sandbox that can generate real local artifacts, clearly labeled separately from read-only examples.
3. **Signed in.** Restore the active project per tool. List, create, rename and reopen projects. On delete, explain the consequences for associations versus originals, require confirmation, then select a surviving project or show a real empty state. A user may have no projects. In-flight responses for the old selection must never overwrite the new one. Profile, balance, plan and agent access are account-wide.

## The benchmark story

Use a fictional night train launch as the independent sample. The operator makes a landscape poster of a copper train, then a vertical edit. They inspect cost and history, reuse the poster as a starting frame, arrange two shots, add narration and export a short film. They trim the narration locally, turn the pitch into a three-paragraph post and present three slides. Reload between steps. The assistant can propose a revision, and the user can refuse it without losing the original.

The fastest useful build proves a narrower path end to end first. A new user can enter a project, request one supported generation, see a result produced by a worker, reload, and retrieve the same output and its provenance. Add the second medium and second workspace once this works. A grid of seven names alone earns no workflow credit. A hand-authored sandbox renderer is acceptable for checking dispatch, progress and storage if labeled honestly. Treat live third-party inference, paid transactions and production credentials as separate integrations.

## Evidence to collect

- Open the launcher and every route in a clean browser. Check light and dark, deep-link refresh, usable controls and no clipped toolbar. Compare spatial structure before judging decorative detail.
- Change something meaningful in every workspace. Inspect the exported bytes, the saved row or the reloaded document. A toast alone cannot prove success.
- Try an invalid generation, a repeated request, a failed render, another user's asset, a disconnected worker and a refresh mid-job. Check credits and outputs after recovery.
- Build and test inside the project's isolated Docker stack. Keep PostgreSQL, Redis, workers and storage private. Only the loopback web entry needs a published port. Retain the accepted speech, station graph, work boundaries, run logs and checks separately so the operator can explain which decision produced a defect.
