# Notices and credits

This project builds on the work of others, and is distributed under the GNU General Public License, version 2 (see [LICENSE](LICENSE)).

- **Meridian 59**: the game, its Blakod game source and compiler, © 1996-2012 Andrew Kirmse and Chris Kirmse, GNU GPL. Maintained by the Open Meridian project, <https://github.com/Meridian59/Meridian59>.
- **Server 104 / shards-server**, <https://github.com/jboullion/shards-server>, GPL v2. `game/kod/` and `game/compiler/` come from it (commit `a9960bf`), modified and extended by this project.
- **Meridian Shards**, <https://github.com/jboullion/meridian-shards>, GPL-2.0-only. `prime_rust_client/` is largely a Rust port of its client, and `game/tools/navbake/` contains some of its source files, one with a changed import.
- **Noto Sans and Noto Serif** fonts, SIL Open Font License, see `prime_rust_client/fonts/LICENSE`.
- **Rust crates and LuaJIT** are included under `prime_rust/vendor/` and `prime_rust_client/vendor/`, each under its own license, found in its folder. `miniquad` is modified (X11 input handling). Files unrelated to building (CI configuration and similar) were left out.

The game's art, sounds and rooms are not part of this repository and are **not covered by the GPL**. They are the work of the creators of Meridian 59 (Andrew and Chris Kirmse and the original team), with additions by the Open Meridian community and Meridian Shards, and belong to their respective owners. They are offered as a separate download on this project's releases page so that this free, non-commercial project can be played. If you hold rights in them and want them removed, open an issue and they will be taken down. "Meridian" is a trademark of its owners.
