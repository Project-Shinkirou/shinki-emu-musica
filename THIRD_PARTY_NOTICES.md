# Third-party notices

Noto Sans JP and Noto Sans SC are embedded at compile time. Their licenses are [OFL-NotoSansJP.txt](Assets/Fonts/OFL-NotoSansJP.txt) and [OFL-NotoSansSC.txt](Assets/Fonts/OFL-NotoSansSC.txt) (SIL Open Font License 1.1).

The ASS subtitle path uses libass 0.17.5 (ISC). Its vcpkg closure includes FreeType (FreeType License), HarfBuzz (Old MIT and accompanying notices), FriBidi (LGPL-2.1), Brotli (MIT), bzip2, libpng and zlib. Retain the copyright files for the exact linked closure, including static libraries. On Windows the `x64-windows-static-md-dynbidi` triplet links most of that closure statically and leaves `fribidi-0.dll` replaceable next to the core library. The exact vcpkg notices and Rust license report accompany a distributable package.

The native audio path uses CPAL 0.18.2 (Apache-2.0) and Kira 0.12.5 (MIT or Apache-2.0; crates.io version in `Cargo.lock`). Codec and FFmpeg dependencies retain their own licenses. The source tree includes no commercial data or GARbro scheme database.
