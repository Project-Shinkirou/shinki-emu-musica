# Shinki Musica

First-party PAZ/SC engine with the ShinkiEMU C ABI v4 (`shinki.emu.musica`). The dynamic entry exports `shinki_emu_query`; static hosts call `musica_query`. See the [engine notes](Source/Families/shinki-emu-musica/README.md), [formats and behavior](docs/en/cores/shinki-emu-musica.md), and [source origins](ORIGINS.md).

## Screenshots

Captured directly with `shinki-emu-headless run` (`shinki.emu.musica` 0.1.0-beta.6, 1280×720) using user-supplied game data (*Natsuzora no Perseus*).

<table>
  <tr>
    <td><img src="docs/assets/screenshots/title.webp" alt="Shinki Musica headless capture — Natsuzora no Perseus opening title card"></td>
    <td><img src="docs/assets/screenshots/gameplay.webp" alt="Shinki Musica headless capture — Natsuzora no Perseus in-game scene"></td>
  </tr>
  <tr>
    <td align="center"><sub>Vertical Japanese typography &amp; opening sequence</sub></td>
    <td align="center"><sub>Hardware offscreen compositing &amp; translucent dialogue overlay</sub></td>
  </tr>
</table>

## Build and test

For local staging, place the ShinkiEMU-CoreKit checkout at `../CoreKit` at the exact revision in [CI](.github/workflows/ci.yml). Use the Rust toolchain in `rust-toolchain.toml` and install the native tools listed in CI.

```sh
cargo build --locked --release -p shinki-emu-core-shinki-emu-musica
cargo test --locked -p shinki-emu-musica --lib paz::tests::
cargo test --locked -p shinki-emu-musica-cli
```

## Offline SC localization

Query `shinki.emu.patch_transform` version `1` and invoke `localize-script-v1`
with the bytes of one already expanded SC file. The caller extracts the script
and resolves `.include` directives. No session or game paths are needed.

The UTF-8 JSON parameters have exactly two fields:

```json
{
  "encoding": "shift_jis",
  "translation_table": {
    "version": 2,
    "source_encoding": "cp932",
    "hash_collision_policy": "first_record",
    "names": [],
    "dialogue": []
  }
}
```

`encoding` is the script's primary encoding (`shift_jis` or `gbk`). Native SC
detection can select the other encoding if it strictly decodes more lines.
`source_encoding` describes the table's original text bytes (`cp932` or `gbk`).
Each `names` or `dialogue` record has exactly three fields: `source_hash` (the
31-bit Musica 131 rolling hash of the original display bytes), `source_sha256`
(64 hex digits for auditing), and `text` (UTF-8 replacement text, at most 64 KiB,
no NUL). The first record for a hash wins within each array, and names take
precedence over dialogue. The SHA-256 does not affect lookup.

Parameters are limited to 1 MiB; source and rewritten SC are each limited to
16 MiB. Musica validates the rewritten script before calling the sink. The sink
receives the complete native SC bytes if nonempty, with translated display
operands and original control flow. Request or rewrite errors emit no bytes;
a sink error is returned unchanged.

## CI packages

[The producer entry point](.shinki/core-ci.py) runs engine checks and records the locked release build. The pinned CoreKit `core-ci.yml` provides platform tools, resolves dependencies and license notices, and validates the staged package against the runtime descriptor. Routine pull requests check Linux x64. Branch pushes do not start a release.

[CI](.github/workflows/ci.yml) builds from this repository and a pinned CoreKit checkout. It resolves runtime and license dependencies from the Cargo build report, then stages and verifies each artifact before upload.

| Output | Targets |
| --- | --- |
| Standalone ZIP, `core.json`, and `receipt.json` | Windows x64, Linux x64, macOS Intel and arm64, Android x64 and arm64 (API 28) |
| Already-linked framework staging input with `origin.json` | iOS arm64 device, iOS arm64 and x64 simulators (minimum iOS 16) |
| OpenHarmony HAP composition input | `aarch64-unknown-linux-ohos`, DevEco native SDK via `OHOS_SDK_NATIVE` |

Pull requests use version `0.0.0-ci.<run-number>`. To stage a release candidate, dispatch CI with an exact SemVer such as `0.1.0-rc.1`. The native ABI descriptor uses that build version, and the package records this repository's exact checkout commit. Outside release runs, private repositories upload verified CI artifacts; public uploads require license review and the `upload_reviewed_public_artifact` dispatch option.

### Publish a standalone release

1. Review redistribution and publish the required ShinkiEMU Manager release first.
2. Tag a reviewed commit already on this repository's `main`. Use the exact product SemVer as the tag, for example `0.1.0-beta.1`, with no prefix. Reserve creation, updates, and deletion of these tags for release maintainers in the repository ruleset.
3. CoreKit verifies the desktop and Android ZIPs and the iOS and OpenHarmony composition archives before publishing. The host signs the assembled mobile packages. For transient runner failures, rerun only the failed jobs.

### Local OpenHarmony input

Use the DevEco OpenHarmony native SDK 5.0.5 (API 17). Set `OHOS_SDK_NATIVE` to its `sdk/default/openharmony/native` directory and configure the ARM64 Clang wrappers and linker as described in the [Rust OpenHarmony target guide](https://doc.rust-lang.org/rustc/platform-support/openharmony.html). With those tools on `PATH`, build the local HAP input:

```sh
rustup target add aarch64-unknown-linux-ohos
export CC_aarch64_unknown_linux_ohos=aarch64-unknown-linux-ohos-clang.sh
export CXX_aarch64_unknown_linux_ohos=aarch64-unknown-linux-ohos-clang++.sh
mkdir -p .work
cargo build --locked --release --lib -p shinki-emu-core-shinki-emu-musica \
  --target aarch64-unknown-linux-ohos --message-format=json-render-diagnostics \
  > .work/ohos-cargo.jsonl
```

Use that JSON log with the same CoreKit resolver, staging tool, and verifier as CI, passing `--target aarch64-unknown-linux-ohos --mode signed-input`. The OpenHarmony host composes the library as `libshinki_emu_core_musica.so`. The iOS and OpenHarmony inputs are for host composition; the host handles bundle signing.

The [developer CLI](Source/Programs/shinki-emu-musica-cli/README.md) inspects local PAZ/SC data and converts user-provided profiles. No games, keys, or private saves are included. See [third-party notices](THIRD_PARTY_NOTICES.md).

## Licensing

This core as a whole is [GPL-3.0-only](LICENSE-GPL-3.0). Earlier grants remain valid for the code they cover. Retain the original [MIT](LICENSE-MIT) and [Apache](LICENSE-APACHE) notices. Third-party code and assets keep their own licenses.

## Converted editions

The optional `localization_file` field accepts a game-relative Musica v2 JSON
resource up to 16 MiB. The loader applies it to the expanded SC before parsing.
Its identity participates in game identity. An empty field preserves existing
behavior.

Converted games use `launch_mode=title` with a release-specific `frontend`.
The title supplies New Game and Load. A compact slot browser handles editions
whose canvas or save art differs from the 1280×720 layout. The native message
checkpoint can restore the CE1 and CE2 loop channels and vertical snow. A
transient state that cannot be represented by a native slot leaves the existing
slot untouched.

For desktop acceptance runs pass `--audio-device nullaudiodevice` to the
headless runner. The core feeds its normal mixer into CoreKit's clocked null
device. This does not verify physical audio output.
