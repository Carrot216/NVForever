# Is a face lit by its own shape, and by its mouth as it moves?

Priority: P2
Needs: Chet in the Goodsprings General Store; Timmy Neusbaum in Tranquility Lane (Tale of Two Wastelands; without it, any child outdoors); screenshots close up, a few frames of a spoken line
Spec: #8594, #9490, [actors.md](../../spec-notes/actors.md) §4.5, [lipsync.md](../../spec-notes/lipsync.md) §5

An `.egm` and a `.tri` move a head's vertices and give no normals for the new places
[documented: actors.md §4]. Does the original turn the normals with the vertices, or light
every face with the normals of the model's own head? Ours turns them since #8594 (the
face's shape) and #9490 (while it talks) [design]; before, it kept the file's.

1. **Chet at rest** (`GSChetRef` 0x00104C79, strong shape values): stand still in front of
   him, his face filling the frame, HUD off, not in dialogue. One frame from the front and one from
   each side at about 45 degrees. Then the same three with the Pip-Boy light on. Write down
   the place, the heading, the hour and the lamps in view.
2. **An ordinary face in the same spot**, moved there, same views: what the light does
   there when the shape values are small.
3. **Timmy** (`TimmyNeusbaumRef`, 0x025094 in Fallout3.esm) in daylight, close up, the same
   heading as the report's (his face to the camera): a frame at rest, then frames 0.1 s
   apart through one spoken line, with the Pip-Boy light off and on.
4. If the console can change a face's shape at once, or a plugin can give two copies of one
   NPC different shape values: the same head with its values and with all values 0, same
   light. This is the clearest test of all.

Report: where on the face light turns to dark in each frame (brow, cheeks, beside the nose, the
fold from the nose to the mouth, the chin), whether a cheek or brow that the shape pushes out is
shaded as pushed out, and whether the shading round the mouth changes as it moves.

Compare with ours from the same places, once with `NVF_FACE_NORMALS=file` (the file's normals),
once with `=shape` and once without: which of the three has light and dark at the same places.
