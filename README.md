# Waystone Pricer

Tells you what to ask for your Path of Exile 2 waystones and tablets, and what your currency, omens and runes are worth. The panel stands over the game next to your inventory, like the one of [Exiled Exchange 2](https://github.com/kvan7/Exiled-Exchange-2), but it is made for whole tabs: point at one after another, and everything is priced in one list.

| Tablets | Waystones | Dangerous modifiers | Settings | Proxies |
| --- | --- | --- | --- | --- |
| ![Tablets of several types in the list, and a rare Breach Tablet with its uses and modifiers](docs/tablets.png) | ![A list of priced waystones with the details of the selected one](docs/panel.png) | ![The modifiers of a waystone, one of them marked as dangerous](docs/modifiers.png) | ![The panel settings](docs/settings.png) | ![The own connection and five proxies, one of them at its limit](docs/proxies.png) |

## Installing

Take `waystone-pricer-setup.exe` from the [latest release](https://github.com/AnyoneClown/anypoe2/releases/latest) and start it. It installs the program for you only, so Windows does not ask for administrator rights. The setup is not signed, so Windows may say that it does not know it: **More info**, then **Run anyway**.

When there is a newer version, the panel says so at the bottom. A click on **Update** loads it, closes the program and starts the new one; your settings and your list stay. Nothing is updated without that click. If you already use a copy without the setup, close it and move its `settings.json` to `%LOCALAPPDATA%\Programs\Waystone Pricer`, where the setup puts the program.

`waystone-pricer.exe` in the release is the program alone: it works from any folder, but does not update itself.

## How to use it

1. Set the game to **Windowed Fullscreen**. The panel cannot appear over the game in Fullscreen mode.
2. [Install](#installing) the program and start it. The current league is selected automatically; another one, including a private league, can be set in the settings.
3. Open your inventory or stash, point at a waystone, a tablet or a [stack of currency](#currency-omens-and-runes) and press **Ctrl+Q**. The item goes on top of the list, and its price follows as soon as the listings arrive. The price is also written [over the item itself](#prices-over-the-items).
4. Go on with the others. There is no need to wait: they form a queue, several are priced at the same time, and the newest one comes first.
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
- The list and its prices are still there after a restart. They are kept in `list.json` next to the program.
- Drag the panel by its title to move it. It always reaches down to the lower edge of the game, so it gets shorter when you drag it down. Drop it near its usual place beside the inventory, and it goes back there.

### Prices over the items

![Waystones in an inventory, each with a frame, its price and the picture of the currency](docs/inventory.png)

Everything you price in your inventory, in the stash or in your shop gets a frame with the price to list it for, so you can put the items up for sale one after another without looking at the list. Clicks go through to the game.

| Frame | Meaning |
| --- | --- |
| golden | the price; `~` in front of it means that it is a guess, or the price of weaker items |
| with a red triangle | the item has a modifier you have marked as dangerous |
| grey, `…` | still being searched for |
| red, `?` | no price was found |
| green | the item you have just clicked in the inventory: its price stays for 20 seconds, while you type it into the price dialog |

Where there are no cells to write over, the price appears beside the cursor for a few seconds. So does the reason if nothing was copied. [Currency](#currency-omens-and-runes) gets a card of its own there.

The tabs of the stash have different cells, so choose on the **Panel** tab of the settings in which one you keep the waystones and in which one the tablets: **Waystone** (only for waystones), **Normal** or **Quad**, and whether it is in a folder. If the frames are not over their items, correct this and they move to the right places; an item that got no frame has to be priced once more.

The shop of the merchant who sells your items opens in the place of the stash, but its cells are not those of the special tabs. The program recognises it by the items: what is for sale is copied together with its price. An item in the stash may have a price too, so the program also compares where the cursor stands in the cells of both. Point at the middle of the items: if the first one was misjudged, the next ones correct it and its frame moves. If you sell from tabs of the stash, turn off **Listed items are in the shop**. An item without a price gets its frame in the shop only while the program knows that the shop is open, so begin with one that has a price.

The program never looks at the screen, so it concludes what is open from your keys and clicks. It looks at them only while there are prices to show, or until the stash in which you have priced something is closed:

- **I** and Escape hide the prices. **I**, the next item you price, or Ctrl+click on one that has a price shows those in the inventory again. If you open the inventory with another key, set it on the **Panel** tab.
- A click above the cells of the stash or the shop, or on the list of the tabs, an arrow key, or the wheel over the names of the tabs hides the prices of the stash, because it now shows another tab. When you come back to a tab or open the stash again, press the hotkey on one of its priced items, and all its prices return. Only an item with modifiers tells which tab it is: plain ones and unique tablets often read the same. This takes no new search while the price is fresh. An item you have clicked or changed in the meantime has to be priced again.
- After you have priced something in the stash, a click into the world, W, A, S, D or Space hides everything, because the game closes the stash and the inventory when you walk away.
- Letters do not count while you write in the chat or search the stash.

If the two ever get out of step, Escape closes both. With a controller everything is in another place, so switch the prices off on the **Panel** tab.

### Currency, omens and runes

![Stacks in the currency tab with their prices, and beside the cursor a card: what the whole stack is worth, what one is, and how sure that is](docs/currency-tab.png)

What is traded in the currency exchange of the game is priced as well: currency, omens, runes, soul cores, essences, uncut gems, fragments and more, over 600 things. Press **Ctrl+Q** on a stack, and a card beside the cursor tells what all of it is worth, what one is worth, how sure that is and which currency brings you the most, if it makes a difference. It stays while the cursor is on the stack, for up to 20 seconds.

After that the price of the whole stack stays on it, in your inventory and in the currency tab, so you can price one stack after another and compare them. Its frame in the inventory is the same as [that of any item](#prices-over-the-items). The currency tab has cells of many sizes, so there the price hangs where you pressed the key: point at the middle of the stack. It goes away when you take or use the stack, open another tab, click a button of the tab or an empty place in it, send something to the stash or leave it. A price that may be wrong is not kept, so press the key again when you come back.

![The details of a stack of omens in the panel: its price, and what every currency brings for it](docs/currency.png)

Press the key once more while the price is there to open the details. They tell what you get for the stack in every currency, by how much the others are worse than the **best** one, and how many were exchanged.

These are not asked prices but what was really paid, from the history that GGG publishes every hour. It takes no searches, so you can price as many stacks as you like. What was exchanged only a few times in the last hour is looked for in up to twelve hours.

### My shop

![Waystones and tablets for sale, with a word about every price](docs/shop.png)

The label at the top of the panel opens your shop. Write your account on the **Search** tab of the settings first, and click **Check**: the program finds all waystones and tablets you have for sale and compares their prices with similar listings.

| Word | Meaning |
| --- | --- |
| Too cheap | you ask less than 70% of the suggested price |
| Too dear | you ask more than 140% of it |
| Not sold for 4 days | the price is right, but nobody has bought it for three days or longer |
| Hard to compare | there are too few similar listings to tell |

Click a row to open the similar listings on the trade site. Checking takes only the searches that your list does not need, about five items a minute: a shop with a hundred of them takes some twenty minutes. You can go on pricing in the meantime.

**Sales** collects what was for sale at one check and is gone at the next one. Trade does not tell whether it was sold or you have taken it off, so remove what you have not sold with the cross. The sum is that of the last 7 days. The more often you check, the more exactly you know when something was sold. Trade shows the 50 dearest waystones and the 50 dearest tablets of an account; what does not fit is counted below the list.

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

The tab shows for every address how many searches it has used, whether its limit is reached and when it will be free again. Each search goes to the address that has been used the least, and none of them goes over its own limit. For this, every line needs an IP address of its own: two that lead to the same one do not know of each other. A proxy that does not answer, or that trade does not let in, is left out and checked again later. Your own connection can be switched off.

> [!WARNING]
> The [terms of use](https://www.pathofexile.com/legal/terms-of-use-and-privacy-policy) of Grinding Gear Games forbid getting around the limits of their website. They do not mention proxies, but this may well be seen as that, so using them is your own risk. Without proxies on the list, nothing of this is used.

Logins and links are kept as plain text in `settings.json`. Do not share this file.

## Where the price comes from

The program looks on the trade site for items that are not worse than yours in anything that counts. This matters: with a few percent less there are often thousands of far cheaper ones.

- **Waystones** are compared with those of the same tier by their notable properties. Waystone Drop Chance is not compared until you turn it on with its button at the top.
- **Tablets** are compared with those of the same type that have the [modifiers players pay for](#what-matters-on-a-tablet), with values that are not worse, and as many uses left. The other modifiers do not change the price, and a search for all of them finds hardly anything. Less is better for some values, such as a cost. A unique tablet is compared only with the same one, and one that is not identified with others of its type and rarity.

If fewer than three sellers have such items, weaker ones are accepted: first with at least 90% of every value, then 75%, then 60%. With a tablet, what only adds to its price goes first: one of these modifiers may be missing, then all of them, and only then the values are lowered to 75%. The details say this as **With 2 of 3 modifiers**. The key modifiers are never missing, because the cheapest tablets are the ones without them.

The price is then marked as **Likely more**, because yours is better than those it was compared with, unless an equal one is for sale for no more than that. The details show what the sellers of equal ones ask, if there are any.

The suggested price is the middle of the five cheapest listings, one for each seller. When an item that is not worse than yours could be bought with one click for two days or longer and nobody has done it, nobody pays that much: the suggested price is then a tenth below it, and the details say **Sells slowly**. One or two listings after which the price more than doubles are considered bait: they are crossed out and do not affect the price. Three are left out only if the next price is more than four times higher.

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

This is what players wanted in December 2026: the prices on trade were compared with the [guide of Maxroll](https://maxroll.gg/poe2/currency/tablet-farming-strategy), and Delirium and Overseer are the least certain. The table is in `crates/item/src/worth.rs`. To add a modifier or to leave one out, click it on the **Modifiers** tab.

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

- For waystones and tablets these are the prices people **ask**, not the prices they were sold for. Individual modifiers of waystones, such as dangerous ones, do not affect the price.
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

`tools\setup-exe.ps1` also builds the setup, and needs [Inno Setup 6](https://jrsoftware.org/isinfo.php) for it. A release is made by GitHub when a tag with the version of `Cargo.toml` is pushed, such as `v0.5.0`.

`check.ps1` checks the code like CI does. [AGENTS.md](AGENTS.md) tells where everything is, what must stay true, and how several people or agents can work on it at the same time. To add another kind of items, begin with the comment at the top of `crates/item/src/lib.rs`.

The Exo 2 font is distributed under the OFL (`crates/paint/assets/OFL.txt`). What comes from Exiled Exchange 2 is listed in `NOTICE.txt`. The pictures of the currencies, tablets and everything else belong to Grinding Gear Games; the program does not contain them, but loads each of them from the server of the game once and keeps it in the folder `pictures` next to it.
