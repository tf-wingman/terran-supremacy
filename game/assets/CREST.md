# Fleet insignia

The built-in OpenAI image generation tool created `crest.png` for Terran
Supremacy. Its silhouette follows the original drawing in `game/src/art.rs`,
with three stepped blades on each wing and a silver central spear.

The 1430 × 1100 transparent render received a 16-pixel transparent margin
before downsampling and centering on a 640 × 640 RGBA canvas. The visible
insignia spans 626 × 482 pixels. For a 75-pixel display, filtering the
texture down to 150 × 150 before upload preserves the fine metallic edges.

## Generation prompt

```text
Use case: stylized-concept. Create one original, premium 3D-rendered command insignia for a starship navy in a hard science-fiction strategy game. This is a single emblem isolated on a genuine transparent RGBA background. Designed to read immediately at 75 pixels. Dead straight-on orthographic view, horizontally centered, absolutely symmetrical silhouette. Broad angular wings of machined metal spread up and out either side of one tall, slim, vertical polished silver spearhead. Its distinctive two-ended, beveled central blade rises above the wing tips and tapers down between the wings to a sharp keel. Set a small luminous ice-blue cyan crystal into a graphite recess in its center. Exactly THREE large faceted, layered, swept-back airfoil blades per wing. The outermost blade on each side is longest, the next shorter, the last short and close to the center, like stepped flight chevrons. Broad burnished sun-gold and rich marigold upper leading facets catch a bright studio key light from upper left. Contrasting dark gunmetal silver undersides, a crisp white steel edge light, restrained precision-machined bevels. Cutouts of clear air separate the bold gold wing blades, so they read distinctly even from a distance. Heroic and utilitarian with substantial depth, deliberate large surfaces and a bespoke angular profile. Width about 1.3 times height, filling almost the entire square canvas side to side with a narrow clear margin all around. Keep every point and tip visible. No shield, plaque, disk, wreath, crown, eagle, organic feathers, bird head, star, flags, lettering, typography, numbers, badges behind, surrounding border, weapons crossed, filigree or tiny clutter. No existing franchise or real-world military insignia. No environment, stars, background shadow, atmospheric glow, floor, pedestal, lens flare, watermark or text. Only the single free-standing metal wing insignia with genuine transparent gaps and background.
```
