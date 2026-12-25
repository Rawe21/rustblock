# Private weapon library

Run from the Rustblock repository with Python 3 and Pillow installed. The renderer and editor remain native Rust.

```sh
cargo build --release
python tools/references.py library --scan /path/to/your/assets
python tools/atlas.py /path/to/your/assets library "$PWD/target/release/rustblock"
python tools/browse.py library
python tools/references.py library --kind java --find axe
```

Open library/Library.html next to Atlas.png. Filter by path, element stats or texture name. Data stays local. Counts are archive entries including repeated plugin configurations. The crawler lists JSON cube models, BBMODEL files, PNGs including embedded textures, metadata and nested archives. Use the error filter to find unreadable entries. The curated atlas generator expects the named commercial packs. It uses isolated temporary directories for local previews. Keep the reference library separate from any released game pack.
