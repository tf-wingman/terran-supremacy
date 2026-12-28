# Emma’s expressions

The built-in image generation tool edited the fictional captain in `../emma.jpg`. Each edit used this shared instruction followed by one request below.

> Edit just the requested facial feature of the supplied image. This square portrait is a frame of an animated fictional adult spaceship captain named Emma. Keep all pixels outside that feature location unchanged. Retain exactly the same head size, face shape, camera position and direction, crop, head placement, mic, skin freckles, original light, uniform and every element of the background. Do not recenter, change her mood, shift the frame or add any text. Return one square portrait.

## half

> Both eyes are halfway closed in the middle of a blink. Lower the upper eyelids so that the eyes are still open with a thin horizontal slit of brown irises visible underneath the upper lashes. A sleepy gaze straight at the viewer, upper lashes run through the center of both pupils. Do not change the eyebrows or the mouth. Keep lower eyelids perfectly relaxed. Avoid squinting.

## blink

> For a natural blink, close both eyelids all the way, relaxed with her upper lashes resting gently along the lower eyelids. Avoid squinting. Do not change anything except her two eyelids.

## ee

> Only change the lips. Her lips are now slightly parted during a very quiet conversational long E sound ("ee"). A slender strip of upper front teeth is visible between her lips. Preserve the position of the corners of her mouth, keep the upper lip in place and move the lower lip down just slightly. Same gentle confident expression. No big grin.

## oh

> Only change the lips. She is enunciating an "oh" vowel in ordinary conversation. Her lips are softly rounded and slightly protruded, narrowed corners, small rounded open mouth, darker inside, no visible teeth. Keep her same gentle confident expression. Avoid a kiss face, shout, grin or expression of surprise.

## ah

> Only change the lips. Her mouth now opens to a medium natural conversational "ah" vowel in the middle of speaking. The top front teeth and darker interior of the mouth can be seen, lower lip slightly lowered, relaxed. Mouth opening between the lips about one third the width of the mouth. Keep her same gentle confident expression and the upper lip centered in its original position. Avoid a smile, grimace, scream or surprised look.

## Sprite coordinates

After resizing each output to the portrait’s 576 × 576 pixels, we packed the feature regions into `atlas.png`. The top row holds two 192 × 48 eye sprites from (196, 184). The bottom row holds three 120 × 76 mouth sprites from (232, 280). The rest of the portrait stays fixed, including Emma’s headset.
