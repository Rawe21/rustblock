---
name: rustblock-mastery
description: Create, critique, revise and export editable Minecraft Java cube weapons with Rustblock's native headless editor, MCP and renderer. Use for Blockbench items, pixel art, UVs and weapon previews.
---

# Rustblock studio workflow

Use the `rustblock` binary in `PATH` (or `./target/release/rustblock`) or launch it with `rustblock mcp` over stdio. Prefer `rustblock_edit`. Read [editor.md](editor.md) for field names. Use [weapon anatomy](../minecraft-pro-weapon-anatomy/SKILL.md) and open the local visual atlas if available.

## For every weapon

1. Write one distinctive silhouette idea, its function, and the detail that should survive at 32 pixels. Respect the requested weapon count. Save work in a fresh project.
2. Open at least two relevant visual references. Pick a specific technique from each and explain privately how it fits this design. Keep the artwork original.
3. Build from blank geometry with `part`, `cube`, `cutout_pair`, and `attach_decal`. Name the load-bearing pieces. Set `grip`. For an angled joint, place `anchor` on the contact end and use `opposite_anchor` to start the next piece. Change thickness at the joint. Give projecting edges and sockets volume, and use `cutout_pair` + `paint_mask` (`anti_jag: true`) for crisp curved edges, feathers, runes, and flames instead of blocky stair-steps. Run `fix_zfight` if angled pieces share a plane. Never trace the full weapon or stack one box per pixel row unless voxel art was explicitly requested.
4. Render silhouette, clay and an oblique view. **Open the PNGs.** Check actual negative spaces, thickness, weight and hand clearance. Make structural changes before surface polish. Compare using the same angles, size and units. Do not fit each object separately for a scale comparison.
5. Snapshot the shape. Choose a texel density by measuring reference faces. Use `unwrap` on a blank atlas, then `paint_face` or non-destructive texture layers (`layer_new`, `layer_paint`, `layer_set`, `layer_merge`) for base metal, patina, wear, and emission so you can iterate without repainting from scratch. For animated weapons, author `.mcmeta` flipbooks directly in the project with `anim_layer`, `paint_frame`, `duplicate_frame`, `timeline`, `onion_skin`, and `preview_animation`, and author discrete pose stages with `stage_new`, `stage_transform`, `stage_visibility`, and `preview_stage`. Share the reverse only where appropriate. Inspect a nearest-neighbor enlargement. Manual art may use any color count. `pack` copies sampled regions and discards unused ones. `auto_paint` replaces UVs and paint, so only invoke it deliberately.
6. Open a textured closeup, true GUI render at 16/32/64 pixels, front, edge and hand views. Check the brightest region, grip readability, pixel clusters, continuity over joins, seams, and silhouette against the references. A four-frame strip of a static item adds no information. For animation, inspect distinct frames and the loop boundary.
7. Identify a visible problem. Isolate its group with select, inspect the UUID, change geometry or texels and compare versions at identical settings. Restore the stronger version if needed. Repeat until the result holds up. Never infer beauty from a passing validator.
8. Run `validate`, `artistic_review`, and `fill_missing_display` (preserving any custom display slots). Fix invalid UVs, missing textures, unintended intersections, coplanar Z-fighting (`fix_zfight`), and illegal rotations. Export into a fresh directory. Reopen the BBMODEL and the Java JSON with `pack_root`. Check their images against the project, inspect item definitions, PNGs, metadata and transforms. Distinguish a proxy hand or software render from a game test. Deliver a clean hero view, editable file and pack. Preserve all source assets.

## Paint the surfaces in passes

After the shape review, use unwrap at the measured density. Sample the reference by eye at native size and enlarged. Identify the metal reflection, soft wear, ambient shadow, and largest quiet region. Record where the highlight ends. Pick the light direction before painting.

