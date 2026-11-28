# Shinki Musica

First-party PAZ/SC engine with the ShinkiEMU C ABI v3 (`shinki.emu.musica`). The dynamic entry exports `shinki_emu_query`; static hosts call `musica_query`. See the [engine notes](Source/Families/shinki-emu-musica/README.md), [formats and behavior](docs/en/cores/shinki-emu-musica.md), and [source origins](ORIGINS.md).

## Build and test

For local staging, place the ShinkiEMU-CoreKit checkout at `../CoreKit` at the exact revision in [CI](.github/workflows/ci.yml). Use the Rust toolchain in `rust-toolchain.toml` and install the native tools listed in CI.

```sh
cargo build --locked --release -p shinki-emu-core-shinki-emu-musica
cargo test --locked -p shinki-emu-musica --lib paz::tests::
cargo test --locked -p shinki-emu-musica-cli
```

| Output | Targets |
| --- | --- |
| Standalone core | Windows x64, Linux x64, macOS Intel and arm64, Android x64 and arm64 (API 28) |
| Unsigned iOS framework input | iOS arm64 device, iOS arm64 and x64 simulators (minimum iOS 16) |
| Local OpenHarmony HAP input | `aarch64-unknown-linux-ohos`, DevEco native SDK via `OHOS_SDK_NATIVE` |

The iOS and OpenHarmony inputs are for host composition and are not independently installable. OpenHarmony's host composes the dylib as `libshinki_emu_core_musica.so`. CI build artifacts are for native validation; a distributable package also requires the resolved runtime, notices, and manifest checks.

The [developer CLI](Source/Programs/shinki-emu-musica-cli/README.md) inspects local PAZ/SC data and converts user-provided profiles. No games, keys, or private saves are included. Source code is available under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE); see [third-party notices](THIRD_PARTY_NOTICES.md).
