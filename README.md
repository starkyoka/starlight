<h1 align="center">Starlight</h1>
<p align="center">A Fisch macro for Windows. 16 rods built in, and you can add your own.</p>
<p align="center"><a href="https://starkyoka.github.io/starlight/download/starlight.exe"><b>Download starlight.exe</b></a> · <a href="https://starkyoka.github.io/starlight/">Website and trailer</a></p>

[![The Starlight launcher](docs/launcher.png)](https://starkyoka.github.io/starlight/)

Starlight looks at the screen and sends normal mouse clicks and key presses to cast, shake and reel. It doesn't read the game's memory or inject anything.

## Start fishing

1. In Roblox, equip your rod and face the water. In Roblox settings, turn on **UI Navigation Toggle**, which uses the `\` key.
2. Open Starlight and pick the same rod. Drag rods to reorder the list.
3. Press **F6** to start, and again to stop.

## Rods with their own minigame

| Rod | What Starlight does |
| --- | --- |
| Black Fairy | Presses your strike key when the marker reaches the center. |
| Fabulous | Keeps hold of the bar when it pops and grows. |
| Lullaby | Clicks the beats as they light up, in the melody you pick. |
| Noiseform | Remembers the symbol that flashed and takes the bar to that zone. |
| Pinion's Aria | Slides under falling music notes, then goes back to the fish. |
| Ruinous Oath | Stays on the fish while the bar turns red and shrinks. |
| Stellarwave | Clicks the zodiac signs in order while it reels. |

These follow the fish with the bar: Astraeus Serenade, Castbound, Godbreaker, Hades' Scythe, Halibut Harpoon, Masterline, Plaguereaver, Tryhard, Verdant Oath.

## Add your own rod

Choose **Add my own rod** and press **F7** when the reel appears. Reel by hand for 12 seconds, then click your bar and the fish in the capture. You can also copy a built-in rod and change its colors and tuning.

## Good to know

- This is an early version, tested mostly on recordings and simulated reels. Some rods may need tuning in the live game.
- It plays the game for you, and Roblox and Fisch decide what they allow. Use it at your own risk.
- The app isn't signed, so Windows may warn that the publisher is unknown.

## Build it yourself

Install [Rust](https://rustup.rs), then run:

```
cargo build --release
```

The app is written to `target/release/starlight.exe`. Run the tests with `cargo test --release`.

---

Starlight is a fan project. It isn't made or endorsed by Roblox or the makers of Fisch.