1. Give each material a named ramp. Choose its darkest contact, body tone, lit plane and any glint. Vary hue and spacing by material. Use shade with a shared light and different strengths by group. Use contact sparingly around raised joints. This is a first coat. Save a snapshot before local paint. On an existing painting use stamp or paint_face directly.
2. Use paint_face with asymmetric clusters, including transitions over the cap and the visible side. Reserve a light peak for a short part of the edge. Use stamp to carry a reflection across two tilted faces without restarting it at the join. Use relative + and - strokes for broken glints or contact shade. Verify every important stamp hit the intended surfaces. Keep the reverse readable.
3. Inspect mode values at the exact comparison scale, then textured, turned and 32 px GUI. If the socket disappears into the blade, change their value ranges or silhouette. If the handle looks attached afterward, connect the ferrule to the wood with a cast shadow and echo its material at the butt. Check the amber eye or rune with emission off. Open the atlas at nearest-neighbor enlargement and fix tangencies and leftover stripes. Repeat on the weakest area.
4. Recheck the unlit base. If the light only works with renderer shading, paint that change of plane. Do not use noise, automatic bevels or scattered white pixels as a substitute for deciding which surface reflects the light.

Example for an already unwrapped group. Adjust the world coordinates to the selected faces.

```json
[{"op":"ramp","name":"iron","colors":["171923","293142","445968","87a7ab","edf4d9"]},{"op":"shade","select":"@blade","ramp":"iron","tone":2,"strength":1,"contact":0.32},{"op":"stamp","select":"@blade","ramp":"iron","origin":[1.5,16],"density":2,"sides":["west"],"rows":["  +4"," +3 ","-   "]},{"op":"render","mode":"values","path":"values.png"}]
```

## Review before delivery

Call review with two comparable models and a PNG path at blockout and after painting. Open the PNGs. For a clay comparison inspect both silhouettes and edges. The bounds include transparent effect planes. Read actual UV size against surface area, independent of canvas size. Inspect the handle in isolation. Verify that profile, contact points and grain carry its design without repeated decorative rings. If slice count is high, if the model dwarfs its peers or if every surface is busy, revise the geometry or simplify the paint. Preserve intentional exceptions and describe the visual reason. Review is advice, never a quality certificate.

```json
[{"op":"new","id":"joint","size":32},{"op":"part","name":"elbow","pivot":[8,5,8],"anchor":[0.5,0,0.5],"size":[1,3,1],"angle":22.5},{"op":"review","mode":"clay","path":"joint.png","units":8},{"op":"unwrap","density":2},{"op":"paint_face","select":"elbow","side":"west","palette":{"a":"543947","b":"936451"},"rows":["aa","ba","ba","ab","ab","aa"]}]
```

## Working example

Use one JSON array per transaction. Existing project paths reopen automatically. The MCP argument object has project and ops. CLI accepts the same ops as inline JSON, @file or stdin. Use absolute paths across clients.

```json
{"project":"study.rb","ops":[{"op":"new","id":"study","size":64},{"op":"cube","name":"socket","group":"head","from":[7,5,6],"to":[9,10,10]},{"op":"snapshot","name":"blockout"},{"op":"render","mode":"clay","angles":[65,15,0],"path":"mass.png"}]}
```

```sh
rustblock edit study.rb '[{"op":"move","select":"socket","by":[0,1,0]},{"op":"render","select":"@head","mode":"clay","path":"detail.png"}]'
rustblock edit study.rb '{"op":"undo"}'
```

## Optional procedural starting point

Use a primitive for a shape you really want. Save this as study.toml and open it into a new editor project, or use rustblock build for legacy staged animation. Keep the recipe for its staged poses. The direct editor works on individual cube poses.

```toml
id = "handle_study"
namespace = "studio"
archetype = "axe"
[[parts]]
kind = "shaft"
name = "ash"
group = "handle"
material = "ash_wood"
from_y = -2.0
to_y = 12.0
width = 1.5
depth = 1.5
wrap_stripes = 0
```
