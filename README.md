# Music and Video

The players of Zarus OS for sound and video files, a from-scratch operating system in Rust for
the Microsoft Surface Go (1st generation). Both windows come from this one program.

![The Music window with a list of songs](docs/music.png)

- **Music:** songs by album, artist and folder, playlists, favourites, a queue
- **Sound files:** MP3, AAC (not in zStore's version), FLAC, ALAC, Ogg Vorbis, WAV and others
- **Radio:** internet stations from the community's list at radio-browser.info

![The Video window with a film and its subtitles](docs/video.png)

- **Video files:** H.264 (not in zStore's version) and Motion JPEG in MP4, MOV, MKV and AVI
- **Watching:** subtitles (SRT, VTT), faster and slower, zoom, picture in picture, locked touch

## What you can do with it

**The players run only on Zarus OS.** They are a Windows program file without Windows: it gets its
window, touches, files and sound from calls that only Zarus OS has (`LzGui...`, `LzPlay...`,
listed in `shared/apps/lzapp/src/calls.rs`).
On any PC you can build it and run its tests, which cover everything but `src/main.rs` and
`shared/apps/common/src/rt.rs`.

    cargo build --release                                         # target/x86_64-pc-windows-msvc/release/player.exe
    cargo test --release --lib --target x86_64-unknown-linux-gnu  # on Linux

The version in zStore is built with `cargo build --release --no-default-features`: it leaves out H.264
video and AAC sound, which are patented in some countries. A plain `cargo build` includes both.

You need [rustup](https://rustup.rs), which fetches the right Rust by itself. No Visual Studio.

## Where things are

| | |
|---|---|
| `src/lib.rs` | the list of the parts, with a line on each; `trait Host` there is what a port to another system has to provide |
| `src/decode.rs`, `src/queue.rs`, `src/library.rs` | sound files, what plays next, the songs there are |
| `src/radio.rs`, `shared/apps/common/src/http.rs` | radio stations and the connection to them |
| `src/film.rs`, `src/mp4.rs`, `src/mkv.rs`, `src/picture.rs` | video files and their pictures |
| `src/reel.rs`, `src/stretch.rs`, `src/subs.rs` | picture, sound and subtitles in step |
| `src/music.rs`, `src/video.rs` | the two windows |
| `src/main.rs`, `shared/apps/common/src/rt.rs` | the calls to Zarus OS, and what stands in for Windows' own |
| `shared/apps/lzapp/` | what Zarus OS and its apps agree on: calls, events, numbers and their version |
| `shared/` | files of other parts of the system that the players use |

Paths in comments such as `src/musicapp.rs` or `apps/bin` mean the system's own repository.

## Licence

Apache License 2.0, see [LICENSE](LICENSE). Fonts and libraries have licences of their own, see
[NOTICE](NOTICE). Some countries have patents on sound and video formats such as H.264 and AAC;
the licence of this code doesn't cover those.
