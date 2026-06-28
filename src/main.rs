use eframe::egui;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Instant;

struct LoadedTile {
    x: i32,
    y: i32,
    zoom: u32,
    pixels: Vec<u8>,
    width: usize,
    height: usize,
}

struct MapApp {
    zoom: u32,
    center_lat: f64,
    center_lon: f64,
    tiles: HashMap<(u32, i32, i32), egui::TextureHandle>,
    loading: HashSet<(u32, i32, i32)>,
    queue: Arc<Mutex<VecDeque<(i32, i32, u32)>>>,
    receiver: mpsc::Receiver<LoadedTile>,
    drag_start: Option<egui::Pos2>,
    start_time: Instant,
    splash_duration: f32,
    logo_texture: Option<egui::TextureHandle>,
    my_location: Option<(f64, f64)>,
    location_rx: mpsc::Receiver<(f64, f64)>,
    location_loading: bool,
}

impl MapApp {
    fn tile_coords(lat: f64, lon: f64, zoom: u32) -> (i32, i32) {
        let n = 2.0_f64.powi(zoom as i32);
        let x = ((lon + 180.0) / 360.0 * n).floor() as i32;
        let lat_rad = lat.to_radians();
        let y = ((1.0 - (lat_rad.tan() + 1.0 / lat_rad.cos()).ln() / std::f64::consts::PI) / 2.0 * n)
            .floor() as i32;
        (x, y)
    }

    fn request_tile(&mut self, x: i32, y: i32, zoom: u32) {
        let key = (zoom, x, y);
        if self.tiles.contains_key(&key) || self.loading.contains(&key) {
            return;
        }
        self.loading.insert(key);
        self.queue.lock().unwrap().push_back((x, y, zoom));
    }

