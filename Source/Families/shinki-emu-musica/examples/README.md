# Musica plain script check (test only)

Run from the repository root with CoreKit 91fd68a72d7d2c2f30826a986572f6d21a23a401
in the sibling CoreKit directory. Use Rust stable with the Emscripten target
and the Emscripten C++ linker on PATH. On Windows with an exe-only SDK set
CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_LINKER to em++.exe.

    cargo +stable check -j2 --locked --target wasm32-unknown-emscripten -p shinki-emu-core-shinki-emu-musica
    cargo +stable build -j2 --locked --target wasm32-unknown-emscripten -p shinki-emu-core-shinki-emu-musica
    cargo +stable rustc -j2 --locked --target wasm32-unknown-emscripten -p shinki-emu-musica --example plain_turn -- -C link-arg=-fwasm-exceptions -C link-arg=-sEXIT_RUNTIME=1 -C link-arg=-sALLOW_MEMORY_GROWTH=1 -C link-arg=-sSTACK_SIZE=8388608 -C link-arg=-sINITIAL_MEMORY=134217728
    cargo +stable run -j2 --locked -p shinki-emu-musica --example plain_turn

Serve the generated debug/examples/plain_turn.js and plain_turn.wasm together
on loopback. Load plain_turn.js as a classic script. The console must report
six nonempty frames and both endings (Summit and Shore), then exit with 0.
The script uses the public parser, VM, packaged font renderer and CPU scene
command implementation. It calls the VM directly and has no mounted assets.
It exercises neither Manager nor the session ABI.

CPU rendering currently accepts opaque logical-size targets, clears, translated
clips, rectangles, basic sprites and unrotated alpha glyph runs. Other
drawing modes fail. Native builds retain CoreKit GPU output. Keep private
test artifacts outside production feeds.

## Private session integration

Web opens a selected game directory containing key.toml using the desktop PAZ
mount and default scr/test.sc entry. The browser adapter supplies file metadata
and reads requested ranges from the granted files. It also opens loose
scr/start.sc projects via FileTreeV1 when key.toml is absent.
It indexes scr, bg, st, sys, se, bgm and voice case-insensitively and
reads individual files on demand (64 MiB limit). The 1280x720 CPU renderer
supports glyphs and basic sprites. Loose ANI and SQZ files use the native
scene decoders. The Worker checks first-frame pixels for both formats via
a case-insensitive script include and checks the missing-entry diagnostic. Video and commercial content are unverified.

    python web/build.py --debug
    python Source/Families/shinki-emu-musica/examples/plain_browser.py web PATH_TO_MANAGER/core-loader.js

Repeat with --opfs for the second storage backend.

The test launches a fresh Chrome profile, serves only a temporary directory
on loopback, and uses the Manager loader plus the CoreKit portable adapter.
It authors its own Shift-JIS-compatible script, PNG and 48 kHz sine wave. The
Worker drains PCM and acknowledges cumulative frames in the test. It does
not exercise an audio device, the Manager installation UI or a real game.

The fixture owns only save/musica/. It selects the Japanese slot codec,
automatic slot 0 and quick slots 1 through 9. Each file has its own commit
point. The session polls FileCommitV1 once per turn while a receipt is due,
then submits the next file only after OK. A failed PNG blocks the SAV.
An accepted SAV may outlive a failed cursor update. Closing before dispatch
cancels the pending request. Without the service, autosaves are disabled and
manual writes fail. Read flags remain session-local. The loose project records
viewed image names, global variables and any applied VM configuration
in save/musica/progress-v1.json. Browser fullscreen remains a host action.
Standalone scripts do not expose a native title, settings page, gallery
browser or save-card screen.

Use python web/build.py without --debug for an optimized build. The manual
Web validation workflow checks both storage modes without publishing.
For Web discovery the Manager checks the first 16 KiB of scr/start.sc.
It requires numbered dialogue and an ending plus either a selection with
both destination labels or a PNG stage with a parameterized BGM command.
This conservative subset can miss projects that start with a long prelude.
Custom desktop launch presets, movie decoding and subtitle overlays are
not available in the browser.
