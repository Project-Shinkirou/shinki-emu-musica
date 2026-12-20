# TEST ONLY ¡ª Musica synthetic host prototype

Local diagnostic only. The Manager uses the Musica catalog ID, so install only
in a disposable profile with an isolated loopback feed. Never publish this
package or replace an installed Musica core with it.

This standalone producer exercises the subset of ABI v4 consumed by CoreKit
browser/session.cpp. It has no game runtime, native plugin entry point, video
decoder, subtitles, persistence or GPU dependency. The JS adapter and smoke
harness are adapted from ADV32. The single Worker owns one session and its
immutable frame storage until close. Input advances to the second frame on the
next cooperative tick. Audio loops independently at 48 kHz.

Use a sibling CoreKit checkout at 332a2e9 and Emscripten 6.0.6. Run
`python web/build.py`, package web/test-only.json with the Manager Web packager,
then run `python web/manager-smoke.py http://127.0.0.1:18873/` against the
isolated preview. The test requires Python Playwright and desktop Chrome.

The test creates scene.raw in memory from two 200x100 RGBA8 frames followed by
480 stereo signed 16-bit little-endian PCM frames. For a Windows host test,
run these commands from a scratch directory next to the two checkouts.

```
python -B -c "import runpy,pathlib;pathlib.Path('scene.raw').write_bytes(runpy.run_path('musica/web/manager-smoke.py')['fixture']()['scene.raw'])"
g++ -std=c++17 -ICoreKit/Source/FamilyApi/shinki-emu-abi/include musica/web/native-test.cpp -o native-test.exe
./native-test.exe
```

## Excluded from distribution

No official catalog, candidate feed (including two- and three-core previews),
native game support or production installation. The standard web/web.json
discovery path is deliberately absent. The explicit diagnostic manifest is
only for a single-entry loopback preview. The smoke test rejects other feeds
and existing Musica installations. Its flags document policy and do not
control third-party catalog software.

The original isolated evidence for dd9b30c6fc4f681aa4da305746bc6ddb455dd003
covers version 0.0.0-host.1, ZIP SHA-256
555b697f72057aede6de118433e74ce4739e0e005b1f4a546d201a84db4fd53e.
That historical ZIP predates these guardrails. Keep it offline.

## Integration boundary at c2b6d04

Under Source/Families/shinki-emu-musica/src, runtime.rs exposes MusicaVm::new
with a required ScScript. session.rs keeps MusicaSession crate-private and
requires a mounted VFS, VM, Scene and Audio. scene.rs limits Scene and
cpu_pixels to the crate. audio.rs requires a mounted VFS even with an optional
sink. audio/mixer.rs limits Mixer::render to its parent module.

No public session accepting plain synthetic frames or PCM was identified in
these interfaces. An independently callable media session with a cooperative
tick, CPU frame access and PCM output would enable integration testing.
Roukaku 923b3e2 exposes FixedDeadlineScheduler, but driving the standalone
fixture with it would still leave these Musica interfaces untested.
