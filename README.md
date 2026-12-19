# HChart

A light charting app for Windows, written in Rust. It draws its own window and does not use a browser or Edge.

![HChart with the Trend Cloud indicator](assets/screenshot.png)

## What it does

- **Charts**: candles, Heikin Ashi, bars, line and area, from 1 minute to 1 month, with a normal or logarithmic scale. Show one to four charts at once.
- **Drawing**: trend line, ray, extended line, horizontal and vertical line, rectangle, triangle, brush and Fibonacci retracement. Click a drawing to change its color, thickness, line style or fill, or to lock, copy or delete it. A magnet snaps to open, high, low and close. Undo and redo work.
- **Price alerts**: click a horizontal line and switch on its bell. It rings once when the price crosses, while the app is open.
- **Indicators**: Trend Cloud, SMA, EMA, SMMA, Bollinger Bands, VWAP, Volume, RSI, MACD, Stochastic and ATR. Each has a show/hide eye, a settings gear and a remove button on the chart. The eye in the top bar hides all of them at once.
- **Compare** another symbol on the same chart, and mark every **Fed** rate decision.
- **Watchlists**: as many as you like. The first one starts with gold, BTC, ETH, ADA, BTC dominance and the Fed funds rate.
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

Prices come from Yahoo Finance, BTC dominance from CoinMarketCap and the Fed funds rate from the New York Fed. No account or key is needed. These are free, unofficial feeds: futures and indices can be 10 to 15 minutes late, and a source can change or pause without notice. Intraday history is limited (1m: 7 days, 5m to 30m: 60 days, 1H and 4H: 2 years).

Your settings, watchlists, drawings and saved charts are in `%APPDATA%\HChart\hchart.json`.

## Build

Needs [Rust](https://rustup.rs) and the Visual Studio C++ build tools.

```powershell
cargo build --release      # target\release\HChart.exe
cargo test                 # maths, saving and drawing tests
cargo test -- --ignored    # also checks the live data sources
```

`cargo run --features uitest` with `HCHART_SCRIPT` set to a script file replays mouse and keyboard input; see `src/uitest.rs`.

## Code

| File | Contents |
| --- | --- |
| `src/app.rs` | Main window, watchlists, saved charts, dialogs |
| `src/chart.rs`, `src/view.rs` | One chart: mouse handling, legend, painting |
| `src/drawings.rs` | Drawing tools |
| `src/indicators.rs` | Indicator settings and maths |
| `src/data.rs` | Data sources |
| `src/store.rs` | Saved data |
| `src/theme.rs` | Themes |

The app code is a library with a thin Windows entry point, so an Android version can reuse it.
