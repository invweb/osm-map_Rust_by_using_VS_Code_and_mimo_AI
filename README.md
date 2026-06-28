# OpenStreetMap Viewer

A native desktop map viewer built with Rust and [egui](https://github.com/emilk/egui), displaying interactive maps from [OpenStreetMap](https://www.openstreetmap.org/).

## Screenshots

### Splash Screen
![Splash Screen](screenshots/01_splash_screen.png)

### Map View
![Map View](screenshots/02_map_view.png)

## Features

- **Interactive Map** — pan and zoom through OpenStreetMap tiles
- **Splash Screen** — branded startup screen with animated globe logo
- **Geolocation** — automatically detects your location via IP on startup
- **Location Marker** — red pin with "You are here" label on the map
- **Zoom Controls** — `+` / `−` buttons in the bottom-right corner
- **Location Button** — re-center map on your current position at any time
- **Mouse Controls** — drag to pan, scroll wheel to zoom (levels 1–19)
- **Coordinate Display** — live latitude, longitude, and zoom level at the bottom

## Tech Stack

| Component | Library |
|-----------|---------|
| GUI Framework | [eframe](https://crates.io/crates/eframe) 0.31 |
| Map Tiles | OpenStreetMap tile server |
| HTTP Client | [reqwest](https://crates.io/crates/reqwest) (blocking) |
| Image Decoding | [image](https://crates.io/crates/image) (PNG) |
| Geolocation | [ipapi.co](https://ipapi.co/) IP-based API |

## Requirements

- Rust 1.80+ (edition 2024)
- Network access to `tile.openstreetmap.org` and `ipapi.co`

## Installation

```bash
git clone https://github.com/your-username/osm-map.git
cd osm-map
cargo build --release
```

## Running

```bash
cargo run
```

## Controls

| Action | Control |
|--------|---------|
| Pan | Click and drag |
| Zoom in | Scroll up or press `+` button |
| Zoom out | Scroll down or press `−` button |
| Center on me | Press `🖈` button (bottom-right) |

## Project Structure

```
osm-map/
├── Cargo.toml          # Dependencies
├── src/
│   └── main.rs         # Application logic
└── screenshots/
    ├── 01_splash_screen.png
    └── 02_map_view.png
```

## How It Works

1. On startup, the app fetches your approximate location from IP geolocation
2. A splash screen displays for 3 seconds while tiles begin loading in the background
3. Map tiles (256×256 PNG) are fetched from OpenStreetMap's tile server via a single background worker thread
4. Tiles are decoded and rendered as GPU textures using egui's painter API
5. A red marker pin is drawn at your detected coordinates

## License

Map data © [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors, available under the [ODbL](https://opendatacommons.org/licenses/odbl/) license.
