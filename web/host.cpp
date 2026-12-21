
#include <atomic>
#include <cstdio>
#include <cstring>
#include <shinki_emu.h>
#include <string_view>

namespace {
constexpr ShinkiEmuSurfaceInfo surface{ShinkiEmuSURFACE_CPU,
                                       ShinkiEmuPIXEL_RGBA8,
                                       ShinkiEmuCOLOR_SRGB,
                                       ShinkiEmuALPHA_OPAQUE,
                                       ShinkiEmuROWS_TOP_DOWN,
                                       {200, 100},
                                       {200, 100},
                                       800};
struct Scene {
  uint8_t pixels[2][80000];
  int16_t pcm[480][2];
  ShinkiEmuFrameIdentity id;
  unsigned cursor;
  bool paused, pending;
};
Scene scene;
bool active;
std::atomic<bool> cancelled{false};

ShinkiEmuBytes bytes(const char *s) {
  return {reinterpret_cast<const uint8_t *>(s), strlen(s)};
}
int describe(ShinkiEmuDescriptor *out, ShinkiEmuError *) {
  if (!out) return ShinkiEmuINVALID_ARGUMENT;
  static const auto format = bytes("raw");
  *out = {{sizeof(*out), ShinkiEmuABI_VERSION}, bytes("musica"),
          bytes("shinki.emu.musica"), bytes("0.0.0-host.1"),
          shinki_cpu_behavior, &format, 1, nullptr, 0,
          bytes("[TEST ONLY] Musica synthetic host prototype"), bytes("Musica"), {}};
  return ShinkiEmuOK;
}
void cancel(void *s) {
  if (s == &scene) cancelled.store(true);
}
int state(void *s, ShinkiEmuSessionState *out, ShinkiEmuError *) {
  if (!active || s != &scene || !out) return ShinkiEmuINVALID_ARGUMENT;
  *out = {};
  out->state = cancelled.load() ? ShinkiEmuSESSION_FINISHED :
               scene.paused ? ShinkiEmuSESSION_PAUSED : ShinkiEmuSESSION_RUNNING;
  out->context_epoch = out->output_epoch = 1;
  return ShinkiEmuOK;
}

int start(const ShinkiEmuOpenRequest *req, ShinkiEmuOpenResult *out,
          ShinkiEmuError *) {
  if (!req || !out || active)
    return ShinkiEmuINVALID_ARGUMENT;
#ifdef __EMSCRIPTEN__
  auto f = std::fopen("/game/scene.raw", "rb");
#else
  auto f = std::fopen("scene.raw", "rb");
#endif
  if (!f)
    return ShinkiEmuINVALID_ARGUMENT;
  bool ok = std::fread(scene.pixels, sizeof scene.pixels, 1, f) == 1 &&
            std::fread(scene.pcm, sizeof scene.pcm, 1, f) == 1 &&
            std::fgetc(f) == EOF;
  std::fclose(f);
  if (!ok)
    return ShinkiEmuINVALID_ARGUMENT;
  scene.id = {req->session_epoch, 1, 1};
  scene.cursor = 0;
  scene.paused = scene.pending = false;
  *out = {&scene, 1, 1, surface};
  cancelled.store(false);
  active = true;
  return 0;
}
int input(void *, const ShinkiEmuInputEvent *events, size_t count,
          ShinkiEmuError *) {
  if (!events && count)
    return ShinkiEmuINVALID_ARGUMENT;
  for (size_t i = 0; i < count; ++i) {
    const auto &e = events[i];
    if (!scene.paused && e.pressed &&
        (e.kind == ShinkiEmuINPUT_POINTER_BUTTON ||
         (e.kind == ShinkiEmuINPUT_KEY && e.button == 13)))
      scene.pending = true;
  }
  return 0;
}
int advance(void *, uint64_t, ShinkiEmuFrameIdentity *id, ShinkiEmuError *) {
  if (!id)
    return ShinkiEmuINVALID_ARGUMENT;
  if (!cancelled.load() && scene.pending && !scene.paused) {
    scene.id.generation = 2;
    scene.pending = false;
  }
  *id = scene.id;
  return 0;
}
int frame(void *, ShinkiEmuFrameIdentity prev, ShinkiEmuFrameSurface *out,
          ShinkiEmuError *) {
  if (!out)
    return ShinkiEmuINVALID_ARGUMENT;
  *out = {};
  out->info = surface;
  out->identity = scene.id;
  if (prev.session_epoch == scene.id.session_epoch &&
      prev.generation == scene.id.generation) {
    out->state = ShinkiEmuFRAME_UNCHANGED;
  } else {
    out->state = ShinkiEmuFRAME_READY;
    out->cpu.pixels = {scene.pixels[scene.id.generation - 1],
                       sizeof scene.pixels[0]};
  }
  return 0;
}
int pauseSession(void *, uint32_t pause, ShinkiEmuError *) {
  if (pause > 1)
    return ShinkiEmuINVALID_ARGUMENT;
  scene.paused = pause;
  return 0;
}
int closeSession(void *, ShinkiEmuError *) {
  active = false;
  return 0;
}
int extension(ShinkiEmuBytes name, uint32_t v, const void **out) {
  static const ShinkiEmuCpuFrameV1 video{{sizeof(video), 1}, frame};
  static const ShinkiEmuCooperativePumpV1 pump{{sizeof(pump), 1}, advance};
  static const ShinkiEmuSessionPauseV1 pause{{sizeof(pause), 1}, pauseSession};
  if (!out || !name.data)
    return ShinkiEmuINVALID_ARGUMENT;
  *out = nullptr;
  if (v != 1)
    return ShinkiEmuUNSUPPORTED;
  std::string_view key(reinterpret_cast<const char *>(name.data), name.len);
  if (key == "shinki.emu.cpu_frame")
    *out = &video;
  else if (key == "shinki.emu.cooperative_pump")
    *out = &pump;
  else if (key == "shinki.emu.session_pause")
    *out = &pause;
  else
    return ShinkiEmuUNSUPPORTED;
  return 0;
}
} // namespace
extern "C" int shinki_musica_pcm(void *session, float *dst, unsigned frames) {
  if (!active || session != &scene || !dst)
    return ShinkiEmuINVALID_ARGUMENT;
  for (unsigned i = 0; i < frames; ++i) {
    for (auto sample : scene.pcm[scene.cursor])
      *dst++ = (cancelled.load() || scene.paused) ? 0.f : sample / 32768.f;
    if (!cancelled.load() && !scene.paused)
      scene.cursor = (scene.cursor + 1) % 480;
  }
  return 0;
}
extern "C" int shinki_emu_query(uint32_t version,
                                const ShinkiEmuCoreApi **out) {
  static const ShinkiEmuCoreApi api{{sizeof(api), ShinkiEmuABI_VERSION},
                                    ShinkiEmuCORE_LAYOUT,
                                    describe,
                                    start,
                                    input,
                                    state,
                                    cancel,
                                    closeSession,
                                    shinki_extensions_v1<extension>};
  if (!out)
    return ShinkiEmuINVALID_ARGUMENT;
  *out = version == ShinkiEmuABI_VERSION ? &api : nullptr;
  return *out ? 0 : 1;
}
