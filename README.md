# HChart

A light charting app for Windows and Android, written in Rust. It draws its own window and does not use a browser or Edge.

![HChart on Windows: gold with Trend Cloud and RSI Divergence, next to Bitcoin and Ethereum](assets/screenshot.png)

| Change several charts at once | Light theme |
| --- | --- |
| ![Three charts selected, with the bar that changes them together](assets/screenshot-select.png) | ![The same window in the light theme](assets/screenshot-light.png) |

<img src="assets/android.png" width="760" alt="HChart on Android: lists, chart, market and the home screen widget">

## Install

Get both files from [Releases](https://github.com/hadid90/HCHART/releases/latest).

- **Windows**: put `HChart.exe` in any folder and run it. There is no installer. Windows may warn about an unknown publisher, because the app is not signed with a paid certificate.
- **Android 8 or newer**: open `HChart.apk` on the phone and allow your browser or file app to install apps.

## Your data is one file

Watchlists, layouts, drawings, saved charts and settings are all in `HChart-settings.json`, next to `HChart.exe`. Copy that folder anywhere and everything comes along. If the folder is read-only, the file goes to `%APPDATA%\HChart` instead. Settings from version 0.1 are taken over the first time.

To move between a PC and a phone, use **Settings > Export**, send yourself the file, and use **Settings > Import** on the other one. Import replaces what is there and keeps a backup, `HChart-settings-before-import.json`. It is a copy, not a live sync.

A newer HChart always opens files and backups from older versions. The first time a new version starts, it keeps the file as it was, for example as `HChart-settings-before-0.4.0.json`. An older HChart (0.3.1 or later) can also open a file from a newer one: it leaves out what it does not know, tells you, and keeps the complete file.

## What it does

- **Charts**: candles, Heikin Ashi, bars, line and area, from 1 minute to 1 month, with a normal or logarithmic scale. Show 1, 2, 3, 4, 6, 8 or 16 charts at once.
- **Drawing**: trend line, ray, extended line, horizontal and vertical line, rectangle, triangle, brush, Fibonacci retracement and text. Click a drawing to change its color, thickness, line style or fill, or to lock, copy or delete it. A magnet snaps to open, high, low and close. Undo and redo work.
- **Text**: click the chart and type. Set the size, color, bold, italic, underline, strikethrough, alignment, background and border. Double-click to change the words.
- **Measure**: hold Shift and click the active chart, move, and click again to see the price change, percent, bars, time and volume between two points. The next click clears it.
- **Several charts at once**: Shift + click the charts you want. A bar with their settings appears, and indicators, timeframe, chart style and scale then change on all of them.
- **Chart windows**: drag the cross at the top right of a chart onto another one to swap them, or drag a symbol from the watchlist onto a chart to open it there. The three dots next to it show one chart alone or load drawings from another window or saved chart.
- **Drawings stay**: each chart window remembers its drawings for every symbol. Open another symbol and come back, and they are there again. Indicators stay when the symbol changes.
- **Market hours**: each chart says whether its market is open and when it opens next, in your own time. The watchlist shows it as a small dot.
- **Price alerts**: right-click a symbol in the watchlist, or click a horizontal line and switch on its bell. It rings once when the price crosses, while the app is open.
- **Indicators**: Trend Cloud, RSI Divergence, SMA, EMA, SMMA, Bollinger Bands, VWAP, Volume, RSI, MACD, Stochastic and ATR. Each has a show/hide eye, a settings gear and a remove button on the chart. The eye in the top bar hides all of them at once.
- **Compare** another symbol on the same chart, and mark every **Fed** rate decision.
- **Watchlists**: as many as you like. Choose the columns (last, change, change %, volume, extended hours), sort by any of them, show logos, symbols or names, and group by your own sections, asset type, currency, sector, exchange or color flag. Drag to reorder. Right-click a symbol to add a price alert, a symbol below it or a section above it, to flag it with a color, to move it to the top or bottom, or to remove it (with undo).
- **Market overview**: crypto fear & greed with the VIX, market news, economic events, trending coins, and the top gainers and losers of the day for coins and stocks. Click any of them to open its chart. Each panel can be hidden.
- **Special charts**: TOTAL3 (crypto market cap without BTC and ETH), BTC dominance, the Fed funds rate, and gold per gram in dollars, euros, pounds, lira, riyals, dirhams, Egyptian pounds and rupees. Search for "gold gram".
- **Saved charts** keep the layout, indicators and drawings. They are tabs at the top of the window, and changes save themselves (switch off **Autosave** in the chart menu if you do not want that).
- **Panels**: the arrow on the watchlist and on the market panel folds it away. A strip stays at the edge to bring it back.
- **On a phone** the app starts with your lists. Tap an asset for its chart. The market page has tabs for news, coins, stocks and the calendar.
- **Hold an asset** in a phone's list to open its chart, add a price alert, add a symbol below or a section above it, give it a color flag, move it, or remove it. Hold a list's name for the options of the list. Lists are grouped by asset type (crypto, stocks, commodities and so on) until you add sections of your own.
- **Android widget**: one of your lists with prices on the home screen. Choose the list, how often it updates (1 minute to 1 hour, or only by hand), dark or light, how see-through it is, and how it is grouped (by asset type, by your own sections, or not at all). Add it in **Settings** or from the widgets of your home screen. Tap a row to open its chart.
- **Themes**: light, dark or system, with a choice of colors or the Windows accent color.
- **Glass window** (Windows 11): the colors behind the window shine through. Set how much, or switch it off, in Settings. The pin in the title bar keeps the window on top of others.

## Trend Cloud

A trend indicator made of four moving averages (21, 50, 100 and 200; the 100 is off at first). Each can be smoothed, simple, exponential, Hull or weighted, with its own timeframe, color and width, and you choose the price it uses.

- The small cloud between averages 1 and 2 is green while the faster one is on top, and red otherwise.
- The large cloud fills the space between average 4 and the price.
- Triangles mark engulfing candles and diamonds mark 3-line strikes. Both have a strict option and an optional alert when the bar closes.
- Optional: stop, break-even and target prices based on ATR, and shading for the Sydney, Tokyo, London and New York sessions.

## RSI Divergence

The RSI (14) with its own slow average, in a separate pane.

- The line is green while the RSI rises, orange while it turns and red while it falls.
- Dots mark where the RSI crosses its average: green at the bottom for up, red at the top for down.
- Lines and labels mark where price and RSI disagree. "Bull" is a lower low in price with a higher low in the RSI, and "Bear" is the opposite at the highs. "H Bull" and "H Bear" are the hidden kind, which goes with the trend.
- A label appears five bars after the turn it belongs to, because a turn is only known then.

Both indicators describe past prices. They are not trading advice.

## Shortcuts

| Keys | Action |
| --- | --- |
| Start typing | Search for a symbol |
| Shift + click on the active chart | Measure |
| Shift + click on other charts | Select several charts |
| Alt+T, R, H, V, F, B, N, M | Trend line, ray, horizontal line, vertical line, Fibonacci, brush, text, measure |
| Shift while drawing | Keep the line level |
| Esc or right click | Put the tool away |
| Delete | Delete the selected drawing |
| Ctrl+Z, Ctrl+Y | Undo, redo |
| Ctrl+S, Ctrl+Shift+S | Save chart, save as |
| Wheel | Zoom. Hold Shift to scroll through time |
| Drag the price or time scale | Stretch it. Double-click to reset |

## Data

No account or key is needed.

| What | Source |
| --- | --- |
| Coins, live | Coinbase stream, several updates per second for busy coins |
| Stocks, gold, currencies, indexes, live | Yahoo Finance stream |
| Price history | Yahoo Finance |
| TOTAL3, BTC dominance, trending, gainers, losers | CoinMarketCap, moved every second with the live coin prices |
| Fed funds rate | New York Fed |
| Fear & greed | alternative.me |
| News | CNBC, Cointelegraph, Decrypt |
| Economic events | Forex Factory |

These are free, unofficial feeds. Futures (including gold) and some indexes can be 10 to 15 minutes late, markets stand still while they are closed, and a source can change or pause without notice. Gold per gram is the COMEX gold future divided by 31.1035 and converted, so shop prices differ. Intraday history is limited (1m: 7 days, 5m to 30m: 60 days, 1H and 4H: 2 years).

## Build

Needs [Rust](https://rustup.rs) and the Visual Studio C++ build tools.

```powershell
cargo build --release      # target\release\HChart.exe
cargo test                 # maths, saving and drawing tests
cargo test -- --ignored    # also checks the live data sources
```

The Android app is built by `.github/workflows/android.yml`, which also tries it in an emulator. `android/build.sh` does the same on Linux with the Android SDK and NDK. The result is unsigned: sign it with your own key, always the same one, or phones refuse the update.

`cargo run --features uitest` with `HCHART_SCRIPT` set to a script file replays mouse and keyboard input; see `src/uitest.rs`.

For each new version, raise the number in `Cargo.toml` and run `cargo test -- --ignored make_backup`. This keeps a sample settings file of that version. The tests load the samples of every version and fail if anything is lost.

## Code

| File | Contents |
| --- | --- |
| `src/app.rs` | Main window, saved charts, dialogs |
| `src/phone.rs` | The pages of a phone |
| `src/touch.rs` | Pages, sheets and rows made for fingers |
| `src/multi.rs` | Several chart windows: swapping, selecting, loading drawings |
| `src/widget.rs` | Prices for the Android widget |
| `src/watch.rs`, `src/market.rs` | Watchlist, market overview |
| `src/chart.rs`, `src/view.rs` | One chart: mouse handling, legend, painting |
| `src/drawings.rs` | Drawing tools |
| `src/indicators.rs` | Indicator settings and maths |
| `src/data.rs`, `src/live.rs` | Data sources, live streams |
| `src/hours.rs` | Market opening hours |
| `src/glass.rs` | The glass window on Windows |
| `src/store.rs` | The settings file |
| `src/backup.rs` | Reading settings files of any version, and the rules for adding features |
| `tests/backups/` | A full settings file from every version, which the tests must still load |
| `src/platform.rs` | What differs between Windows and Android |
| `src/theme.rs` | Themes |
| `android/` | Android manifest, icons and the Java part with the widget |

## Feedback and license

Ideas and problems are welcome in [Issues](https://github.com/hadid90/HCHART/issues).

HChart is open source under the [MIT License](LICENSE).
