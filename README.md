# HChart

A light charting app for Windows and Android, written in Rust. It draws its own window and does not use a browser or Edge.

![HChart on Windows](assets/screenshot.png)

<img src="assets/android.png" width="620" alt="HChart on Android: chart, watchlist and market pages">

## Install

Get both files from [Releases](https://github.com/hadid90/HCHART/releases/latest).

- **Windows**: put `HChart.exe` in any folder and run it. There is no installer. Windows may warn about an unknown publisher, because the app is not signed with a paid certificate.
- **Android 8 or newer**: open `HChart.apk` on the phone and allow your browser or file app to install apps.

## Your data is one file

Watchlists, layouts, drawings, saved charts and settings are all in `HChart-settings.json`, next to `HChart.exe`. Copy that folder anywhere and everything comes along. If the folder is read-only, the file goes to `%APPDATA%\HChart` instead. Settings from version 0.1 are taken over the first time.

To move between a PC and a phone, use **Settings > Export**, send yourself the file, and use **Settings > Import** on the other one. Import replaces what is there and keeps a backup, `HChart-settings-before-import.json`. It is a copy, not a live sync.

## What it does

- **Charts**: candles, Heikin Ashi, bars, line and area, from 1 minute to 1 month, with a normal or logarithmic scale. Show 1, 2, 3, 4, 6, 8 or 16 charts at once.
- **Drawing**: trend line, ray, extended line, horizontal and vertical line, rectangle, triangle, brush and Fibonacci retracement. Click a drawing to change its color, thickness, line style or fill, or to lock, copy or delete it. A magnet snaps to open, high, low and close. Undo and redo work.
- **Price alerts**: click a horizontal line and switch on its bell. It rings once when the price crosses, while the app is open.
- **Indicators**: Trend Cloud, SMA, EMA, SMMA, Bollinger Bands, VWAP, Volume, RSI, MACD, Stochastic and ATR. Each has a show/hide eye, a settings gear and a remove button on the chart. The eye in the top bar hides all of them at once.
- **Compare** another symbol on the same chart, and mark every **Fed** rate decision.
- **Watchlists**: as many as you like. Choose the columns (last, change, change %, volume, extended hours), sort by any of them, show logos, symbols or names, and group by your own sections, currency, type, sector or exchange. Drag to reorder.
- **Market overview**: crypto fear & greed with the VIX, market news, economic events, trending coins, and the top gainers and losers of the day for coins and stocks. Click any of them to open its chart. Each panel can be hidden.
- **Special charts**: TOTAL3 (crypto market cap without BTC and ETH), BTC dominance, the Fed funds rate, and gold per gram in dollars, euros, pounds, lira, riyals, dirhams, Egyptian pounds and rupees. Search for "gold gram".
- **Saved charts** keep the layout, indicators and drawings.
- **Themes**: light, dark or system, with a choice of colors or the Windows accent color.

## Trend Cloud

A trend indicator made of four smoothed moving averages (21, 50, 100 and 200; the 100 is off at first).

- The small cloud between averages 1 and 2 is green while the faster one is on top, and red otherwise.
- The large cloud fills the space between average 4 and the price.
- Triangles mark engulfing candles and diamonds mark 3-line strikes. Both have a strict option and an optional alert when the bar closes.
- Optional: stop, break-even and target prices based on ATR, and shading for the Sydney, Tokyo, London and New York sessions.

These are descriptions of past prices, not trading advice.

## Shortcuts

| Keys | Action |
| --- | --- |
| Start typing | Search for a symbol |
| Alt+T, R, H, V, F, B | Trend line, ray, horizontal line, vertical line, Fibonacci, brush |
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

## Code

| File | Contents |
| --- | --- |
| `src/app.rs` | Main window, phone pages, saved charts, dialogs |
| `src/watch.rs`, `src/market.rs` | Watchlist, market overview |
| `src/chart.rs`, `src/view.rs` | One chart: mouse handling, legend, painting |
| `src/drawings.rs` | Drawing tools |
| `src/indicators.rs` | Indicator settings and maths |
| `src/data.rs`, `src/live.rs` | Data sources, live streams |
| `src/store.rs` | The settings file |
| `src/platform.rs` | What differs between Windows and Android |
| `src/theme.rs` | Themes |
| `android/` | Android manifest, icons and the small Java part |
