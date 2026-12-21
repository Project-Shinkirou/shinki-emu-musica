#include "host.cpp"
#include <cassert>
int main() {
  const ShinkiEmuCoreApi *api{};
  assert(shinki_emu_query(4, &api) == 0);
  ShinkiEmuDescriptor desc{};
  assert(api->layout == ShinkiEmuCORE_LAYOUT && !api->describe(&desc, nullptr));
  assert(!desc.behavior(bytes("shinki.emu.cpu_surface"), 1));
  ShinkiEmuOpenRequest req{};
  ShinkiEmuOpenResult result{};
  for (unsigned run = 1; run <= 2; run++) {
    req.session_epoch = run;
    assert(!api->open(&req, &result, nullptr));
    assert(api->open(&req, &result, nullptr));
    auto s = result.session;
    ShinkiEmuFrameSurface output{};
    assert(!frame(s, {}, &output, nullptr) && output.cpu.pixels.data[0] == 64);
    ShinkiEmuInputEvent e{};
    e.kind = run == 1 ? ShinkiEmuINPUT_POINTER_BUTTON : ShinkiEmuINPUT_KEY;
    e.pressed = 1;
    e.button = 13;
    assert(!api->input(s, &e, 1, nullptr));
    ShinkiEmuFrameIdentity id{};
    assert(!advance(s, 0, &id, nullptr) && id.generation == 2 &&
           id.session_epoch == run);
    assert(!frame(s, output.identity, &output, nullptr) &&
           output.cpu.pixels.data[0] == 192);
    float pcm[26]{};
    assert(!shinki_musica_pcm(s, pcm, 13) && pcm[24] == 0.125f &&
           pcm[25] == -0.125f);
    ShinkiEmuSessionState status{};
    assert(!api->state(s, &status, nullptr) && status.state == ShinkiEmuSESSION_RUNNING);
    api->cancel(s);
    assert(!api->state(s, &status, nullptr) && status.state == ShinkiEmuSESSION_FINISHED);
    assert(!api->close(s, nullptr));
    assert(shinki_musica_pcm(s, pcm, 13));
  }
}
