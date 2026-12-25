---
name: minecraft-pro-weapon-anatomy
description: Art direction for original Minecraft weapons. Study reference silhouettes, scale, edge construction, material values, purposeful ornament and pixel-art readability before and during Rustblock editing.
---

# Designing a weapon you can recognize

Open your local visual atlas (`references/Atlas.png`, generated locally with `tools/references.py` and `tools/atlas.py` from reference packs you own). Each entry shows a face view, a turned view and a texture sample. Views here fit their cells. For scale comparisons re-render the sources with a fixed units value. Keep any third-party reference library local. Learn from construction, never trace a design or transfer its textures.

If you built a local `references/library.sqlite` index with `tools/references.py`, search it with SQLite, e.g. `SELECT path,stats FROM assets WHERE kind='java' AND path LIKE '%axe.json'`. Paths use `!` between archives. Several plugin versions may contain the same item. Spans describe local bounds before element rotation, planes have zero thickness, embedded images appear beneath their BBMODEL. Use the images to interpret the counts.

## Eight passes

1. Choose a verb and visual identity. A blade that hooks, a maul that splits stone and a staff that blooms need different outlines. Draw the contour in words before choosing colors.
2. Study one reference for function and another for an unrelated material or rhythm. Look for the largest uninterrupted shape, the deepest gap and the one small detail that earns its contrast.
3. Build the physical load path from hand to impact. Vary thickness around the socket, bevel or binding. Leave room to grip. A shaft can be broad and quiet. A guard, jewel, cage, glow or symmetry is optional.
4. Open a silhouette render at thumbnail size and a turned clay view. Cover the ornament. Can you tell which edge strikes? Does the end feel heavy enough? Watch for tangencies and gaps that close from a slight angle. Fix them now.
5. Paint groups of pixels to describe surfaces. Choose shadow colors in relation to the adjacent material. Reserve the lightest edge for a change of plane. Break highlights at seams. Use a dark contact shadow under overlapping plates. Check both UV directions. Test emission with the rest of the painting hidden.
6. Open the full render, GUI and hand previews. Compare with the references at the same camera angle and scale. Judge silhouette, hierarchy, shading, intentional pixel clusters, integrated ornament, consistent identity and inventory recognition independently.
7. Change the weakest detail and compare again. Try subtracting an accent before adding another. Preserve a snapshot. Avoid polishing a shape that still fails at small scale.
8. Verify Java bounds, pivots, face rotation, texture links and display transforms with Rustblock. Reopen the exported item and inspect its actual render. Use [Rustblock mastery](../rustblock-mastery/SKILL.md) for commands.

## Detecting a painted slab

Look at the weapon edge-on and at a shallow oblique angle under clay lighting. Where would the blade seat in the socket? Which lip projects beyond the wood? If all forms have a uniform edge or the contour marches in little equal steps, reconstruct the major arcs with a few broad, pivoted faces. Check the form again without texture. Separate a real bevel or overlap from a graphic marking. Keep detail planes thin and local. Never use a full sprite extrusion as the default.

Use actual model units and inspect a fixed-scale comparison. In the Gargoyle and Amethyst axe studies a 64px atlas often spans just two texels per unit on structural parts. Read each UV island. A large atlas alone tells you little. The 144-piece first Vesperwing was oversized and fragmented. Do not turn the other axes' element counts into quotas.

Choose one primary gesture and one visual accent. For a bird motif let the beak double as the poll or the brow form the socket lip. Try covering the insignia, extra gem or binding. If the identity survives, leave that surface quiet. Describe a grip with its change in section, a small bend where it fits the wrist, edge wear or a transition in material. Avoid mechanical striping unless it explains construction. At icon scale check the cutting edge and the empty space beside the haft before the eye or rune.

## Material studies and restraint

Before blocking out, decide which end does the work. Sketch its gesture and counterweight as different shapes. On a bearded axe the long heel can hang below a short poll. Inspect the space between edge and socket. Evenly spaced ribs and identical arcs are only appropriate when the story calls for machined repetition. A straight well-seated shaft is often the strongest answer. Only introduce a bend for a specific grip or force line.

Study the reference at native scale. On Gargoyle Axe, muted edge interruptions, a dark underside and a distinct greenish fitting keep stone separate from the grip. Amethyst Axe has broad facets interrupted by a few high-value steps. The earlier Vesperwing met the same density and still looked flat. Matching counts cannot teach light.

- Steel reflects surroundings. Let a bright cluster narrow, disappear and return at a different width. Cross the bevel with a darker reflected plane. Leave part of the cutting bevel subdued.
- Cast bronze collects deep shade at overlaps. Keep a broad dull body, warmer rubbed lip and cooler recessed patina. A few shared colors can tie it to steel while the dominant values differ.
- Timber grain runs along the load. Split one highlight into uneven lengths. Leave a pocket of shade under the socket, a quieter worn handhold, and a cap that protects the end grain. Leather compresses at the join. Avoid repeating stripes by default.
- Carved figures need a structural role. Hide the eye and check the profile. Can a single ridge imply the brow or a hooked poll imply the bird? Remove features that make it a mascot. Use the smallest accent that survives at icon size.
- Paint in clusters first. At 2 px per unit one pixel can be half a model unit. Avoid an outline on every part and a continuous white perimeter. Read the whole in grayscale. If everything is equally bright or equally dark, repair the hierarchy before adding decoration.

Open the turned view to check that wear wraps around and the contact shadow belongs to a real joint. Compare with emission disabled. If the material reads as a single flat fill, change the placement of the light and shadow shapes. Adding colors alone will not solve it.

## Reference studies

- Organic. Bamboo Spear uses interrupted nodes and leaves against long calm intervals. Bend an outer branch or vary the spacing. Preserve an open handhold.
- Medieval. Great Sword gets mass from a broad uninterrupted blade. A fuller or gouge can be paint. Change depth where a guard bears against the blade. Try a plain iron tool with a single worn bright edge.
- Magical. Witch Scythe uses a fan of forms at one joint and a long hooked contour. Let one physical shape carry the spell. Fire Mace shows how an animated cutout can finish a solid cap. Check the silhouette with effects off.
- Mechanical. Laser Beam Sword separates a straight rail, small lateral fittings and a thin light channel. Establish joints, clearance and a consistent fastener scale before marking panel lines. A blunt counterweight can replace a pointed pommel.
- Crystalline. Amethyst Axe places large unequal facets against a quiet handle. Offset the highlight between neighboring planes and carry a small color echo to the butt. Avoid outlining every pixel cluster.
- Sculptural. Gargoyle Axe turns an animal profile into the functional poll. Borrow the integration of motif and tool. Invent a different animal and anatomy. An empty gap may communicate more than a face painted on a slab.
- Ceremonial. Faithcrusher repeats its emblem at a few structural junctions. Test broad enamel fields against narrow warm rims. A large relief needs room around it.
- Playful. Bee Dagger uses the color rhythm of the subject on the blade itself. Let one exaggerated proportion establish its personality.

When a weapon looks generic, compare a quieter shaft-and-head study against an over-decorated draft. Notice how a calm shaft supports the head at a distance and how little stray thin effects contribute if the core silhouette is weak. Apply that observation only where it serves the current idea. There is no universal blade ratio, palette quota, guard width, or required effect.
