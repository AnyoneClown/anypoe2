# Working on Waystone Pricer

It prices the waystones and tablets of Path of Exile 2 from similar listings on the trade site, and currency from what was exchanged in the game, in a panel over it. `README.md` presents it, and `docs/guide.md` tells a player how everything in it works. This file is for whoever changes the code, a person or an agent, and above all for several of them at the same time.

## Building

You need Rust 1.95 or newer. The `msvc` toolchain also needs the Visual Studio C++ Build Tools, and the `gnu` one needs nothing else. This puts `waystone-pricer.exe` into the project folder:

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
```

`tools\setup-exe.ps1` also builds the setup, and needs [Inno Setup 6](https://jrsoftware.org/isinfo.php) for it. A release is made by GitHub when a tag with the version of `Cargo.toml` is pushed, such as `v0.5.0`.

## The map

Everything is a crate in `crates/`, and a crate can only use those above it. `src/main.rs` puts them together, and the comment at the top of every `lib.rs` tells more.

| Crate | What it does | Uses |
| --- | --- | --- |
| `item` | reads the copied text of an item, and writes such a text for one found on trade; the rules of every kind, the tables of tablets, of the modifiers of rare items and of what is exchanged, which modifiers of tablets players pay for | |
| `journal` | what the log of the game tells about the maps and the levels, and what the words over the experience bar mean | |
| `net` | the own connection and the proxies, and the limit of each | |
| `update` | whether there is a newer version on GitHub, and its setup | `net` |
| `settings` | everything the player can choose, and `settings.json`; how a file next to the program is written | `item`, `net` |
| `trade` | the requests to the trade site and their answers, behind the trait `Market`; the rates of the currencies and what else was exchanged | `item`, `net` |
| `pictures` | the pictures of the currencies, the tablets, what is exchanged and the types of rare items, and their folder | `trade` |
| `pricing` | an item becomes a search, and its listings a price | `item`, `net`, `settings`, `trade` |
| `app` | the list of items and the shop of the player, how the threads share them, and the thread that decides what to ask next | all above |
| `marks` | which price is shown over which cell of the game; what the card with the experience and the clock say | `app`, `item`, `journal`, `pricing`, `settings` |
| `paint` | the colours, the fonts, and what is drawn over the game | `marks`, `pictures`, `settings`, `trade` |
| `ui` | the panel | everything but `marks` and `win` |
| `win` | hotkeys, clipboard, the windows over the game; the one place where the screen is read | everything but `ui`, `net`, `trade` and `pricing` |

`ui` and `win` do not know each other: the panel asks the system for something through the trait `app::Desktop`.

## Where to change what

| Task | Place |
| --- | --- |
| what a search asks for, and how strict it is | `pricing/src/query.rs` |
| how a price is suggested from the listings, and how sure it is | `pricing/src/estimate.rs` |
| which known listings are used again, and what is asked next about an item | `pricing/src/engine.rs`, `question.rs` |
| how a stack of currency is priced | `pricing/src/stack.rs`; which hours of the exchange are read for it: `app/src/worker/goods.rs` |
| what is exchanged in the game | `item/src/goods.txt`, which `examples/goods_data.rs` writes; how the history is read: `trade/src/rates.rs`, `goods.rs` |
| what is sold only on the trade site, such as the keys of some bosses | `item/src/piece.rs` and `pieces.txt`, which `examples/pieces_data.rs` writes; where it is looked for when nobody sells it right away: `steps` in `pricing/src/query.rs` |
| which modifiers of tablets matter | `item/src/worth.rs`; the owner has approved this table, so change it only when asked to |
| another kind of items | `item/src/`, and the comment at the top of its `lib.rs` |
| the modifiers of rare items in every language, and how they are read | the tables in `item/src/gear/`, which `examples/gear_data.rs` writes, where also stands of what less is better; `bases.txt` there has the types and their pictures, and `gear/traits.rs` there; what is told apart on an item: `item/src/gear.rs` |
| the names of unique items in every language, and what is the same on every one of them | `item/src/gear/uniques.rs` and `uniques.txt`, which `examples/unique_data.rs` writes; tablets have theirs in `tablets.txt` |
| which rows of a rare or a unique item there are, what is chosen from the beginning and with what limits | `item/src/gear/check.rs`, which follows the price check of Exiled Exchange 2; what it must make of 26 items: `item/tests/gear_items.txt` and `gear_checks.txt`, and of unique ones: `unique_items.txt` and `unique_checks.txt` there |
| what is searched for because of them | `pricing/src/choice.rs` and `query.rs`; the requests that must come out: `pricing/tests/gear_queries.txt` and `unique_queries.txt`; what the sellers ask: `quote` in `pricing/src/estimate.rs` |
| the popup of a rare or a unique item | the page with its head and its tabs: `ui/src/details/gear.rs`; the rows: `rows.rs` there; the listings and the terms: `offers.rs` there; the fields and the flat buttons: `ui/src/widgets/fields.rs`; the item of a listing: `item/src/gear/look.rs`; what was chosen on the last one of its class: `settings/src/gear.rs` |
| when that popup opens and closes, and who has the keyboard | `Popup` in `app/src/state.rs`, `win/src/input/copy.rs` and `follow_popup` in `win/src/input/mod.rs`, which also gives Esc to it; `follow_typing` in `ui/src/lib.rs`, and `stay_hidden` there for a hidden panel |
| the labels of a language, or how the text is read | `item/src/parser.rs`, `text.rs` |
| the limits of trade | `net/src/ratelimit.rs` |
| which address sends a request, and what its answer tells about the address | `net/src/routes.rs`, `route.rs`, `place.rs` |
| how long an address that has failed is left alone | `net/src/route.rs`; how it is checked again: `routes/checks.rs` |
| proxies and lists of them | `net/src/proxy.rs`, `list.rs`, `routes/arrange.rs` |
| the order of the queue, what is asked at the same time, what happens after a failure | `app/src/worker/` |
| adding, removing, undoing and sorting items | `app/src/state.rs`, `entry.rs` |
| what is kept until the next start: the list, the shop and the sales | `app/src/saved.rs`, and `trade/src/limits.rs` for the names of the values in it |
| the check of the shop | `app/src/worker/shop.rs`; what is said about a price and what counts as sold: `app/src/shop.rs`; its page: `ui/src/shop_page.rs` |
| the regexes the player keeps for the search field of the stash | `settings/src/regex.rs`; their page and its form: `ui/src/regex_page.rs` |
| looking for a newer version, and bringing it | `update/src/`, `app/src/updates.rs`; the setup: `tools/setup.iss`; the release: `.github/workflows/release.yml` |
| the list, the footer, the title | `ui/src/list.rs`, `footer.rs`, `title_bar.rs` |
| what the player must not miss, such as a list that cannot be saved | `Trouble` in `app/src/state.rs`; who tells it: `app/src/shared.rs`; how it is shown: `ui/src/footer.rs` |
| the details of the selected item | `ui/src/details/` |
| a page of the settings | its file in `ui/src/settings_page/`, or `ui/src/proxies.rs` |
| a new setting | `settings/src/lib.rs`, its range in `storage.rs`, and its place on a page of the settings |
| buttons and other controls | `ui/src/widgets/` |
| where a price is shown in the game, which tab is open, and which press got which answer | `marks/src/` |
| what closes the inventory, and the prices with it | keys and clicks: `marks/src/tracker/keys.rs`; another area: `follow_area` in `mod.rs` there; which keys the player has chosen in the game: `win/src/bindings.rs` |
| how that looks | `paint/src/stamps.rs` |
| the history of the prices of what is exchanged | which hours are kept: `trade/src/history.rs`; when they are read: `app/src/worker/past.rs`; how the price of one thing has changed: `pricing/src/past.rs` |
| the card of a stack beside the cursor | what it says: `marks/src/card.rs`; how it looks: `paint/src/card.rs` |
| when that card comes without a press, over a stack in the stash | `marks/src/hover.rs`; which stack is under the cursor: `marks/src/tracker/loose.rs` |
| the card with the total of the inventory | what it says: `marks/src/total.rs`; how it looks: `paint/src/card.rs` |
| what counts as a map, as its time and as a death | `journal/src/line.rs`, `follow.rs`, `played.rs`; the thread that follows the log: `app/src/maps.rs` |
| the bosses of the maps, and who tells what was in one | `journal/src/bosses.txt`, `bosses.rs` |
| what many maps tell together, such as the breaks between them and what every level took | `journal/src/sums.rs`; how far the next level is: `road.rs` |
| the tabs at the top, and what is said below their names | `ui/src/tabs.rs` |
| the page with the maps | `ui/src/maps_page/`: this session, the last days, and one map |
| the page with the levels | `ui/src/xp_page.rs` |
| how the experience is read | from the screen to words: `win/src/experience.rs`, `letters.rs`, `ocr.rs`; from words to a number: `journal/src/experience.rs`; how much was gained: `journal/src/gain.rs` |
| the card with the experience, and the clock of the map | what they say: `marks/src/progress.rs`, `clock.rs`; how they look: `paint/src/maps.rs`; where the clock is: `win/src/clock.rs` |
| the prices of the currency in the stash | `marks/src/tracker/loose.rs`; which tab it lies in, and where the cells of that tab are: `marks/src/slots.rs`, and `slots.txt`, which `examples/slots_data.rs` writes |
| the new prices over a whole tab of the shop | `marks/src/tracker/shop.rs` |
| what a hotkey does | `win/src/input/hotkeys.rs`; its name and its key in `settings/src/command.rs` |
| going over the items with the hotkey held | when the next one is copied, and which answer counts: `marks/src/sweep.rs`; the keys and the clipboard: `win/src/input/sweep.rs` |
| clicking for as long as a key is held | when the button goes down and comes up: `marks/src/clicks.rs`; where a click may be made and what ends them: `win/src/input/click.rs`; the button itself: `keys.rs` there |
| the icon beside the clock and its menu | `win/src/tray.rs`; its picture: `src/icon.rs` |
| showing and hiding the panel, which has no button on the taskbar | `win/src/panel/mod.rs`; when it opens by itself at the start: `opens_panel` in `app/src/state.rs` |
| closing the program, and what is asked first when something would be lost | `may_close` in `ui/src/actions.rs`; when Windows shuts down: `panel_proc` in `win/src/panel/mod.rs` |
| copying an item, the windows | `win/src/` |
| what a mistake in the program leaves in `error.log` | `src/crash.rs` |

## Several at the same time

1. Everybody works in a folder of their own, never two in the same one: `git worktree add ..\anypoe2-<task> -b <task>`. Each folder has its own `target`, so nobody waits for another build. When the task is done, rebase the branch on `main` and let `main` go forward to it, then remove the folder.
2. Take tasks from different rows of the table above. Two tasks in the same file go one after another.
3. These are shared by everybody: the traits `Market` and `Desktop`, `State` and `Shared` in `app`, `Settings`, `Rules` in `item`, and the root `Cargo.toml`. When a task needs one of them changed, that change is a small commit of its own, and it gets to `main` before the others go on.
4. Change only what the task needs. Do not move, rename or tidy up anything on the way: somebody else may be working on it.
5. A new test goes into the file of its subject, and a new subject gets a file of its own and one line in `mod.rs`.

## Checking

```powershell
powershell -ExecutionPolicy Bypass -File check.ps1           # the format, the lints and the tests, like CI: about a minute at first, then 5 to 20 seconds
powershell -ExecutionPolicy Bypass -File check.ps1 pricing   # only the crates you name, while you are working: 5 to 10 seconds after the first time
```

Run the whole of it before you hand anything over. It also builds the `dlltool` that Rust for `windows-gnu` lacks; to call `cargo` yourself with that toolchain, add `target\dlltool\release` to `PATH` first.

| What else there is | |
| --- | --- |
| `$env:SEEDS = 500; cargo test -p app storm` | the queue in many random situations; run it after every change in `app/src/worker/` |
| `$env:SEEDS = 20000; cargo test --profile quick -p net simulation` | the limits against a made-up trade site that counts for itself; run it after every change in `net/src/ratelimit.rs`, `route.rs` or `place.rs` |
| `cargo run --release --example bench` | how long everything the player may notice takes, or only the lines with your words: `-- frame stash`; compare it with `main` on the same computer when nothing else is running. `--profile quick` instead of `--release` is built much sooner and is good enough while you are working |
| `cargo run --example preview -- list target\list.png` | a picture of a page of the panel, for looking at a change of the interface; the comment at the top of it names the pages. It opens a window for a moment |
| `$env:WAYSTONE_LOG = "<Client.txt>"; cargo test -p journal --release -- --ignored --nocapture real_log` | every map in a real log. It prints only areas and numbers; a log has private messages in it, so never show or copy one |
| `cargo test -p win -- --ignored --nocapture drawn_words` | how well the experience is read from numbers drawn like those of the game, in three sizes |
| `cargo run --example hotkey_test` | the hotkeys and the prices over a made-up game window; it takes the mouse and the keyboard for a moment |
| `powershell -ExecutionPolicy Bypass -File tools\setup-exe.ps1` | the setup, in `target\setup`; needs Inno Setup 6 |
| `cargo run --example price -- "<league>" <files>` | prices copied texts of items on the real trade site; a rare item is searched for by what its popup chooses at first |

The real trade site blocks an address for ten minutes after some 20 requests in a row. Keep 15 seconds between them, never ask it in a loop or in a test, and never use the proxies in `settings.json` for this. That file is private: do not show, copy or commit what is in it.

## What must stay true

- **The screen is read only for the experience**: one small picture of the words over its bar when the player asks for it, and it is forgotten at once.
- **No limit of trade is ever exceeded**, on any address, whatever fails. A fifth of every limit, but no more than 20 requests, is kept free.
- **Nothing that may wait runs while the state is locked**: no function of `win`, no request, no file. `must_be_unlocked` tells when it does. The state may be locked first and the addresses in `net` after it, never the other way round.
- **Drawing changes nothing.** The panel reads the state and collects `Action`s, which are carried out when it is unlocked.
- **Whoever writes to the state changes it.** Every mutable access counts as a change and has the prices over the game worked out again, so look first and write only when something is different.
- **What the player waits for is priced first, the newest item before the others**, and the last free searches are kept for the first one. What is only priced again comes after that, and leaves a few of the long limits for the next item the player copies. An item that has to wait does not hold up the others. What is in the shop comes after the whole list, and takes a search only while there are a few to spare.
- **A rare or a unique item is searched for only when the player clicks.** What buyers usually look for is chosen already, and on a rare one what the player has chosen otherwise on the last one of its class. No price is suggested for it: only what the sellers of similar ones ask.
- **Nothing in the panel moves by itself**: not the rows, not the buttons, not the scroll position. Before you add a setting, look for a fixed rule that is right for everybody.
- **The program starts in the background.** The window library would show the panel after its first picture. `start_hidden` in `win/src/panel/mod.rs` prevents that, so look at it again with every new version of `eframe`: the panel must not be seen for a moment, nor take the focus.
- **`settings.json` and `list.json` of an older version still work**, and a damaged one is kept.
- **No price waits for the history of the exchange**, and nothing is lost with `history.json`: it is loaded again.
- **Nothing of what others write in the game is kept.** A line of the log is one of those about the player, or it is forgotten at once.
- **Nothing is installed without a click**, and only a setup from the releases of this repository whose sum is right. The name of the setup, the mutex and the `AppId` never change, or the installed versions could not be updated.

## Style

- Comments are full sentences in plain English and tell why. A name that needs no comment is better.
- Tests are named like the sentences they prove: `a_removed_waystone_comes_back`. They need no network, no window and no game, and never wait for longer than a moment.
- No new dependency without asking.
- A commit has one line, `Waystone Pricer: what is different for the player or the developer`, and no other names in it. Commit and push only when the owner asks.
- `README.md` presents the program to somebody who has never seen it, so it stays short: no details, no exceptions, nothing about the code. What a player needs to know is in `docs/guide.md`, and that is changed together with what it describes. What a developer needs to know is here.
