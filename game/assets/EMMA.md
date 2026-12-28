# Captain Emma

The built-in OpenAI image generation tool extracted the fictional captain
from `emma.jpg` and extended the shoulder armor. The generated transparent
cutout was resampled from 1254 × 1254 to a 576 × 576 RGBA texture,
`emma-floating.png`, to match the game’s portrait resolution.

The center of each eye is near (244, 211) and (341, 210). Her lips meet near
(296, 312). To align the original portrait and [expressions](expression/README.md)
with the cutout, use a width of 559 pixels, a height of 545 pixels and a
top-left offset of (11, 18.5). These values come from matching the luminance
patterns around the eyes and lips in each portrait.

## Generation prompt

```text
Use case: identity-preserve
Asset type: single transparent PNG character cutout for a sci-fi game.
Input image 1 is the edit target. This is Captain Emma, a fictional adult spaceship officer. Extract her exactly and extend the cropped edges of the portrait onto a transparent square canvas. Keep her universally recognizable by keeping the existing portrait pixels unchanged on her face, focused eyes, soft closed-lip expression, asymmetric short brown bob, natural freckles, blue earpiece and slim microphone, dark navy high collar with gold rank bars, shoulder armor with gold trim, and teal accent strips. Preserve exactly the centered straight-on camera angle, eye contact and the original warm left / cyan right rim lighting.
Outpaint only missing parts of the top of her hair, the outer shoulders and a small amount of the uniform below the collar, down to mid-chest. Tight centered head-and-shoulders bust. She should occupy almost all the square with a fine transparent margin around the entire hair and the full width of the upper shoulders, lower torso cropped at bottom. Keep her face large. Keep every detail sharp, crisp and filmic as in the reference.
Remove the background completely, including the bridge. Real transparent alpha. Only the captain. No frame, holographic effects, atmospheric glow, floating particles, cast shadow, oval, text, captions, extra insignia, watermark or other objects.
```
