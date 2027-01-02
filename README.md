<h1 align="center">Starlight</h1>
<p align="center">A Roblox macro launcher for Windows. 18 Fisch rods are built in and it learns new ones, with early macros for RELL Seas.</p>
<p align="center"><a href="https://github.com/starkyoka/starlight/releases/download/v0.2/starlight.v0.2.exe"><b>Download Starlight v0.2</b></a> (865 MB) · <a href="https://starkyoka.github.io/starlight/">Website and trailer</a></p>

[![The Starlight game menu](docs/menu.png)](https://starkyoka.github.io/starlight/)

Starlight looks at the screen and sends normal mouse clicks and key presses to play for you. It doesn't read the game's memory or inject anything.

## Start fishing in Fisch

1. In Roblox, equip your rod and face the water. In Roblox settings, turn on **UI Navigation Toggle**, which uses the `\` key.
2. Open Starlight and choose Fisch. Keep your rod in the first slot and **Auto Rod** finds it. Or turn it off and pick the rod yourself. Drag rods to reorder the list.
3. Press **F6** to start, and again to stop.

## RELL Seas

RELL Seas isn't out yet. These macros were built from its trailers and tested on trailer frames and simulated minigames, never in the game. Expect some to need fixing on release day.

| Macro | What Starlight does |
| --- | --- |
| Fishing | Casts at full power, tilts with A and D, and stops reeling on red. |
| Cooking | Watches the gauge and takes the food out when it's green. |
| Lockpicking | Works out the order of the five pins. |
| Chef Slicer | Swings the blade across everything that flies up. |
| Chop, mine and dig | Keeps swinging your tool. |

## Rods with their own minigame

| Rod | What Starlight does |
| --- | --- |
| Black Fairy | Presses your strike key when the marker reaches the center. |
| Fabulous | Keeps hold of the bar when it pops and grows. |
| Lullaby | Clicks the beats as they light up, in the melody you pick. |
| Noiseform | Remembers the symbol that flashed and takes the bar to that zone. |
| Pinion's Aria | Slides under falling music notes, then goes back to the fish. |
| Luminescent Oath | Stays on the fish while the bar shrinks and fades to dark blue. |
| Ruinous Oath | Stays on the fish while the bar turns red and shrinks. |
| Dreambreaker | Reads the progress bar and the arrow in the bar, and follows its controls as they get weak near 40% and turn around. |
| Stellarwave | Clicks the zodiac signs in order while it reels, in a window of any size. |

These follow the fish with the bar: Astraeus Serenade, Castbound, Godbreaker, Hades' Scythe, Halibut Harpoon, Masterline, Plaguereaver, Tryhard, Verdant Oath.

## Add your own rod

Choose **Add my own rod** and press **F7** when the reel appears. Reel by hand for 12 seconds, then click your bar and the fish in the capture. You can also copy a built-in rod and change its colors and tuning.

## Auto Rod, new rods and the minimal window

- **Auto Rod** (top of the window) reads the rod's name in the first slot of your hotbar before every cast and waits while your equipment bag is open, so you can switch rods while it runs.
- A rod that isn't in the list is learned by itself: Starlight casts, shakes and reels with it, works out its bar and its fish from how they move, and then asks if you want the macro created. The first fish can get away, which can end a streak. Press F6 to stop it. You can also fish while it watches, describe the rod in a chat, start from a rod you have, or set it up by hand.
- Rod names are checked against the list of rods and enchants on the [Fisch wiki](https://fischipedia.org/wiki/Fishing_Rods), so an enchant never ends up in the name.
- While Auto Rod is on, Starlight asks that wiki about the rod in your hand: how wide its bar is and what else it does. Only the rod's name is sent, and it works without internet too.
- What it does with that: it turns around when the controls do, holds to fill a charge meter and lets go in time (Maelstrom, Cupid's Bow), catches what falls on the bar (Santa's Miracle Rod, Fallen Divinity), keeps the bar away from hits (MiguRod, Meteoric Rod), and follows bars that grow or shrink. These were tested in a simulated reel, not with every rod in the game.
- Pictures of the reel are kept in a folder named `pictures` next to the program, with the bar outlined in green and the fish in pink: `learning` while it works out a rod, `reel` for the first reel with a rod, and `trouble` when it hardly saw the bar or the fish. They show only the lower middle of the game, stay on your PC, and can be deleted at any time. A macro is only offered when it agrees with them. A built-in rod that can't be followed, such as one with another skin, is learned again by itself.
- It can't play the rhythm game of the Tranquility Rod, rods with two fish, or rods that need a special key at the right moment. It says so when it sees one.
- **Learn my rod** learns the rod in your hand again, for one that doesn't play right. Keys or clicks that a rod needs besides its bar can't be learned this way: fish with it yourself while Starlight watches, or describe it in the chat.
- While you record a rod yourself, Starlight watches the Roblox window and which keys you press in it. The recording stays in memory on your PC and is thrown away afterwards, unless you make a folder named `recordings` next to the program. Then the last one is kept there, to look into a rod that came out wrong.
- The bar is found by how it follows the mouse and known by its whole look from end to end, in each of its states. So gradients, plain colors, see-through bars and bars that lose their color while the fish is outside all work.
- The chat's language model is inside the exe and runs on your own PC, so there's nothing to install. The first time, it unpacks about 820 MB to `%LOCALAPPDATA%\Starlight`.
- To build such an exe, put `llama-server.exe`, its DLLs and a `model.gguf` in a folder and run `starlight.exe --pack <folder> <new exe>`. A build without them uses [Ollama](https://ollama.com/download) if it's there.
- The chat uses [llama.cpp](https://github.com/ggml-org/llama.cpp) (MIT) and [Qwen 3.5 0.8B](https://huggingface.co/Qwen) (Apache 2.0). Their licenses are packed with them.
- **Minimal** switches to a small, plain window.

## Good to know

- This is an early version, tested mostly on recordings and simulated reels. Some rods may need tuning in the live game.
- It plays the game for you, and Roblox and each game decide what they allow. Use it at your own risk.
- The app isn't signed, so Windows may warn that the publisher is unknown.

## Build it yourself

Install [Rust](https://rustup.rs), then run:

```
cargo build --release
```

The app is written to `target/release/starlight.exe`. Run the tests with `cargo test --release`.

---

Starlight is a fan project. It isn't made or endorsed by Roblox or the makers of Fisch or RELL Seas.
