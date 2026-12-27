<div align="center">

<img src="docs/logo.svg" width="96" alt="">

# Waystone Pricer

**Know what to ask for your Path of Exile 2 waystones, tablets and currency.**

Point at an item in the game and press <kbd>Ctrl</kbd>+<kbd>Q</kbd>:<br>its price appears over it, and the details in a panel beside your inventory.

[![Download for Windows](https://img.shields.io/badge/Download_for_Windows-dcab4e?style=for-the-badge)](https://github.com/AnyoneClown/anypoe2/releases/latest/download/waystone-pricer-setup.exe)

[![Version](https://img.shields.io/github/v/release/AnyoneClown/anypoe2?label=version&color=dcab4e)](https://github.com/AnyoneClown/anypoe2/releases)
[![CI](https://github.com/AnyoneClown/anypoe2/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/AnyoneClown/anypoe2/actions/workflows/ci.yml)

[Guide](docs/guide.md) · [All releases](https://github.com/AnyoneClown/anypoe2/releases) · [Report a problem](https://github.com/AnyoneClown/anypoe2/issues)

</div>

| Waystones and tablets | Currency, omens and runes | Your shop |
| --- | --- | --- |
| ![Tablets in the list, and the price of a Breach Tablet with the listings it comes from](docs/tablets.png) | ![The price of a stack of omens, and what every currency brings for it](docs/currency.png) | ![Waystones and tablets for sale, with a word about every price](docs/shop.png) |

## What it does

- **Prices whole tabs.** Go from item to item without waiting. Several are priced at the same time, and each keeps its price over it while you put them up for sale. One more key adds up the prices in your inventory.
- **Compares what players pay for.** Tablets are compared by the modifiers that matter and waystones by their properties. Bait is left out, and you see how sure a price is.
- **Finds items like yours.** Choose the modifiers that matter on a rare item, and see what similar ones cost.
- **Knows what currency really sells for.** Over 600 things from the currency exchange are priced by what players gave for them, not by what they ask.
- **Checks your shop.** It tells what is too cheap, too dear or not selling, and keeps a list of what is gone.
- **Counts your maps.** You see how long they take, which level goes best, and how many are left to your next level.
- **Warns about dangerous waystones.** Mark a modifier once, and every waystone with it gets a sign.
- **Keeps your stash regex.** Save the ones you use under a name, and copy any of them with one click.
- **Reads all ten languages** of the game client.

## Getting started

1. Run the [setup](https://github.com/AnyoneClown/anypoe2/releases/latest/download/waystone-pricer-setup.exe). It is not signed, so Windows may ask: **More info**, then **Run anyway**.
2. Set the game to **Windowed Fullscreen** and start Waystone Pricer. It finds the current league by itself.
3. Point at an item in your inventory or stash and press <kbd>Ctrl</kbd>+<kbd>Q</kbd>, or hold it and move over all of them. Press it once more on the same item to open its details.

<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Q</kbd> hides and shows everything. When there is a newer version, the panel offers it.

The [guide](docs/guide.md) tells the rest: [the panel](docs/guide.md#the-panel), [prices over the items](docs/guide.md#prices-over-the-items), [your shop](docs/guide.md#my-shop), [your maps](docs/guide.md#my-maps), [where a price comes from](docs/guide.md#where-the-price-comes-from), [settings](docs/guide.md#settings) and [limitations](docs/guide.md#limitations).

## What it reads

The program reads the text that the game copies, the log that it writes, and which keys you have chosen in it. It looks at the screen only when you ask for your experience: one small picture, which is forgotten at once. Proxies are optional, and using them is [your own risk](docs/guide.md#proxies).

This is a fan project, not affiliated with or endorsed by Grinding Gear Games.

## Development

It is written in Rust. [AGENTS.md](AGENTS.md) tells how to build it, where everything is and what must stay true.

## Credits

The look of the panel and the reading of the items are based on [Exiled Exchange 2](https://github.com/kvan7/Exiled-Exchange-2); see [NOTICE.txt](NOTICE.txt). The Exo 2 font is distributed under the [OFL](crates/paint/assets/OFL.txt). The pictures of the items belong to Grinding Gear Games and are loaded from the server of the game, and those of rare items from [RePoE](https://repoe-fork.github.io/poe2).
