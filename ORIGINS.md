# Source origins

Musica was separated from [Project-Shinkirou/ShinkiEMU at `1114b4ccf772557637dc6545d153356b31c0f1c4`](https://github.com/Project-Shinkirou/ShinkiEMU/tree/1114b4ccf772557637dc6545d153356b31c0f1c4). `Source/Cores/shinki.emu.musica`, `Source/Families/shinki-emu-musica`, and `Source/Programs/shinki-emu-musica-cli` keep their original paths. The original emulator tree was imported from [2018wzh/AstraEngine at `1576884396ce7803c267dbc5119135cc7eb6a715`](https://github.com/2018wzh/AstraEngine/tree/1576884396ce7803c267dbc5119135cc7eb6a715). This is the first-party C ABI v3 Musica implementation, distinct from ReMinori.

The following files are the original LFS payloads from the ShinkiEMU revision, stored here with the corresponding licenses:

| Path | SHA-256 | Origin and license |
| --- | --- | --- |
| `Assets/Fonts/NotoSansJP-Variable.ttf` | `c2f3b4d463500a2ddcd3849cded1fceeb9fd6d1c32e6cbecd568453ba50fc68f` | AstraEngine font assets, [OFL 1.1](Assets/Fonts/OFL-NotoSansJP.txt) |
| `Assets/Fonts/NotoSansSC-Variable.ttf` | `a3041811a78c361b1de50f953c805e0244951c21c5bd412f7232ef0d899af0da` | AstraEngine font assets, [OFL 1.1](Assets/Fonts/OFL-NotoSansSC.txt) |
| `Fixtures/Media/flower-roar.mp4` | `e1c862ba5b75e31414d3945d6bdf9c7691af94eea1be84190fbe5531d6fec341` | AstraEngine `Engine/Fixtures/PublicDomainMedia`, derived from MDN interactive-examples media, [CC0 1.0](Fixtures/Media/CC0-1.0.txt) |

[CoreKit](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit) provides the shared ABI, SDK, build helpers, FFmpeg/libass, and the pure Musica format and key-file readers. Their exact dependencies are recorded in `Cargo.lock`. The CLI accepts user-supplied source files; no games, keys, GARbro databases, or private saves are included.
