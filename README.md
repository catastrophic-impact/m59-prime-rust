# Meridian 59 Prime

<p align="center"><img src="prime_rust_client/prime-logo.png" alt="Meridian 59 Prime" width="420"></p>

An offline-first edition of the classic online RPG *Meridian 59*, with its own server and native client written in Rust. You play on your own computer, in a world full of **playerbots** who walk, hunt, shop and talk.

It is a non-commercial fan project and a **work in progress**.

## What's in it

- Four classes: Warrior, Monk, Paladin and Elementalist, with class trainers and rebalanced gear
- Playerbots that live in the towns, travel, hunt monsters, die and come back
- Groups and companions, pets, friends, quests, guilds, mail and news
- Arena fights, and chess against other players or the innkeepers
- A native OpenGL client with weather, seasons, wildlife and ambient sound
- A launcher to start the server, manage worlds and accounts, and change the game's rules

## Not done yet

- **Playing with others over a network.** The server only accepts connections from the same computer for now.
- A one-click download. For now you build it, with the script below.
- Some features of the original client are still missing.

## Play it (Linux, x86_64)

Tested on Ubuntu 22.04. On any other distribution the easiest way is [distrobox](https://distrobox.it):

```bash
distrobox create --name m59-prime --image ubuntu:22.04
distrobox enter m59-prime
```

Then, inside Ubuntu 22.04:

```bash
sudo apt update
sudo apt install -y git build-essential bison flex curl xz-utils binutils ca-certificates \
  libgl1-mesa-dri libxkbcommon-x11-0 libxi6 libpulse0 libvorbisfile3 libmpg123-0

git clone https://github.com/catastrophic-impact/m59-prime-rust
cd m59-prime-rust
./setup.sh
./play.sh
```

`setup.sh` downloads Rust, Node and the game's art and sounds (about 490 MB), builds everything and puts it in `play/`. It installs nothing outside this folder. Your saved worlds are in `play/`, and running `setup.sh` again keeps them.

In the launcher, start a world and press Play. Type any name and password at the login screen to make your account.

## How it fits together

| Folder | What it is |
|---|---|
| `game/` | The game itself: rooms' logic, monsters, spells, items, bots, in Blakod source. Also its compiler, the generators that turn it into Lua, and the bot map baker. |
| `prime_rust/` | The server: a Rust core that runs the generated Lua on LuaJIT. |
| `prime_rust_client/` | The client and the launcher. |

After changing something under `game/kod/`, run `./setup.sh` again.

## Art and sounds

They are not part of this repository. `game/get_assets.sh` downloads them on your machine from a release of [Meridian Shards](https://github.com/jboullion/meridian-shards).

## License and credits

GNU GPL version 2, see [LICENSE](LICENSE). This stands on the work of the Meridian 59 authors, Open Meridian, Server 104 and Meridian Shards: see [NOTICE.md](NOTICE.md).
