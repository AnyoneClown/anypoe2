# Waystone Pricer

Tells you what to ask for your Path of Exile 2 waystones. The panel stands over the game next to your inventory, like the one of [Exiled Exchange 2](https://github.com/kvan7/Exiled-Exchange-2), but it is made for waystones only: point at one after another, and the whole tab is priced in one list.

| The list and the details | Dangerous modifiers | Settings | Proxies |
| --- | --- | --- | --- |
| ![A list of priced waystones with the details of the selected one](docs/panel.png) | ![The modifiers of a waystone, one of them marked as dangerous](docs/modifiers.png) | ![The panel settings](docs/settings.png) | ![The own connection and five proxies, one of them at its limit](docs/proxies.png) |

## How to use it

1. Set the game to **Windowed Fullscreen**. The panel cannot appear over the game in Fullscreen mode.
2. Start `waystone-pricer.exe` (see [Building](#building)). The current league is selected automatically; another one, including a private league, can be set in the settings.
3. Open your inventory or stash, point at a waystone and press **Ctrl+Q**. The waystone appears in the list, and its price follows as soon as the listings arrive. The price is also written [over the waystone itself](#prices-over-the-waystones).
4. Go on with the other waystones. There is no need to wait: they form a queue, and the newest one is priced first.

**Ctrl+Shift+Q** hides and shows the panel together with the prices over the waystones. Hotkeys only work while the game is the active window, and all of them can be changed.

If the game runs as administrator, start this program as administrator too.

### In the panel

- Click a waystone to see its details. Middle-click removes it; **Undo** at the bottom of the panel brings it back.
- The buttons at the top choose which properties are compared. If some prices were found with other conditions, **Reprice** lights up. It also searches again for prices older than 10 minutes and for those that were not found.
- In the details, the five tiles set how much of each property a listing must have: `−` and `+` move the limit, a click switches it off. **Search with these limits** applies them to this waystone only.
- **Note** copies the price as `~b/o 35 chaos`, ready to paste into the price field of the item. **Trade** opens the same search on the trade site.
- On the **Modifiers** tab, click a modifier you do not want to run. From then on every waystone with it gets a warning sign.
- Drag the panel by its title to move it. To place it lower, first reduce its height in the settings, on the **Panel** tab.

### Prices over the waystones

![Waystones in an inventory, each with a frame, its price and the picture of the currency](docs/inventory.png)

Every waystone you price in your inventory or in the stash gets a frame with the price to list it for, so you can put them up for sale one after another without looking at the list. Clicks go through to the game.

| Frame | Meaning |
| --- | --- |
| golden | the price; `~` in front of it means that it is a guess, or the price of weaker waystones |
| grey, `…` | still being searched for |
| red, `?` | no price was found |
| green | the waystone you have just clicked in the inventory: its price stays for 20 seconds, while you type it into the price dialog |

The tabs of the stash have different cells, so choose the kind of your tab on the **Panel** tab of the settings: **Waystone**, **Normal** or **Quad**, and whether it is in a folder. If the frames are not over their waystones, correct this and they move to the right places; a waystone that got no frame has to be priced once more. Only your own inventory and stash are supported, not the window of a merchant.

The program never looks at the screen, so it concludes what is open from your keys and clicks. It looks at them only while there are prices to show, or until the stash in which you have priced something is closed:

- **I** and Escape hide the prices. **I**, the next waystone you price, or Ctrl+click on one that has a price shows those in the inventory again. If you open the inventory with another key, set it on the **Panel** tab.
- A click above the cells of the stash or on the list of its tabs, an arrow key, or the wheel over the names of the tabs hides the prices of the stash, because it now shows another tab. When you come back to a tab or open the stash again, press the hotkey on one of its priced waystones, and all its prices return. This takes no new search while the price is fresh. A waystone you have clicked or changed in the meantime has to be priced again.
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

The program looks on the trade site for waystones of the same tier that are not worse than yours in any notable property. This matters: with a few percent less there are often thousands of far cheaper ones. Waystone Drop Chance is not compared until you turn it on with its button at the top.

If fewer than three sellers have such waystones, weaker ones are accepted: first with at least 90% of every property, then 75%, then 60%. The price is then marked as **Likely more**, because yours is better than those it was compared with, unless an equal one is for sale for no more than that. The details show what the sellers of equal ones ask, if there are any.

The suggested price is the middle of the five cheapest listings, one for each seller. One or two listings after which the price more than doubles are considered bait: they are crossed out and do not affect the price. Three are left out only if the next price is more than four times higher.

| Bars | Meaning |
| --- | --- |
| three, green | enough sellers of waystones that are not worse, with close prices |
| two, yellow | the prices differ, or the waystones compared are a little weaker |
| one, red | few listings, very different prices or much weaker waystones: check it yourself with **Trade** |

In the table, IR is Item Rarity, PS is Pack Size, MR is Monster Rarity, ME is Monster Effectiveness and DC is Waystone Drop Chance.

## Settings

| Tab | What can be changed |
| --- | --- |
| Search | league, kind and age of the listings, your account (to skip your own listings), whether weaker waystones are accepted and how weak, comparing 8-modifier and corrupted waystones only with their own kind, the values too small to matter |
| Pricing | quick, balanced or patient price, preferred currency, undercut, number of sellers, bait detection |
| Panel | three themes, size, opacity, compact list, position, height, prices over the waystones, when to show and hide |
| Hotkeys | add a waystone, show or hide, open the trade site, clear the list, restoring the clipboard |
| Proxies | the addresses searches are sent from; changes on this tab take effect at once |

They are stored in `settings.json` next to the program.

## Limitations

- These are the prices people **ask**, not the prices waystones were sold for. Individual modifiers, such as dangerous ones, do not affect the price.
- The trade site limits the number of searches, and the limit is shared with everything else on your IP address, including Exiled Exchange 2 and your browser. The program keeps a reserve and waits when it has to, so a big stash tab takes a while. Point at the status above the sorting buttons to see how much of the limit is used. [Proxies](#proxies) have limits of their own.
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
| `src/parser.rs` | reads the copied text of an item |
| `src/trade.rs`, `src/rates.rs` | requests to the trade site, currency rates |
| `src/connection.rs`, `src/ratelimit.rs` | the own connection and the proxies, the limit of each |
| `src/pricing.rs` | the search conditions and the price |
| `src/app.rs` | the list of waystones and the queue |
| `src/marks.rs` | which cell of the inventory or the stash holds which waystone |
| `src/win/` | hotkeys, clipboard, the windows over the game |
| `src/ui/` | the interface |
| `examples/` | pricing from files, pictures of the panel, a check of the hotkeys without the game |

The Exo 2 font is distributed under the OFL (`assets/OFL.txt`). What comes from Exiled Exchange 2 is listed in `NOTICE.txt`. The pictures of the currencies belong to Grinding Gear Games; the program does not contain them, but loads them from the server of the game.
