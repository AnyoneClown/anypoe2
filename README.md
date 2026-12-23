# Waystone Pricer

Tells you what to ask for your Path of Exile 2 waystones and tablets. The panel stands over the game next to your inventory, like the one of [Exiled Exchange 2](https://github.com/kvan7/Exiled-Exchange-2), but it is made for these two only: point at one after another, and the whole tab is priced in one list.

| Tablets | Waystones | Dangerous modifiers | Settings | Proxies |
| --- | --- | --- | --- | --- |
| ![Tablets of several types in the list, and a rare Breach Tablet with its uses and modifiers](docs/tablets.png) | ![A list of priced waystones with the details of the selected one](docs/panel.png) | ![The modifiers of a waystone, one of them marked as dangerous](docs/modifiers.png) | ![The panel settings](docs/settings.png) | ![The own connection and five proxies, one of them at its limit](docs/proxies.png) |

## How to use it

1. Set the game to **Windowed Fullscreen**. The panel cannot appear over the game in Fullscreen mode.
2. Start `waystone-pricer.exe` (see [Building](#building)). The current league is selected automatically; another one, including a private league, can be set in the settings.
3. Open your inventory or stash, point at a waystone or a tablet and press **Ctrl+Q**. The item goes on top of the list, and its price follows as soon as the listings arrive. The price is also written [over the item itself](#prices-over-the-items).
4. Go on with the others. There is no need to wait: they form a queue, and the newest one is priced first.
5. To know more about an item whose price you see, press **Ctrl+Q** on it once more. This opens its details in the panel.

**Ctrl+Shift+Q** hides and shows the panel together with the prices over the items. A hidden panel stays hidden: the next **Ctrl+Q** brings back only the prices, and a second one on the same item brings back the panel too. Hotkeys only work while the game is the active window, and all of them can be changed.

If the game runs as administrator, start this program as administrator too.

### In the panel

- Click an item to see its details. They stay open for the items that follow, until you close them. Middle-click removes an item; **Undo** at the bottom of the panel brings it back.
- New items go on top, and nothing else in the list moves by itself. **Sort** puts waystones of the same tier and tablets of the same type together, the dearest first.
- The buttons at the top choose which properties of waystones are compared. If some prices were found with other conditions, **Reprice** lights up. It also searches again for prices older than 10 minutes and for items whose search has failed.
- In the details, the tiles set what a listing must have: `−` and `+` move the limit, a click switches it off. **Search again** applies them to this item only, and every limit that is on must then be met.
- **Note** copies the price as `~b/o 35 chaos`, ready to paste into the price field of the item. **Trade** opens the same search on the trade site.
- On the **Modifiers** tab of a waystone, click a modifier you do not want to run. From then on every waystone with it gets a warning sign.
- On the **Modifiers** tab of a tablet, those [nobody pays for](#what-matters-on-a-tablet) are marked **left out**. Click one to add it to the search for every tablet, or click another one to leave it out as well. The **Search** tab of the settings lists what you have changed and takes it back.
- Drag the panel by its title to move it. It always reaches down to the lower edge of the game, so it gets shorter when you drag it down. Drop it near its usual place beside the inventory, and it goes back there.

### Prices over the items

![Waystones in an inventory, each with a frame, its price and the picture of the currency](docs/inventory.png)

Everything you price in your inventory, in the stash or in your shop gets a frame with the price to list it for, so you can put the items up for sale one after another without looking at the list. Clicks go through to the game.

| Frame | Meaning |
| --- | --- |
| golden | the price; `~` in front of it means that it is a guess, or the price of weaker items |
| grey, `…` | still being searched for |
| red, `?` | no price was found |
| green | the item you have just clicked in the inventory: its price stays for 20 seconds, while you type it into the price dialog |

Where there are no cells to write over, the price appears beside the cursor for a few seconds. So does the reason if nothing was copied.

The tabs of the stash have different cells, so choose on the **Panel** tab of the settings in which one you keep the waystones and in which one the tablets: **Waystone** (only for waystones), **Normal** or **Quad**, and whether it is in a folder. If the frames are not over their items, correct this and they move to the right places; an item that got no frame has to be priced once more.

The shop of the merchant who sells your items opens in the place of the stash, but its cells are not those of the special tabs. The program recognises it by the items: what is for sale is copied together with its price. An item in the stash may have a price too, so the program also compares where the cursor stands in the cells of both. Point at the middle of the items: if the first one was misjudged, the next ones correct it and its frame moves. If you sell from tabs of the stash, turn off **Listed items are in the shop**. An item without a price gets its frame in the shop only while the program knows that the shop is open, so begin with one that has a price.

The program never looks at the screen, so it concludes what is open from your keys and clicks. It looks at them only while there are prices to show, or until the stash in which you have priced something is closed:

- **I** and Escape hide the prices. **I**, the next item you price, or Ctrl+click on one that has a price shows those in the inventory again. If you open the inventory with another key, set it on the **Panel** tab.
- A click above the cells of the stash or the shop, or on the list of the tabs, an arrow key, or the wheel over the names of the tabs hides the prices of the stash, because it now shows another tab. When you come back to a tab or open the stash again, press the hotkey on one of its priced items, and all its prices return. Only an item with modifiers tells which tab it is: plain ones and unique tablets often read the same. This takes no new search while the price is fresh. An item you have clicked or changed in the meantime has to be priced again.
- After you have priced something in the stash, a click into the world, W, A, S, D or Space hides everything, because the game closes the stash and the inventory when you walk away.
- Letters do not count while you write in the chat or search the stash.

If the two ever get out of step, Escape closes both. With a controller everything is in another place, so switch the prices off on the **Panel** tab.

### Proxies

Trade limits the searches from every IP address: about 25 in five minutes. On the **Proxies** tab of the settings you can add more addresses, one on every line:

```text
host:port
host:port:user:password
user:password@host:port
socks5://user:password@host:port
https://example.com/list.txt
```

The last one is a link to a list, which is read again at every start. HTTP, HTTPS, SOCKS4 and SOCKS5 proxies are supported, up to 100 at a time.

The tab shows for every address how many searches it has used, whether its limit is reached and when it will be free again. Each search goes to the address that has been used the least, and none of them goes over its own limit. A proxy that does not answer, or that trade does not let in, is left out and checked again later. Your own connection can be switched off.

> [!WARNING]
> The [terms of use](https://www.pathofexile.com/legal/terms-of-use-and-privacy-policy) of Grinding Gear Games forbid getting around the limits of their website. They do not mention proxies, but this may well be seen as that, so using them is your own risk. Without proxies on the list, nothing of this is used.

Logins and links are kept as plain text in `settings.json`. Do not share this file.

## Where the price comes from

The program looks on the trade site for items that are not worse than yours in anything that counts. This matters: with a few percent less there are often thousands of far cheaper ones.

- **Waystones** are compared with those of the same tier by their notable properties. Waystone Drop Chance is not compared until you turn it on with its button at the top.
- **Tablets** are compared with those of the same type that have the [modifiers players pay for](#what-matters-on-a-tablet), with values that are not worse, and as many uses left. The other modifiers do not change the price, and a search for all of them finds hardly anything. Less is better for some values, such as a cost. A unique tablet is compared only with the same one, and one that is not identified with others of its type and rarity.

If fewer than three sellers have such items, weaker ones are accepted: first with at least 90% of every value, then 75%, then 60%. With a tablet, what only adds to its price goes first: one of these modifiers may be missing, then all of them, and only then the values are lowered to 75%. The details say this as **With 2 of 3 modifiers**. The key modifiers are never missing, because the cheapest tablets are the ones without them.

The price is then marked as **Likely more**, because yours is better than those it was compared with, unless an equal one is for sale for no more than that. The details show what the sellers of equal ones ask, if there are any.

The suggested price is the middle of the five cheapest listings, one for each seller. One or two listings after which the price more than doubles are considered bait: they are crossed out and do not affect the price. Three are left out only if the next price is more than four times higher.

| Bars | Meaning |
| --- | --- |
| three, green | enough sellers of items that are not worse, with close prices |
| two, yellow | the prices differ, or the items compared are a little weaker |
| one, red | few listings, very different prices or much weaker items: check it yourself with **Trade** |

### What matters on a tablet

| Type | Key modifiers | Add to the price |
| --- | --- | --- |
| Abyss | Abyssal Depths, or Rare Monsters with Monster Rarity | Abyss Rare Monsters, Abyssal Modifiers, Four Abysses Chance, Pit Rewards, Pit Effectiveness, Effectiveness, Item Rarity |
| Breach | Hiveblood with Wombgifts | Breach Rare Monsters, Breach Effectiveness, Effectiveness, Item Rarity |
| Delirium | Simulacrum Splinters | Fracturing Mirrors, Mirror Shards, Unique Boss Chance, Effectiveness, Rare Monsters, Monster Rarity |
| Expedition | Extra Remnants | Runic Modifiers, Bosses in Ice, Unique Monster Mods, Effectiveness, Rare Monsters, Monster Rarity, Item Rarity |
| Irradiated | Random Modifiers, or Effectiveness with Rare Monsters | Waystones, Monster Rarity, Item Rarity |
| Overseer | Azmeri Spirits, two or more | Boss Item Quantity, Boss Item Rarity, Effectiveness, Monster Rarity |
| Ritual | Rerolls, Omens | Tribute, Defer Cost, Reroll Cost, Monster Rarity |
| Temple | Crystals | Beacon Unique Chance, Unique Monster Mods, Effectiveness, Rare Monsters |

A half of a pair only adds to the price. A tablet without a key modifier is compared by the others in its row, one of which has to stay, and a tablet with none of these by its type and its uses.

This is what players wanted in December 2026: the prices on trade were compared with the [guide of Maxroll](https://maxroll.gg/poe2/currency/tablet-farming-strategy), and Delirium and Overseer are the least certain. The table is in `src/item/worth.rs`. To add a modifier or to leave one out, click it on the **Modifiers** tab.

### The columns

In the table, IR is Item Rarity, PS is Pack Size, MR is Monster Rarity, ME is Monster Effectiveness and DC is Waystone Drop Chance. The columns of a tablet are its uses and its modifiers: point at a column to see its name, and at a line to see everything that tablet has.

## Settings

| Tab | What can be changed |
| --- | --- |
| Search | league, kind and age of the listings, your account (to skip your own listings), whether weaker items are accepted and how weak, comparing 8-modifier waystones and corrupted items only with their own kind, comparing the uses of tablets, the values too small to matter, the modifiers you have marked |
| Pricing | quick, balanced or patient price, preferred currency, undercut, number of sellers, bait detection |
| Panel | three themes, size, opacity, compact list, prices over the items and the kinds of your stash tabs |
| Hotkeys | add an item, show or hide, open the trade site, clear the list, restoring the clipboard |
| Proxies | the addresses searches are sent from; changes on this tab take effect at once |

They are stored in `settings.json` next to the program.

## Limitations

- These are the prices people **ask**, not the prices items were sold for. Individual modifiers of waystones, such as dangerous ones, do not affect the price.
- A modifier of tablets that was added to the game after this version is marked **not on trade** and is not compared. A new unique tablet is compared with all the unique ones of its type, and the details say so.
- The trade site limits the number of searches, and the limit is shared with everything else on your IP address, including Exiled Exchange 2 and your browser. The program keeps a reserve and waits when it has to, so a big stash tab takes a while. Point at the status at the bottom of the panel to see how much of the limit is used. [Proxies](#proxies) have limits of their own.
- The trade site has no official API for third-party programs. Other price checkers work in the same way, but GGG may change that.
- There is deliberately no automatic scan of the inventory: the rules of GGG allow one action for one key press.
- Items are recognised in all ten languages of the game client. The trade site searched is always the international one.

## Building

You need Rust 1.88 or newer. The `msvc` toolchain also needs the Visual Studio C++ Build Tools, and the `gnu` one needs nothing else. This puts `waystone-pricer.exe` into the project folder:

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
```

Tests: `cargo test`. With the `windows-gnu` toolchain, run `build.ps1` once first and add `target\dlltool\release` to `PATH`.

| Path | What it does |
| --- | --- |
| `src/item/` | reads the copied text of an item; every kind of items has its rules in a file of its own. `tablets.txt` has the types and modifiers of tablets in every language, and `examples/tablet_data.rs` writes it |
| `src/net/` | the own connection and the proxies, the limit of each |
| `src/trade/` | requests to the trade site, currency rates, pictures; the rest of the program knows only the `Market` trait |
| `src/pricing/` | the search conditions (`query.rs`), the price (`estimate.rs`), and as few searches as possible (`engine.rs`) |
| `src/app/` | the list of items (`state.rs`), how the threads share it and notice its changes (`shared.rs`, `watched.rs`), and the thread that prices the items (`worker.rs`) |
| `src/marks/` | which cell of the inventory or the stash holds which item (`board.rs`), what is open, concluded from keys and clicks (`tracker.rs`), the shop told from the stash (`window.rs`), and what a press of the hotkey is answered with (`reply.rs`) |
| `src/settings/` | everything the player can choose, and `settings.json` |
| `src/win/` | hotkeys, clipboard, the windows over the game |
| `src/ui/` | the interface |
| `examples/` | pricing from files, pictures of the panel, a check of the hotkeys without the game, and `bench.rs`, which measures the speed |

To add another kind of items, write its rules in `src/item/` and add it to `Kind`. The compiler points at most of what has to be drawn for it, and the comment at the top of `src/item/mod.rs` lists what else knows only waystones and tablets.

The Exo 2 font is distributed under the OFL (`assets/OFL.txt`). What comes from Exiled Exchange 2 is listed in `NOTICE.txt`. The pictures of the currencies and tablets belong to Grinding Gear Games; the program does not contain them, but loads them from the server of the game once and keeps them in the folder `pictures` next to it.
