# Musica plain script check (test only)

Run from the repository root with CoreKit c727bf162d479431254d859184dfad5d27778a6a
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
clips, rectangles and unrotated alpha glyph runs. Other drawing modes fail.
The native build retains CoreKit GPU output. The full producer build only
checks linkage. Keep it outside every catalog and feed, as with the old host
prototype. The default build has no ordinary session factory.

## Private session integration

The Emscripten-only plain-session-test feature enables an authored test session.
It reads scr/trail.sc (up to 64 KiB) and optional bgm/tone.wav (up to 1 MiB)
through FileTreeV1. The script drives the same VM, MusicaSession, Scene,
cooperative mixer and scheduler used by the producer. Only a 1280 by 720
logical canvas and the CPU text subset are supported. No commercial content,
video, native profiles, package installation or release feed is covered.

    cargo +stable rustc -j2 --locked --target wasm32-unknown-emscripten -p shinki-emu-musica --features dynamic-plugin-export,plain-session-test --lib --crate-type staticlib

Link the resulting static archive with CoreKit session.cpp following the
browser SDK README. Open with audio enabled and 48 kHz playback receipts.
The test-only grant does not provision a native save directory.
