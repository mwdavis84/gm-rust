//! Local context only. No tile requests, even for untrusted incoming messages.
use super::*;
use iced::widget::{column, image, lazy, responsive};
use std::sync::OnceLock;

const DATA: &[u8] = include_bytes!("../../assets/map/regions.bin");
const SCALE: i32 = 32;
const WIDTH: i32 = 360 * SCALE;
const HEIGHT: i32 = 180 * SCALE;
const PALETTE: [[u8; 4]; 6] = [
    [156, 207, 235, 255],
    [217, 232, 206, 255],
    [119, 187, 226, 255],
    [255, 253, 238, 255],
    [163, 168, 153, 255],
    [129, 132, 144, 255],
];

fn scanline(y: i32) -> &'static [u8] {
    let offset = |i: usize| u32::from_le_bytes(DATA[i..i + 4].try_into().unwrap()) as usize;
    let i = y.clamp(0, HEIGHT - 1) as usize * 4;
    &DATA[offset(i)..offset(i + 4)]
}

// Natural Earth road polylines in one-degree cells. Keep the viewport about
// 16 km across on a 300 px card. Generalized roads are for context only.
const LOCAL: f64 = 2048.;
const ROADS: &[u8] = include_bytes!("../../assets/map/roads.bin");
fn roads(lat: f64, lon: f64, w: i32, h: i32, aspect: f64) -> (String, Vec<(f32, f32, u16)>) {
    use std::fmt::Write;
    let mut path = String::new();
    let mut labels = Vec::new();
    let offset =
        |i: usize| u32::from_le_bytes(ROADS[i * 4..i * 4 + 4].try_into().unwrap()) as usize;
    let half_x = w as f64 / (2. * LOCAL * aspect);
    let half_y = h as f64 / (2. * LOCAL);
    for a in (lon - half_x).floor() as i32..=(lon + half_x).floor() as i32 {
        for b in ((lat - half_y).floor() as i32).max(-90)..=((lat + half_y).floor() as i32).min(89)
        {
            let cell = ((b + 90) * 360 + (a + 180).rem_euclid(360)) as usize;
            let mut data = &ROADS[offset(cell)..offset(cell + 1)];
            while !data.is_empty() {
                let route = u16::from_le_bytes([data[0], data[1]]);
                let len = data[2] as usize * 4;
                let coord = |v: &[u8]| i16::from_le_bytes([v[0], v[1]]) as f64 / 10000.;
                let mut last: Option<(f64, f64)> = None;
                for p in data[3..3 + len].as_chunks::<4>().0 {
                    let x = (w / 2) as f64 + (a as f64 + coord(p) - lon) * LOCAL * aspect;
                    let y = (h / 2) as f64 + (lat - b as f64 - coord(&p[2..])) * LOCAL;
                    if let Some((u, v)) = last
                        && u.max(x) >= 0.
                        && u.min(x) < w as f64
                        && v.max(y) >= 0.
                        && v.min(y) < h as f64
                    {
                        let _ = write!(path, "M{u:.1} {v:.1}L{x:.1} {y:.1}");
                        if route != 0 && labels.len() < 80 {
                            labels.push((((x + u) / 2.) as f32, ((y + v) / 2.) as f32, route));
                        }
                    }
                    last = Some((x, y));
                }
                data = &data[3 + len..];
            }
        }
    }
    (path, labels)
}

fn raster(lat: f64, lon: f64, w: i32, h: i32, aspect: f64, scale: f64) -> image::Handle {
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    let x0 = (lon + 180.) * SCALE as f64;
    let y0 = (90. - lat) * SCALE as f64;
    let ratio = SCALE as f64 / scale;
    let columns: Vec<_> = (0..w)
        .map(|i| {
            ((x0 + (i - w / 2) as f64 * ratio / aspect).round() as i32).rem_euclid(WIDTH) as u16
        })
        .collect();
    for j in 0..h {
        let line = scanline((y0 + (j - h / 2) as f64 * ratio).round() as i32);
        let mut runs = line;
        let mut previous = 0;
        for &x in &columns {
            if x < previous {
                runs = line;
            } // crossing the antimeridian
            while u16::from_le_bytes([runs[0], runs[1]]) <= x {
                runs = &runs[3..];
            }
            pixels.extend_from_slice(
                &PALETTE[if scale == LOCAL {
                    usize::from(runs[2] != 0)
                } else {
                    runs[2] as usize
                }],
            );
            previous = x;
        }
    }
    image::Handle::from_rgba(w as u32, h as u32, pixels)
}

type City = (f64, f64, &'static str);
fn cities() -> &'static [City] {
    static CITIES: OnceLock<Vec<City>> = OnceLock::new();
    CITIES.get_or_init(|| {
        include_str!("../../assets/map/cities.tsv")
            .lines()
            .map(|line| {
                let mut fields = line.splitn(3, '\t');
                (
                    fields.next().unwrap().parse().unwrap(),
                    fields.next().unwrap().parse().unwrap(),
                    fields.next().unwrap(),
                )
            })
            .collect()
    })
}

pub(super) fn preview(pin: &chat_service::Place, height: u16) -> View<'static> {
    let (lat, lon) = (pin.lat().to_bits(), pin.lng().to_bits());
    container(responsive(move |size| {
        let w = (size.width as u16).clamp(1, 340);
        lazy((lat, lon, w, height), |&(lat, lon, w, h)| {
            render(f64::from_bits(lat), f64::from_bits(lon), w as i32, h as i32)
        })
        .into()
    }))
    .width(Fill)
    .max_width(340)
    .height(height as f32)
    .clip(true)
    .into()
}

