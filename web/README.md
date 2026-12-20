# Musica synthetic media host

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
`python web/build.py`, package web/web.json with the Manager Web packager,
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
