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
prototype. No ordinary session factory is registered yet.