fn render(lat: f64, lon: f64, w: i32, h: i32) -> View<'static> {
    let aspect = lat.to_radians().cos().max(0.15);
    let (path, labels) = roads(lat, lon, w, h, aspect);
    // Without nearby road geometry, keep the context from the regional map.
    let (scale, distance) = if path.is_empty() {
        (SCALE as f64, 100)
    } else {
        (LOCAL, 2)
    };
    let mut map = stack![
        image(raster(lat, lon, w, h, aspect, scale))
            .width(w as f32)
            .height(h as f32)
    ];
    let (cx, cy) = ((w / 2) as f32, (h / 2) as f32);

    if !path.is_empty() {
        let content = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"><g fill="none" stroke-linecap="round"><path stroke="#b7b79d" stroke-width="5" d="{path}"/><path stroke="#fffef3" stroke-width="3" d="{path}"/></g></svg>"##
        );
        map = map.push(
            svg(svg::Handle::from_memory(content.into_bytes()))
                .width(w as f32)
                .height(h as f32),
        );
    }
    let mut occupied = vec![(0., h as f32 - 24., 73., h as f32)];
    let mut marked = Vec::new();
    for (x, y, route) in labels {
        if x < 20.
            || x > w as f32 - 20.
            || y < 12.
            || y > h as f32 - 12.
            || (x - cx).abs() < 45. && (y - cy).abs() < 38.
            || marked.contains(&route)
            || occupied
                .iter()
                .any(|&(l, t, r, b)| x + 24. > l && x - 24. < r && y + 12. > t && y - 12. < b)
        {
            continue;
        }
        marked.push(route);
        occupied.push((x - 20., y - 10., x + 20., y + 10.));
        map = map.push(
            container(
                container(text(route.to_string()).size(11).color(Color::WHITE))
                    .center_x(34)
                    .padding([2, 0])
                    .style(panel(rgb(0x486682), 5.)),
            )
            .padding(iced::Padding::ZERO.left(x - 17.).top(y - 9.)),
        );
        if marked.len() == 3 {
            break;
        }
    }
    if w > 80 && h > 30 && aspect > 0.15 {
        let bar = column![
            text(format!("{distance} km")).size(10).color(rgb(0x334756)),
            container(space())
                .width((scale * f64::from(distance) / 111.2) as f32)
                .height(2)
                .style(panel(rgb(0x334756), 1.))
        ]
        .spacing(1);
        map = map.push(
            container(
                container(bar)
                    .padding([2, 6])
                    .style(panel(Color::WHITE, 4.)),
            )
            .padding(iced::Padding::ZERO.left(6.).top(h as f32 - 25.)),
        );
    }
    for &(x, y, name) in cities() {
        let dx = (x - lon + 180.).rem_euclid(360.) - 180.;
        let x = cx + (dx * aspect * scale) as f32;
        let y = cy + ((lat - y) * scale) as f32;
        let half = name.chars().count() as f32 * 3.4 + 6.;
        let at_pin = (x - cx).abs() < 3. && (y - cy).abs() < 3.;
        if (!at_pin && (x - cx).abs() < half + 14. && y + 21. > cy - 28. && y - 3. < cy + 3.)
            || x < half
            || x + half > w as f32
            || y < 3.
            || y + 21. > h as f32
            || occupied
                .iter()
                .any(|&(l, t, r, b)| x + half > l && x - half < r && y + 21. > t && y - 3. < b)
        {
            continue;
        }
        occupied.push((x - half, y - 3., x + half, y + 21.));
        let ink = rgb(0x334756);
        let label = column![
            container(space().width(5).height(5)).style(panel(ink, 3.)),
            container(
                text(name)
                    .size(11)
                    .color(ink)
                    .wrapping(text::Wrapping::None)
            )
            .padding([0, 3])
            .style(panel(Color::WHITE.scale_alpha(0.84), 4.))
        ]
        .align_x(Center)
        .width(2. * half);
        map = map.push(container(label).padding(iced::Padding::ZERO.left(x - half).top(y - 2.5)));
        if occupied.len() == 6 {
            break;
        }
    }
    let marker = svg(svg::Handle::from_memory(br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 30"><path d="M12 29Q1 18 1 12a11 11 0 1 1 22 0Q23 18 12 29Z" fill="#d43549" stroke="white" stroke-width="1.7"/><circle cx="12" cy="12" r="4" fill="white"/></svg>"##.as_slice())).width(24).height(30);
    map.push(container(marker).padding(iced::Padding::ZERO.top(cy - 30.).left((cx - 12.).max(0.))))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn map_rows_cover_world_and_wrap_at_date_line() {
        for y in 0..HEIGHT {
            let mut prev = 0;
            let (runs, remainder) = scanline(y).as_chunks::<3>();
            assert!(remainder.is_empty());
            for run in runs {
                let end = u16::from_le_bytes([run[0], run[1]]);
                assert!(end > prev && (run[2] as usize) < PALETTE.len());
                prev = end;
            }
            assert_eq!(prev as i32, WIDTH);
        }
        for (lat, lon) in [(90., 180.), (-90., -180.), (0., 0.), (35.5951, -82.5515)] {
            let _ = render(lat, lon, 290, 120);
        }
        let (roads, labels) = roads(35.5951, -82.5515, 300, 128, 0.81);
        assert!(!roads.is_empty());
        assert!(labels.iter().any(|v| v.2 == 240));
        assert!(cities().iter().any(|c| c.2 == "Asheville"));
    }
}