    fn fetch_my_location(sender: mpsc::Sender<(f64, f64)>) {
        std::thread::spawn(move || {
            let client = reqwest::blocking::Client::builder()
                .user_agent("OsmMapViewer/1.0 (rust)")
                .timeout(std::time::Duration::from_secs(5))
                .build();
            if let Ok(client) = client {
                if let Ok(resp) = client.get("https://ipapi.co/json/").send() {
                    if let Ok(body) = resp.text() {
                        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&body) {
                            if let (Some(lat), Some(lon)) = (
                                json["latitude"].as_f64(),
                                json["longitude"].as_f64(),
                            ) {
                                let _ = sender.send((lat, lon));
                            }
                        }
                    }
                }
            }
        });
    }

    fn create_logo(&self, ctx: &egui::Context) -> egui::TextureHandle {
        let size = 200;
        let mut pixels = vec![0u8; size * size * 4];

        for y in 0..size {
            for x in 0..size {
                let cx = (x as f32 - size as f32 / 2.0) / (size as f32 / 2.0);
                let cy = (y as f32 - size as f32 / 2.0) / (size as f32 / 2.0);
                let dist = (cx * cx + cy * cy).sqrt();

                let idx = (y * size + x) * 4;

                if dist < 0.85 {
                    let green = (1.0 - dist * 0.5) as f32;
                    let blue = (0.3 + dist * 0.3) as f32;
                    let grid = ((x as f32 * 0.1).sin() * (y as f32 * 0.1).cos()).abs();
                    let detail = if dist < 0.3 {
                        0.8
                    } else if grid > 0.7 {
                        0.6
                    } else {
                        0.4
                    };
                    pixels[idx] = (30.0 * detail) as u8;
                    pixels[idx + 1] = (120.0 * green * detail) as u8;
                    pixels[idx + 2] = (200.0 * blue * detail) as u8;
                    pixels[idx + 3] = 255;
                } else if dist < 0.9 {
                    let alpha = ((0.9 - dist) * 10.0 * 255.0) as u8;
                    pixels[idx] = 50;
                    pixels[idx + 1] = 150;
                    pixels[idx + 2] = 220;
                    pixels[idx + 3] = alpha;
                } else {
                    pixels[idx + 3] = 0;
                }
            }
        }

        let color_image = egui::ColorImage::from_rgba_unmultiplied([size, size], &pixels);
        ctx.load_texture("logo", color_image, egui::TextureOptions::LINEAR)
    }

    fn show_splash(&self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, egui::Color32::from_rgb(20, 25, 40));
        let center = rect.center();

        if let Some(ref logo) = self.logo_texture {
            let logo_size = 120.0;
            let logo_rect = egui::Rect::from_center_size(
                center - egui::vec2(0.0, 40.0),
                egui::vec2(logo_size, logo_size),
            );
            painter.image(
                logo.id(),
                logo_rect,
                egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }

        let galley = ui.painter().layout_no_wrap(
            "OpenStreetMap Viewer".to_string(),
            egui::FontId::proportional(28.0),
            egui::Color32::WHITE,
        );
        let text_pos = center + egui::vec2(-galley.size().x / 2.0, 50.0);
        painter.galley(text_pos, galley, egui::Color32::WHITE);

        let sub_galley = ui.painter().layout_no_wrap(
            "powered by OpenStreetMap".to_string(),
            egui::FontId::proportional(14.0),
            egui::Color32::from_gray(150),
        );
        let sub_pos = center + egui::vec2(-sub_galley.size().x / 2.0, 85.0);
        painter.galley(sub_pos, sub_galley, egui::Color32::from_gray(150));
    }

    fn draw_marker(&self, painter: &egui::Painter, center: egui::Pos2, tile_size: f32) {
        if let Some((lat, lon)) = self.my_location {
            let tile = Self::tile_coords(lat, lon, self.zoom);
            let n = 2.0_f64.powi(self.zoom as i32);
            let lat_rad = lat.to_radians();
            let x_fract = (lon + 180.0) / 360.0 * n - tile.0 as f64;
            let y_fract =
                ((1.0 - (lat_rad.tan() + 1.0 / lat_rad.cos()).ln() / std::f64::consts::PI) / 2.0
                    * n)
                    - tile.1 as f64;

            let center_tile = Self::tile_coords(self.center_lat, self.center_lon, self.zoom);
            let sx = center.x + (tile.0 - center_tile.0) as f32 * tile_size
                + x_fract as f32 * tile_size;
            let sy = center.y + (tile.1 - center_tile.1) as f32 * tile_size
                + y_fract as f32 * tile_size;

            let marker_pos = egui::pos2(sx, sy);

            let color = egui::Color32::from_rgb(220, 50, 50);
            let shadow = egui::Color32::from_rgba_premultiplied(0, 0, 0, 60);

            painter.circle_filled(marker_pos + egui::vec2(1.0, 2.0), 12.0, shadow);

            let path_points: Vec<egui::Pos2> = (0..20)
                .map(|i| {
                    let angle = std::f32::consts::PI * 2.0 * i as f32 / 20.0;
                    let r = if i < 10 { 10.0 } else { 10.0 };
                    egui::pos2(
                        marker_pos.x + angle.cos() * r,
                        marker_pos.y + angle.sin() * r - 2.0,
                    )
                })
                .collect();
            painter.add(egui::Shape::convex_polygon(
                path_points,
                color,
                egui::Stroke::NONE,
            ));

            painter.circle_filled(marker_pos, 5.0, egui::Color32::WHITE);

            let label_galley = ui_from_painter(
                painter,
                "You are here",
                egui::FontId::proportional(11.0),
                egui::Color32::WHITE,
            );
            painter.galley(
                marker_pos + egui::vec2(-label_galley.size().x / 2.0, 16.0),
                label_galley,
                egui::Color32::WHITE,
            );
        }
    }
}

fn ui_from_painter(
    painter: &egui::Painter,
    text: &str,
    font_id: egui::FontId,
    color: egui::Color32,
) -> std::sync::Arc<egui::Galley> {
    painter.layout_no_wrap(text.to_string(), font_id, color)
}

