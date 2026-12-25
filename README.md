<p align="center">
  <img src="assets/logo.png" alt="rustblock logo" width="240" />
</p>

# rustblock

A pure-Rust, zero-GPU headless Blockbench-style 3D modeling, pixel-art texturing, animation, and validation engine for Minecraft Java Edition items and weapons — built for AI agents (via MCP) and CLI workflows.

> **Trailer:** [Watch on YouTube](https://www.youtube.com/watch?v=XIHCVMgAHIQ)

## Features

- **Headless Cube & Cutout Studio (`rustblock_edit`):** Persistent `.rustblock` projects with undo history (`24` transactions), named snapshots, custom-pivot angled parts (`0°, ±22.5°, ±45°`), paired zero-thickness alpha-cutout planes (`cutout_pair`, `attach_decal`, `paint_mask` with anti-jag cleanup), and `extrude`.
- **Pixel-Art, Material Ramps & Non-Destructive Layers:** Exact face-local pixel grids (`paint_face`), artist-defined color ramps (`ramp`), world-space directional shading with contact shadows (`shade`), cross-seam world projection (`stamp`), and non-destructive texture layers (`layer_new`, `layer_paint`, `layer_set`, `layer_merge`).
- **Native Animated `.mcmeta` Flipbooks & Multi-Stage Poses:** Frame-by-frame animated texture authoring (`anim_layer`, `paint_frame`, `duplicate_frame`, `timeline`, `onion_skin`, `preview_animation`) plus discrete Minecraft 1.21.4+ multi-stage weapon states (`stage_new`, `stage_transform`, `stage_visibility`, `preview_stage`) exporting `range_dispatch` item definitions.
- **Zero-GPU Software 3D Renderer:** Fast orthographic and perspective previews up to `4096×4096` (`textured`, `clay`, `silhouette`, `values` grayscale), true `16×16` GUI slot and proxy hand views, animated GIFs, and fixed-scale side-by-side reference comparisons (`review`).
- **Technical Validation & Repair:** Strict 3D coplanar Z-fighting detection (`fix_zfight` geometry-aware repair), Java `[-16, 32]` bounds & single-axis angle validation, contextual missing display-transform warnings (`fill_missing_display`), and separate non-blocking `artistic_review`.
- **Lossless Export:** Exports editable Blockbench `.bbmodel` (v5.0) files and ready-to-use Minecraft Java 1.21.4+ resource packs (`.json`, `.png`, `_e.png` emissives, `.png.mcmeta`, `items/<id>.json`).

## Build & Install

```bash
cargo test
cargo build --release
cp target/release/rustblock ~/.local/bin/rustblock
```

## Connect to AI Clients (MCP)

```bash
rustblock connect antigravity
rustblock connect claude
rustblock connect codex       # prints TOML snippet
rustblock connect cursor      # prints JSON snippet
rustblock connect print-json  # generic MCP JSON snippet
```

## Companion Agent Skills

Cleaned agent skills are bundled under [`skills/`](./skills/):
- `skills/rustblock-mastery/` — Studio workflow and full operation reference ([`docs/editor.md`](./docs/editor.md)).
- `skills/minecraft-pro-weapon-anatomy/` — Art direction for silhouettes, material values, and pixel-art readability.

To index your own local reference packs into a private atlas and SQLite library, see [`docs/references.md`](./docs/references.md).

## License

Licensed under `GPL-3.0-or-later` (see `Cargo.toml`).
