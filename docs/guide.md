# The guide to Waystone Pricer

Everything the program does, for players. The [README](../README.md) shows it in short, and [AGENTS.md](../AGENTS.md) is for whoever changes the code.

- [Installing and updating](#installing-and-updating)
- [Pricing items](#pricing-items)
- [The panel](#the-panel)
- [Prices over the items](#prices-over-the-items): [tabs of the stash](#tabs-of-the-stash), [items in the shop](#items-in-the-shop), [when they hide and come back](#when-they-hide-and-come-back)
- [Rare items](#rare-items): [unique items](#unique-items)
- [Currency, omens and runes](#currency-omens-and-runes)
- [One currency on many items](#one-currency-on-many-items)
- [Boss keys, trials and wombgifts](#boss-keys-trials-and-wombgifts)
- [My shop](#my-shop)
- [Regex for the stash](#regex-for-the-stash)
- [My maps](#my-maps): [the clock](#the-clock)
- [Experience](#experience)
- [Proxies](#proxies)
- [Where the price comes from](#where-the-price-comes-from): [how sure it is](#how-sure-it-is), [what matters on a tablet](#what-matters-on-a-tablet)
- [Settings](#settings)
- [Limitations](#limitations)

## Installing and updating

Take `waystone-pricer-setup.exe` from the [latest release](https://github.com/AnyoneClown/anypoe2/releases/latest) and start it. It installs the program for you only, so Windows does not ask for administrator rights. The setup is not signed, so Windows may say that it does not know it: **More info**, then **Run anyway**.

When there is a newer version, the panel says so below the list, and the icon beside the clock says it in its hint and its menu. A click on **Update** in the panel loads it, closes the program and starts the new one in the background; your settings and your list stay. Nothing is updated without that click. If the update fails, the version you have comes back and says so until you click **OK**. If you already use a copy without the setup, close it and move its `settings.json` to `%LOCALAPPDATA%\Programs\Waystone Pricer`, where the setup puts the program.

`waystone-pricer.exe` in the release is the program alone: it works from any folder, but does not update itself.

## Pricing items

1. Set the game to **Windowed Fullscreen**. The panel cannot appear over the game in Fullscreen mode.
2. [Install](#installing-and-updating) the program and start it. The current league is selected automatically; another one, including a private league, can be set in the settings. When a league ends while the program is open, it goes on in the current one within an hour, and the panel says so until you click **OK**. Whoever played hardcore goes on in hardcore. If there is no new league yet, the program compares in Standard or Hardcore until one begins, unless you choose a league yourself.
3. Open your inventory or stash, point at a waystone, a tablet, a [stack of currency](#currency-omens-and-runes) or a [boss key](#boss-keys-trials-and-wombgifts) and press **Ctrl+Q**. On a [rare](#rare-items) or [unique item](#unique-items) you first see what is searched for, and click **Search**. The item goes on top of the list, and its price follows as soon as the listings arrive. The price is also written [over the item itself](#prices-over-the-items).
4. Go on with the others: press **Ctrl+Q** on each, or [hold it](#many-items-at-once) and move the cursor over them. There is no need to wait: they form a queue, several are priced at the same time, and the newest one comes first.
5. To know more about an item whose price you see, press **Ctrl+Q** on it once more. This opens its details in the panel.

**Ctrl+Shift+E** tells what the waystones and tablets you have priced in your inventory are [worth together](#the-whole-inventory).

**Ctrl+Shift+Q** hides and shows the panel together with the prices over the items. A hidden panel stays hidden: the next **Ctrl+Q** brings back only the prices, and a second one on the same item brings back the panel too. Hotkeys only work while the game is the active window, and all of them can be changed.

The program works in the background and has no button on the taskbar. Outside the game you find it as an icon beside the clock, sometimes behind the small arrow there: a click on it shows the panel, also when it lies behind another window, and hides it when you can see it. With a right click you can also close the program. Starting the program again shows the panel too.

It also starts in the background, and everything works before you have opened the panel: **Ctrl+Q** writes the prices over the items at once. The panel opens by itself only at the very first start, and when there is something you must not miss, such as a damaged file or an update that has failed.

If the game runs as administrator, start this program as administrator too.

## The panel

<img src="panel.png" width="300" alt="A list of priced waystones with the details of the selected one"> <img src="modifiers.png" width="300" alt="The modifiers of a waystone, one of them marked as dangerous">

The tabs at the top lead to the five pages: **Prices**, [**Shop**](#my-shop), [**Maps**](#my-maps), [**XP**](#experience) and [**Regex**](#regex-for-the-stash). Below every name is what is going on there, such as how many prices in your shop need a change or how many maps are left to your next level. A dot marks a page you have not opened yet. Every page stays as you left it, and the cross leads back to the prices.

- Click an item to see its details. They stay open for the items that follow, until you close them. Middle-click removes an item; **Undo** at the bottom of the panel brings it back.
- New items go on top, and nothing else in the list moves by itself. **Sort** puts waystones of the same tier and tablets of the same type together, the dearest first.
- The row of a tablet begins with the modifiers [players pay for](#what-matters-on-a-tablet). Point at a line that is cut to read all of it.
- The buttons above the list choose which properties of waystones are compared. If some prices were found with other conditions, **Reprice** lights up. It also searches again for prices older than 10 minutes and for items whose search has failed. An item you press **Ctrl+Q** on in the meantime comes before all of these. In the details, a click on **outdated** or on the age of an old price does the same for one item.
- In the details, the tiles set what a listing must have: `−` and `+` move the limit, a click switches it off. **Search again** applies them to this item only, and every limit that is on must then be met.
- **Note** copies the price as `~b/o 35 chaos`, ready to paste into the price field of the item. **Trade** opens the same search on the trade site.
- On the **Modifiers** tab of a waystone, click a modifier you do not want to run. From then on every waystone with it gets a warning sign.
- On the **Modifiers** tab of a tablet, those [nobody pays for](#what-matters-on-a-tablet) are marked **left out**. Click one to add it to the search for every tablet, or click another one to leave it out as well. The **Search** tab of the settings lists what you have changed and takes it back.
- The list and its prices are still there after a restart. They are kept in `list.json` next to the program, together with your shop and the experience you have looked at.
- Drag the panel by its title to move it. It always reaches down to the lower edge of the game, so it gets shorter when you drag it down. In a short panel the limits scroll together with the listings. Drop it near its usual place beside the inventory, and it goes back there.

In the table of listings, IR is Item Rarity, PS is Pack Size, MR is Monster Rarity, ME is Monster Effectiveness and DC is Waystone Drop Chance. The columns of a tablet are its uses and its modifiers: point at a column to see its name, and at a line to see everything that tablet has.

## Prices over the items

![Waystones and tablets in an inventory, each with a frame, its price and the picture of the currency](inventory.png)

Everything you price in your inventory, in the stash or in your shop gets a frame with the price to list it for, so you can put the items up for sale one after another without looking at the list. Clicks go through to the game.

| Frame | Meaning |
| --- | --- |
| golden | the price; `~` in front of it means that it is a guess, or the price of weaker items. In the other two themes the frame is blue or teal, and yellow with `~` |
| with a red triangle | the item has a modifier you have marked as dangerous |
| grey, `…` | still being searched for |
| red, `?` | no price was found |
| green | the item you have just clicked in the inventory: its price stays for 20 seconds, while you type it into the price dialog. If you send it to a tab of the stash where you have priced something, the price goes away at once, unless you sell from there |

### Many items at once

Hold **Ctrl+Q** and move the cursor over the waystones, tablets and stacks in your inventory or in a tab of the stash: each of them is copied and gets its price, as if you had pressed the key on it. About eight cells in a second are not too fast, so a row of the inventory takes a second and a half. If you were quicker and an item was left out, move over it again. Those that have been copied already are left alone until you release the key.

While you go over the items, no details open and stacks of currency get no card, so that nothing is in the way. Only when you stop on a stack in the stash does its card come. A hotkey with Shift or Alt cannot be held like this: it prices one item for each press.

Where there are no cells to write over, the price appears beside the cursor for a few seconds. So does the reason if nothing was copied. [Currency](#currency-omens-and-runes) gets a card of its own there.

### The whole inventory

Press **Ctrl+Shift+E** anywhere in the game, and a card beside the cursor adds up your inventory: what all of it is worth, how much of that the waystones make up and how much the tablets, and whether some of them still wait for a price, have none or have only a guess. If some prices are still on their way, the sum grows as they come. The card goes away by itself.

It counts what you have priced there with **Ctrl+Q**, because the program [cannot look into the inventory](#limitations) by itself. So go over the items first, with a press for each or with the key [held](#many-items-at-once), and there is no need to wait for the prices. An item does not count any more when you have clicked it, to sell it, to change it or to put it away, and stacks of currency and boss keys never do. The key only adds up the prices that are known and takes no searches; **Reprice** in the panel looks for newer ones. After a restart of the program or the game press **Ctrl+Q** on the items again: those whose prices are still fresh have them at once.

### Tabs of the stash

The tabs of the stash have different cells, so choose on the **Panel** tab of the settings in which one you keep the waystones and in which one the tablets: **Waystone** (only for waystones), **Normal** or **Quad**, and whether it is in a folder. If the frames are not over their items, correct this and they move to the right places; an item that got no frame has to be priced once more.

### Items in the shop

The shop of the merchant who sells your items opens in the place of the stash, but its cells are not those of the special tabs. The program recognises it by the items: what is for sale is copied together with its price. An item in the stash may have a price too, so the program also compares where the cursor stands in the cells of both. Point at the middle of the items: if the first one was misjudged, the next ones correct it and its frame moves. If you sell from tabs of the stash, turn off **Listed items are in the shop**. An item without a price gets its frame in the shop only while the program knows that the shop is open, so begin with one that has a price.

### When they hide and come back

The program does not look at the screen for this, so it concludes what is open from your keys and clicks. It looks at them only while there are prices to show, or until the stash in which you have priced something is closed. Which keys these are it reads from the settings of the game, so if you have chosen others there, there is nothing to do here:

- **I**, Escape, the key that closes all panels, which is Space, and the red cross of the inventory hide the prices. So does another area, a second or two after you have left the last one. **I**, the next item you price, or Ctrl+click on one that has a price shows those in the inventory again. In a map, a tower, a trial or the arena of a boss such a click is only a skill.
- The stash and the merchants open the inventory without a key, and the program does not notice that. So outside of maps a click where an item lies takes its price away even while the prices are hidden, but not the first click after you have closed everything: that one was on no item. Press the hotkey on it again: this takes no new search while the price is fresh.
- A click above the cells of the stash or the shop, or on the list of the tabs, an arrow key, or the wheel over the names of the tabs hides the prices of the stash, because it now shows another tab. When you come back to a tab or open the stash again, press the hotkey on one of its priced items, and all its prices return. Only an item with modifiers tells which tab it is: plain ones and unique tablets often read the same. This takes no new search while the price is fresh. An item you have clicked or changed in the meantime has to be priced again.
- After you have priced something in the stash, a click into the world or a key that moves your character hides everything, because the game closes the stash and the inventory when you walk away.
- Letters and Space do not count while you write in the chat or search the stash.

If the two ever get out of step, Escape or Space closes both. With a controller everything is in another place, so switch the prices off on the **Panel** tab.

## Rare items

<img src="rare.png" width="300" alt="The popup of a crossbow: its picture, its damage and its modifiers with their limits, the damage chosen"> <img src="rare-found.png" width="300" alt="The same for boots, and below it what the sellers of similar ones ask">

Press **Ctrl+Q** on a rare, magic or normal ring, weapon, piece of armour, jewel, charm, flask or relic, and a popup opens with everything it has. It looks and works like the price check of [Exiled Exchange 2](https://github.com/kvan7/Exiled-Exchange-2). What buyers usually look for is chosen already. Change that if you know better, then click **Search**. Nothing is asked of trade before that.

The popup takes the place of the panel. **Esc** or **×** closes it, and then everything is as it was before: if the panel was hidden, it hides again, unless you have opened it yourself since then. While the popup is open, Esc closes only that, and your stash and inventory stay open. A click on the item in the list opens the popup once more, and the next item you press the key on takes its place.

### What a similar one must have

- **A click on the words** chooses a row or takes it back. The fields beside it hold the least and the most a similar one may have. Click into a field to type a number, turn the wheel over it or press the arrows. A right click empties it, and with both of them empty it is enough that the modifier is there. **Enter** searches.
- The least is at first about 10% below what your item has, but not below the lowest roll of the same tier. How much below is set on the **Search** tab of the settings, under **How much of every value they need**.
- **pseudo** marks a sum of several modifiers, such as all elemental resistances: buyers seldom care which of them a ring has. Other marks tell where a modifier comes from: **explicit**, **implicit**, **augment** (a rune), **fractured**, **desecrated** and so on. **Tier 1** is the best one.
- Damage and defences are counted as on trade: with the quality the item gets once somebody uses it, unless it is corrupted. **Q 20%** stands beside such a row. Of a modifier with two numbers, such as **Adds 54 to 94 Physical Damage**, trade counts the average. Below the elemental damage of a weapon you can ask for one element alone.
- **Hidden** shows the rows that hardly ever matter or are a part of another one. Point at the crossed eye to read why. An **empty modifier** is there too: it asks for items with room for one more.
- **Mods** lets you see what a row is made of when you point at it, with the names and the tiers of the modifiers.
- **Collapse** folds all rows up. A click on **5 of 7, stats** brings them back.

At the top, a click on **Category: Boots** asks for the same type instead of the whole class, and one on **Not Corrupted** lets corrupted ones in as well: where **Corrupted** stands, both are found. Only magic jewels are never mixed. The item level, the sockets and the quality are chosen like a row, with a number of their own. If an item is worth something as a base to craft on, there is a second tab, **Base item**: it asks for the same type with the item level and with what was fractured on it.

Your choice is remembered for every class of items. If you leave out the armour on one pair of boots or add the rarity, the same is so on the next pair. **Search** is still yours to click. You can look at other items before you search: what you have chosen is still there when you come back.

### Unique items

**Ctrl+Q** on a unique item opens the same popup, and it is searched for by its name and its type, in whatever language you play. Both stand at the top: many have a plain type and a **Runeforged** one, and only that of yours is found. The rows ask only about what differs from one to another:

- A modifier that every one of them has with the same value is under **Hidden**, and so are the runes, because the buyer can replace them. If no more than three rows are left, all of them are chosen; otherwise at most what nearly always matters is, such as a total of life or resistances, and you choose the rest. With **Stats ignored** you see what any of them costs.
- The least is about 10% of the possible range below what yours has, and exactly what yours has if it could not be better. A whole number goes down by at least one, so if it can only be 1 to 3, a 2 finds all of them: raise the least when that matters to you. The number in a timeless jewel has to be the same, because another one makes it another jewel.
- **variant** marks what is chosen from many for each of them, such as the passive skills of Megalomaniac or the legacies of Mageblood, and **mutated** what the Vaal have changed.
- An unidentified one does not tell its name. It is compared with other unidentified unique ones of its type, and the popup says so. These may be something else, so look at the picture in the game first.
- A name that is newer than your version of the program is asked for as the game writes it, if you play in English. In another language the item is compared with the other unique ones of its type, and the popup says that too.

What you choose on a unique item is not remembered for others, and nothing you have chosen on rare items changes it.

### What the others ask

After the search the listings take the place of the button, the cheapest first, and one for every seller. Another currency is also told in Exalted or Divine Orbs. Point at a listing to see its item. A dot tells that the seller has to be there: green is online, yellow is away, red is offline. **You** marks your own listing, **?** a price that was set for a whole tab and not for the item, and **× 3** a seller who has at least three like it and asks this for one of them. **in demand** is a mark of the trade site for what many players want.

- **Instant** opens the terms: who sells it, how long ago it was listed, and for which currency. A click there searches at once. Point at the button to see what is chosen; it is yellow while only new listings or certain currencies are looked for.
- Change a row, and the listings make way for **Search**. Change it back, and they return. If trade cannot be asked again, the older ones stay below the message.
- When you press **Ctrl+Q** on the item again, its listings are still there. After 10 minutes a click on **Search again** brings newer ones. The press alone searches for nothing.
- **Trade** opens the same search in the browser, and the buttons at the bottom what other sites know about the item: **wiki**, **poedb**, the loot filter of FilterBlade, and **CoE**, Craft of Exile.

The program suggests no price here: yours may have more than what you have chosen, or less.

There is no frame over such items in the game, and while you [hold the hotkey](#many-items-at-once), they are left out. Cut gems cannot be looked for yet.

## Currency, omens and runes

![Stacks in the currency tab with their prices, and beside the cursor a card: what the whole stack is worth, what one is, how that has changed in seven days, and how sure the price is](currency-tab.png)

What is traded in the currency exchange of the game is priced as well: currency, omens, runes, soul cores, essences, uncut gems, fragments and more, over 600 things. Press **Ctrl+Q** on a stack, and a card beside the cursor tells what all of it is worth, what one is worth, how sure that is and which currency brings you the most, if it makes a difference. It stays while the cursor is on the stack, for up to 20 seconds.

The line on the card is the price of one in the last seven days, and the dot at its end is the price now. Above it stand by how much it has risen or fallen since then, and the lowest and the highest price. Where too few were exchanged the line has a gap, and if that was so most of the time, **few trades** stands there instead of a change that would only be luck. The first time it takes some seconds until the history is there, and the price does not wait for it.

After that the price of the whole stack stays on it, in your inventory and in the currency tab, so you can price one stack after another and compare them. Its frame in the inventory is the same as [that of any item](#prices-over-the-items), and goes away when you use the stack with a right click, or when you send something from the stash that may have joined it. In the stash the frame is the same, in a normal tab and in the special ones, such as those for currency, essences, runes and omens. Which tab is open is concluded from where the stacks lie, so point at the middle of the first one; if a frame is a little beside its cell, it moves into it with the next stacks you price. Whatever else lies in a normal tab may be priced in any order. In a quad tab price a waystone or a tablet first, because the frames are right only after that. Uncut gems get a small plate with the price where you pressed the key. Whenever you rest the cursor on a priced stack in the stash, the card comes back without a press, and it goes as soon as you leave the stack. The price goes away when you take or use the stack, open another tab, click a button of the tab or an empty place in it, send something to the stash or leave it, or when the window of the game moves or changes its size. A price that may be wrong is not kept, so press the key again when you come back.

<img src="currency.png" width="300" alt="The details of a stack of omens in the panel: its price, and what every currency brings for it">

Press the key once more while the price is there to open the details. They tell what you get for the stack in every currency, by how much the others are worse than the **best** one, and how many were exchanged. The exchange gives only whole orbs, so a currency of which your stack does not bring a single one is marked **less than 1** and is never the best.

Others pay for the same thing in Exalted, Divine and Chaos Orbs, and for cheap things that can make a large difference. The price comes from the currency in which the most was paid during the last day, and if possible from one that your stack can bring.

These are not asked prices but what was really paid, from the history that GGG publishes every hour. It takes no searches, so you can price as many stacks as you like. What was exchanged only a few times in the last hour is looked for in up to twelve hours. What is known about the last seven days is kept in `history.json` next to the program: about 9 MB are loaded for it once, and then about 200 KB for every four hours, only when you price something of this kind. You can delete the file at any time. It takes some minutes until an hour that is over appears there. Until then the price comes from the hours before it, and pressing the key again a little later brings the newest one.

## One currency on many items

To craft on a lot of waystones, let a key click for you while you only move the mouse. There is none at first: choose one under **Click while it is held** on the **Hotkeys** tab of the settings. It has to be a function key such as **F6**, alone or with Shift, because the game would take Ctrl or Alt for a part of every click.

1. Right-click the currency, as always, and hold **Shift**.
2. Hold the key too, and move the cursor over the items. The program clicks about ten times in a second, so go over about eight items in that time, not more.
3. Release the key, and the clicks stop.

- **Every click uses the currency again** if the item still takes it. If you stay on one item with Chaos Orbs, several of them are spent on it.
- If you have held Shift, the clicks wait as soon as you release it: without it the game puts the currency away, and the next click would pick the item up. When the currency is used up, release the key too.
- It clicks only where the inventory, a tab of the stash or the shop shows its items. Anywhere else, over the panel, and while you press a button of the mouse yourself it waits, and it goes on when you come back to the items. Once you have priced something in the open tab, it also leaves out the names of the tabs and the buttons above the waystones.
- The program does not see whether the inventory or the stash is open, so hold the key only while it is. The clicks stop when you press a key that closes them or moves your character, press another hotkey of the program or switch to another window. To go on, press the key again.
- The price over an item goes away with the click, in the inventory no later than 20 seconds after it: it was that of the item before.

## Boss keys, trials and wombgifts

Most keys and fragments, such as **Kulemak's Invitation** or the reliquary keys, are exchanged in the game, so their price comes [from there](#currency-omens-and-runes). A few things are sold only on the trade site: **Raven's Reflection**, **The Triskelion Reforged**, **Idol of Estazunti**, the **Barya** and the **Inscribed Ultimatum** of the trials, the **wombgifts**, the runes called **Legacy of** something and some others. Press **Ctrl+Q** on one of them, and the program looks for others with the same name. There is nothing to choose, and the price comes from the listings like that of a waystone.

- Nobody sells some of them with instant buyout. If too few are found that way, the program also looks at sellers who are online and trade in person.
- The sellers ask for one, however many they have. The price of your stack is as many times that, and the row in the list tells both. **Note** copies the price of one.
- **Djinn Barya** and **Inscribed Ultimatum** are compared with those that give at least as many Ascendancy Points.
- In the inventory the price stands over the item. In the stash it appears beside the cursor, because the program does not know in which tab they lie.

## My shop

<img src="shop.png" width="300" alt="Waystones and tablets for sale, with a word about every price">

Write your account on the **Search** tab of the settings first, and click **Check** on the page **Shop**: the program finds all waystones and tablets you have for sale and compares their prices with similar listings.

| Word | Meaning |
| --- | --- |
| Too cheap | you ask less than 70% of the suggested price |
| Too dear | you ask more than 140% of it, and of what the cheapest seller asks |
| Not sold for 4 days | the price is right, but nobody has bought it for three days or longer |
| Hard to compare | there are too few similar listings to tell, or their prices differ too much |

The tab tells how many of them need another price. Point at a row to see its modifiers, or click it for the same details as in the list: **Note** copies the suggested price, and **Trade** opens the similar listings on the trade site. Another click on the row closes them.

Checking takes only the searches that your list does not need: ten items take about a minute, and a shop with a hundred of them takes some twenty minutes, because trade allows only so many searches in five minutes. You can go on pricing in the meantime.

In the game, press the hotkey on one item of a tab of your shop. Everything else in this tab that is too cheap or too dear gets a frame with its new price too, so you can go through the tab and change them. A frame goes away when you confirm the new price with Enter or take the item out. This works for an hour after a check, because later things may lie somewhere else. If no other frames appear, nothing in the tab needs another price, two of your tabs have the same name, or you have moved the item since the check.

**Sales** collects what was for sale at one check and is gone at the next one. What a search does not show any more is asked about once more before it counts as gone. Trade does not tell whether it was sold or you have taken it off, so remove what you have not sold with the cross. **Undo** at the bottom of the panel brings it back. The sum is that of the last 7 days. The more often you check, the more exactly you know when something was sold. Trade shows the 50 dearest waystones and the 50 dearest tablets of an account; what does not fit is counted below the list.

## Regex for the stash

<img src="regex.png" width="300" alt="Four saved regexes, what each of them finds in words, and the first one is copied">

The page **Regex** keeps the texts you use in the search field of the stash, so you do not have to look for them every time. Below the name of each one is what it finds, in words: `"!mage p|imum p" "tier 1[56]"` is **without** mage p or imum p, and **with** tier 1[56]. Point at it to see the text itself.

- Copy a regex, on [poe2.re](https://poe2.re) for example, and press **Paste a regex**, which is called **Paste a new one** later. It is already in the form, so give it a name if you want one, and press Enter or **Save**.
- A click on a saved one copies it. Then click the search field of the stash in the game and press Ctrl+V.
- The pencil changes one or deletes it. **Undo** at the bottom of the panel brings a deleted one back, for some twelve seconds.

The game takes up to 250 characters, and the form counts them. If a quote or a bracket is missing, the form asks you to check them. The program changes nothing in the text, except that several lines become one. Everything is kept in `settings.json`, and **Reset to defaults** leaves it alone.

## My maps

<img src="maps.png" width="260" alt="The maps of a session with their bosses, how long each of them took, and when the player was in them"> <img src="map.png" width="260" alt="What has happened in one map and when, and how the same map went the other times"> <img src="maps-days.png" width="260" alt="The maps and deaths of the last days, how long those of every area level take, and what was in them">

The page **Maps** has every map you have played. They are counted from `Client.txt`, the log that the game writes itself, so there is nothing to start or to stop, and those you have played before you installed the program are there too. Start the game once, and the program knows where the log is. It keeps no copy of the log: if you delete `Client.txt` or make it shorter, the maps, the deaths and the levels that were in it are gone at the next start of the program. Only the experience you have looked at stays.

- **This session** begins with the first map after a break of two hours. When you have not played for so long, the page shows the **Last session** instead, and tells which day it was. At the top is when you were in a map and when you were not, with a red one where you have died, and how long you usually need from one map to the next. Every row tells the boss of the map and what you have met there. The line across its bar is your usual time: half of your maps were quicker, and half were slower.
- **Click a map** to see what has happened in it and when, and how the same map went the other times. Another click closes it.
- **30 days** tells how many maps and deaths every one of the last 14 days had, how long the maps of every area level take you and in how many of them you have died, so you can see which waystones are worth it. A plain waystone of tier 15 has the level 79, and an irradiated map is one level higher. A level with fewer than five maps is left out, unless all of them have so few. Below is the same for the maps with Delirium, a Ritual, an Abyss, a rogue exile or an Azmeri wisp.

What was in a map is known from what its characters say, and from the way down into an abyss. A map may have had more than that: an abyss you have not gone into, or a boss you have not met, leaves nothing in the log.

The log does not tell when a map is finished. So the time is that **in the map**: it goes on until you leave, stands still in the hideout, in other peaceful places such as the Monastery of the Keepers, and when nobody has touched the keyboard for a quarter of an hour, and continues when you come back to the same map. The game tells that nobody is there in a sentence, and the program knows only the English one: in another language the time goes on until you leave the map. Towers, the hardest bosses and other special places are in the list, but not in the number of maps and the usual time.

### The clock

**Ctrl+Shift+T** puts a small clock over the game, where the cursor is, and takes it away again. It shows the time in the map, which map of the session it is and how long one usually takes you. The line below the time is full when the map has taken as long as usual. Two small bars before the time mean that it stands still: you are outside, or nobody has touched the keyboard for a quarter of an hour, which is known only when the game is in English. Clicks go through it to the game. The switch at the bottom of the page does the same, and it comes back where it was.

## Experience

<img src="xp.png" width="300" alt="About how many maps are left to the next level, and how many maps every level before it took">

The page **XP** tells about how many maps are left to your next level, and how many maps, how much time and how many deaths every level before it took. One block is one map. The time to the next level is **with breaks**, as you have played so far; the time every level took is only that in its maps. The levels come from the log, so those of the last 30 days are there from the start. If you play several characters, it is about the one that has got a level or whose experience was read last. What you have gained is told only between two looks at the same character. The log tells them apart by the levels they have reached, in an English game. Otherwise the program goes by the numbers alone: after a change of the character look at the experience once before you play, and the gain begins there.

How much of the level you have is not in the log: the game tells it only over the experience bar, at the lower edge of the screen. Hold the cursor on the bar until the numbers appear and press **Ctrl+Q**. If the panel is over the numbers, hide it first with **Ctrl+Shift+Q**. One look is enough once you have played at least five maps on this level, and the page tells you when it is time for it. Look again after a death, because it takes some of the experience.

<img src="experience.png" width="736" alt="The card with the experience gained since the last look, and the clock with the time in the map">

A card beside the cursor tells at once what was read. From the second look on it tells how much you have gained since the look before it, and how much one map brings.

For this, and for nothing else, the program looks at the screen: it takes one picture of these numbers for your key press, reads it on your computer and forgets it. The game must be in **Windowed Fullscreen**. The smaller the game is, the harder the numbers are to read: in 1080p it often takes more than one try. What cannot be read, or does not agree with itself, is never guessed.

## Proxies

<img src="proxies.png" width="300" alt="The own connection and five proxies, one of them at its limit">

Trade limits the searches from every IP address: about 30 in five minutes. On the **Proxies** tab of the settings you can add more addresses, one on every line:

```text
host:port
host:port:user:password
user:password@host:port
socks5://user:password@host:port
https://example.com/list.txt
```

The last one is a link to a list, which is read again at every start. HTTP, HTTPS, SOCKS4 and SOCKS5 proxies are supported, up to 100 at a time.

The tab shows for every address how many searches it has used, whether its limit is reached and when it will be free again. A part of every limit is kept free for your browser and other programs, so an address waits after 24 of these 30, for example. Each search goes to the address that has been used the least, and none of them goes over its own limit. For this, every line needs an IP address of its own: two that lead to the same one do not know of each other. A proxy that does not answer, or that trade does not let in, is left out and checked again later. If it was your connection that was gone, all of them are checked as soon as it is back. **Check again** checks them at once, and your own connection too if it does not work. Your own connection can be switched off. The bin beside a line removes it with the second click, because nothing brings its login back.

> [!WARNING]
> With proxies you search more often than the trade site lets one address, so using them is your own risk. Without proxies on the list, nothing of this is used.

Logins and links are kept as plain text in `settings.json`. Do not share this file.

## Where the price comes from

The program looks on the trade site for items that are not worse than yours in anything that counts. This matters: with a few percent less there are often thousands of far cheaper ones.

- **Waystones** are compared with those of the same tier by their notable properties. Waystone Drop Chance is not compared until you turn it on with its button at the top. One that is not identified is compared with others of its rarity.
- **Tablets** are compared with those of the same type that have the [modifiers players pay for](#what-matters-on-a-tablet), with values that are not worse, and as many uses left. The other modifiers do not change the price, and a search for all of them finds hardly anything. Less is better for some values, such as a cost. A unique tablet is compared only with the same one, and one that is not identified with others of its type and rarity.

If fewer than three sellers have such items, weaker ones are accepted: first with at least 90% of every value, then 75%, then 60%. With a tablet, what only adds to its price goes first: one of these modifiers may be missing, then all of them, and only then the values are lowered to 75%. The details say this as **With 2 of 3 modifiers**. The key modifiers are never missing, because the cheapest tablets are the ones without them.

The price is then marked as **Likely more**, because yours is better than those it was compared with, unless an equal one is for sale for no more than that. The details show what the sellers of equal ones ask, if there are any.

The trade site counts no more than 10,000 listings, and of so many it shows some that are far from the cheapest. There are that many of common waystones and of some tablets. The program then searches again for those that cost less than what it has been shown, which takes one or two more searches. **Trade** opens the page with this limit too.

The suggested price is the middle of the five cheapest listings, one for each seller.

But it takes one click to buy an item, and buyers see the cheapest one first. Whoever asks the same as others who are already waiting is only one of many. So the program also looks at how long the others have been for sale. When two sellers of items that are not worse than yours have been waiting for four hours or longer, the suggested price is at least about 5% below the second cheapest of them, so that yours is shown before that one. The same goes for a single one who asks about as much as would be suggested and has been waiting for two hours. With **Quick sale** a quarter of this time is enough, and with **Patient** it takes six times as long. Only listings with an instant buyout count here: whoever sells in person may just not be there.

One that has been for sale for two days or longer is enough at any lower price, and when such a one decides, the details say **Sells slowly**. Point at the word beside the price, such as **Reliable**, to read who is waiting and for how long.

Prices are whole numbers, and one Exalted Orb is much for an item that costs less than seven. There the price goes down by a whole orb only if most of those who ask the same have waited for two days. Otherwise it is the same as theirs.

One or two listings after which the price more than doubles are considered bait: they are crossed out and do not affect the price. Three are left out only if the next price is more than four times higher. What anybody could have bought for four hours is not bait: it counts like the others. But something may be wrong with it that is not compared, so the price is then a rough guess.

### How sure it is

| Bars | Meaning |
| --- | --- |
| three, green | enough sellers of items that are not worse, with close prices |
| two, yellow | the prices differ, the items compared are a little weaker, or nobody has bought one like it for two days |
| one, red | few listings, very different prices, much weaker items, or a far cheaper one that nobody buys: check it yourself with **Trade** |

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

## Settings

<img src="settings.png" width="300" alt="The panel settings">

| Tab | What can be changed |
| --- | --- |
| Search | league, kind and age of the listings, your account (to skip your own listings), whether weaker items are accepted and how weak, comparing 8-modifier waystones and corrupted items only with their own kind, comparing the uses of tablets, the values too small to matter, the modifiers you have marked |
| Pricing | quick, balanced or patient price, preferred currency, undercut, number of sellers, bait detection |
| Panel | three themes, size, opacity, compact list, prices over the items and the kinds of your stash tabs |
| Hotkeys | add an item, the total of the inventory, show or hide, the clock of the map, [clicking while a key is held](#one-currency-on-many-items), open the trade site, clear the list, restoring the clipboard |
| Proxies | the addresses searches are sent from; changes on this tab take effect at once |

**Save** keeps what you have changed, and so does Enter in a text field. **Cancel** and Escape close the settings without it; in a text field the first Escape only leaves the field.

They are stored in `settings.json` next to the program. If this file or `list.json` is damaged, the program starts without it and keeps it as `settings.damaged.json` or `list.damaged.json`. If only some of the saved items cannot be read, the others are there and the whole file is kept too. A copy from another day is not replaced: the next one is called `list.damaged-2.json`, and there are up to five.

What you must not miss, such as a damaged file, or settings that cannot be saved because the disk is full, stays at the bottom of the panel until it is over or you click **OK**. Point at it to read all of it. If something cannot be saved when you close the program, the panel asks first, and the program closes only when you close it again.

At the top of every tab are the version of the program and a link to this guide.

If there is a mistake in the program itself, `error.log` next to it tells when it was and where in the code, and nothing about you or your items. Please send it when you report the problem.

## Limitations

- For waystones and tablets these are the prices people **ask**, not the prices they were sold for. The same goes for [rare and unique items](#rare-items). Individual modifiers of waystones, such as dangerous ones, do not affect the price.
- A modifier of tablets that was added to the game after this version is marked **not on trade** and is not compared. A new unique tablet is compared with all the unique ones of its type, and the details say so.
- The trade site limits the number of searches, and the limit is shared with everything else on your IP address, including Exiled Exchange 2 and your browser. The program keeps a reserve and waits when it has to, so a big stash tab takes a while. If trade makes it stop for some minutes all the same, it searches less often for a few hours. What you price again with **Reprice** leaves a few searches free for the next item you copy. Point at the status at the bottom of the panel to see how much of the limit is used. [Proxies](#proxies) have limits of their own.
- The trade site has no official API for third-party programs. Other price checkers work in the same way, but GGG may change that.
- The program does not look into the inventory by itself, so the [total](#the-whole-inventory) counts only the items you have pressed the hotkey on or gone over while you held it.
- The [maps](#my-maps) and their bosses are known in every language, but deaths, new levels, what was in a map and when nobody was at the keyboard only when the game is in English. If the game runs as administrator and this program does not, it may not find the log.
- Items are recognised in all ten languages of the game client. The trade site searched is always the international one.