impl eframe::App for MapApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.logo_texture.is_none() {
            self.logo_texture = Some(self.create_logo(ctx));
        }

        while let Ok(loc) = self.location_rx.try_recv() {
            self.my_location = Some(loc);
            self.location_loading = false;
            self.center_lat = loc.0;
            self.center_lon = loc.1;
            self.zoom = 14;
            self.tiles.clear();
            self.loading.clear();
        }

        let elapsed = self.start_time.elapsed().as_secs_f32();

        while let Ok(loaded) = self.receiver.try_recv() {
            let key = (loaded.zoom, loaded.x, loaded.y);
            self.loading.remove(&key);
            if loaded.zoom == self.zoom {
                let color_image = egui::ColorImage::from_rgba_unmultiplied(
                    [loaded.width, loaded.height],
                    &loaded.pixels,
                );
                let texture = ctx.load_texture(
                    format!("tile_{}_{}", loaded.x, loaded.y),
                    color_image,
                    egui::TextureOptions::LINEAR,
                );
                self.tiles.insert(key, texture);
            }
        }

        ctx.request_repaint();

        egui::CentralPanel::default().show(ctx, |ui| {
            if elapsed < self.splash_duration {
                self.show_splash(ui);
                return;
            }

            let available_size = ui.available_size();
            let tile_size = 256.0f32;

            let center_tile = Self::tile_coords(self.center_lat, self.center_lon, self.zoom);
            let tiles_x = (available_size.x / tile_size).ceil() as i32 + 1;
            let tiles_y = (available_size.y / tile_size).ceil() as i32 + 1;

            let response = ui.allocate_response(available_size, egui::Sense::click_and_drag());

            if response.drag_started() {
                self.drag_start = Some(response.interact_pointer_pos.unwrap());
            }

            if let Some(drag_start) = self.drag_start {
                if let Some(current_pos) = response.interact_pointer_pos {
                    let delta = current_pos - drag_start;
                    let lat_rad = self.center_lat.to_radians();
                    let mpp = 156543.03 * lat_rad.cos() / 2.0_f64.powi(self.zoom as i32);
                    self.center_lon -= delta.x as f64 * mpp / 111320.0;
                    self.center_lat += delta.y as f64 * mpp / 110540.0;
                    self.drag_start = Some(current_pos);
                }
            }

            if response.drag_stopped() {
                self.drag_start = None;
            }

            let scroll = ctx.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::MouseWheel { delta, .. } => Some(delta.y),
                        _ => None,
                    })
                    .sum::<f32>()
            });

            if scroll != 0.0 {
                if scroll > 0.0 && self.zoom < 19 {
                    self.zoom += 1;
                } else if scroll < 0.0 && self.zoom > 1 {
                    self.zoom -= 1;
                }
                self.tiles.clear();
                self.loading.clear();
            }

            for dy in -tiles_y..=tiles_y {
                for dx in -tiles_x..=tiles_x {
                    self.request_tile(center_tile.0 + dx, center_tile.1 + dy, self.zoom);
                }
            }

            let painter = ui.painter();
            let rect = response.rect;
            let center = rect.center();

            for dy in -tiles_y..=tiles_y {
                for dx in -tiles_x..=tiles_x {
                    let tx = center_tile.0 + dx;
                    let ty = center_tile.1 + dy;
                    let key = (self.zoom, tx, ty);

                    let sx = center.x + (tx - center_tile.0) as f32 * tile_size;
                    let sy = center.y + (ty - center_tile.1) as f32 * tile_size;
                    let tile_rect = egui::Rect::from_min_size(
                        egui::pos2(sx - tile_size / 2.0, sy - tile_size / 2.0),
                        egui::vec2(tile_size, tile_size),
                    );

                    if let Some(texture) = self.tiles.get(&key) {
                        painter.image(
                            texture.id(),
                            tile_rect,
                            egui::Rect::from_min_size(
                                egui::pos2(0.0, 0.0),
                                egui::vec2(1.0, 1.0),
                            ),
                            egui::Color32::WHITE,
                        );
                    } else {
                        painter.rect_filled(tile_rect, 0.0, egui::Color32::from_gray(230));
                    }
                }
            }

            self.draw_marker(&painter, center, tile_size);

            let panel_rect = ui.max_rect();
            let btn_size = 36.0;
            let margin = 10.0;

            let loc_rect = egui::Rect::from_min_size(
                egui::pos2(
                    panel_rect.right() - margin - btn_size,
                    panel_rect.bottom() - margin - btn_size,
                ),
                egui::vec2(btn_size, btn_size),
            );

            let loc_text = if self.location_loading { "..." } else { "\u{2316}" };
            if ui
                .put(
                    loc_rect,
                    egui::Button::new(loc_text).min_size(egui::vec2(btn_size, btn_size)),
                )
                .clicked()
                && !self.location_loading
            {
                self.location_loading = true;
                let (location_tx, location_rx_placeholder) = mpsc::channel();
                self.location_rx = location_rx_placeholder;
                Self::fetch_my_location(location_tx);
            }

            let plus_rect = egui::Rect::from_min_size(
                egui::pos2(
                    panel_rect.right() - margin - btn_size,
                    panel_rect.bottom() - margin - btn_size * 2.0 - 8.0,
                ),
                egui::vec2(btn_size, btn_size),
            );
            let minus_rect = egui::Rect::from_min_size(
                egui::pos2(
                    panel_rect.right() - margin - btn_size,
                    panel_rect.bottom() - margin - btn_size * 3.0 - 12.0,
                ),
                egui::vec2(btn_size, btn_size),
            );

            if ui
                .put(
                    plus_rect,
                    egui::Button::new("+").min_size(egui::vec2(btn_size, btn_size)),
                )
                .clicked()
                && self.zoom < 19
            {
                self.zoom += 1;
                self.tiles.clear();
                self.loading.clear();
            }
            if ui
                .put(
                    minus_rect,
                    egui::Button::new("\u{2212}").min_size(egui::vec2(btn_size, btn_size)),
                )
                .clicked()
                && self.zoom > 1
            {
                self.zoom -= 1;
                self.tiles.clear();
                self.loading.clear();
            }

            ui.colored_label(
                egui::Color32::WHITE,
                format!(
                    "Zoom: {} | Lat: {:.4} | Lon: {:.4}",
                    self.zoom, self.center_lat, self.center_lon
                ),
            );
        });
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([800.0, 600.0])
            .with_title("OpenStreetMap Viewer"),
        ..Default::default()
    };
    eframe::run_native(
        "OSM Map Viewer",
        options,
        Box::new(|_cc| {
            let queue: Arc<Mutex<VecDeque<(i32, i32, u32)>>> =
                Arc::new(Mutex::new(VecDeque::new()));
            let (tx, rx) = mpsc::channel();
            let (_, location_rx_initial) = mpsc::channel();

            let initial_location = {
                let client = reqwest::blocking::Client::builder()
                    .user_agent("OsmMapViewer/1.0 (rust)")
                    .timeout(std::time::Duration::from_secs(3))
                    .build();
                if let Ok(client) = client {
                    client
                        .get("https://ipapi.co/json/")
                        .send()
                        .ok()
                        .and_then(|r| r.text().ok())
                        .and_then(|body| serde_json::from_str::<serde_json::Value>(&body).ok())
                        .and_then(|json| {
                            let lat = json["latitude"].as_f64()?;
                            let lon = json["longitude"].as_f64()?;
                            Some((lat, lon))
                        })
                } else {
                    None
                }
            }
            .unwrap_or((55.7558, 37.6173));

            let (lat, lon) = initial_location;

            let worker_queue = queue.clone();
            std::thread::spawn(move || {
                let client = reqwest::blocking::Client::builder()
                    .user_agent("OsmMapViewer/1.0 (rust)")
                    .build()
                    .unwrap();
                loop {
                    let job = worker_queue.lock().unwrap().pop_front();
                    match job {
                        Some((x, y, zoom)) => {
                            let url = format!(
                                "https://tile.openstreetmap.org/{}/{}/{}.png",
                                zoom, x, y
                            );
                            match client.get(&url).send() {
                                Ok(resp) => match resp.bytes() {
                                    Ok(bytes) => match image::load_from_memory(&bytes) {
                                        Ok(img) => {
                                            let rgba = img.to_rgba8();
                                            let _ = tx.send(LoadedTile {
                                                x,
                                                y,
                                                zoom,
                                                pixels: rgba.as_raw().clone(),
                                                width: rgba.width() as usize,
                                                height: rgba.height() as usize,
                                            });
                                        }
                                        Err(e) => eprintln!("image decode error: {e}"),
                                    },
                                    Err(e) => eprintln!("bytes error: {e}"),
                                },
                                Err(e) => eprintln!("request error: {e}"),
                            }
                        }
                        None => {
                            std::thread::sleep(std::time::Duration::from_millis(50));
                        }
                    }
                }
            });

            Ok(Box::new(MapApp {
                zoom: 14,
                center_lat: lat,
                center_lon: lon,
                tiles: HashMap::new(),
                loading: HashSet::new(),
                queue,
                receiver: rx,
                drag_start: None,
                start_time: Instant::now(),
                splash_duration: 3.0,
                logo_texture: None,
                my_location: Some(initial_location),
                location_rx: location_rx_initial,
                location_loading: false,
            }))
        }),
    )
}
