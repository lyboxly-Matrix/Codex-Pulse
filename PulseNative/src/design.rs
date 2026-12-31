//! Responsive grid shared by the Rust workspace and its layout tests.
#[derive(Default)]
pub struct Grid {
    pub columns: i32,
    pub rows: i32,
    pub last: i32,
    pub height: f64,
    pub width_normal: f64,
    pub height_normal: f64,
    pub width_last: f64,
    pub height_last: f64,
}
pub fn grid(count: i32, w: f64, h: f64, bar: f64, fit: bool) -> Grid {
    if count <= 0 || count > 6 || w < 1.0 || h < 1.0 {
        return Grid::default();
    }
    let mut columns = (w / 560.0) as i32;
    columns = columns.clamp(1, count);
    // Pick the largest common scale which displays every panel without clipping.
    if fit {
        let mut best = 0.0;
        for c in 1..=count {
            let r = (count + c - 1) / c;
            let scale = ((w / c as f64 - 8.0) / 690.0).min((h / r as f64 - 8.0) / 606.0);
            if scale > best {
                best = scale;
                columns = c;
            }
        }
    }
    let rows = (count + columns - 1) / columns;
    let last = count - (rows - 1) * columns;
    let available = (h / rows as f64).floor();
    let room = w - if !fit && available < 511.0 { bar } else { 0.0 };
    let height = (available - 9.0).max(if fit { 1.0 } else { 502.0 });
    let size = |items: i32| {
        let width = room / items as f64 - 8.0;
        let zoom = (width / 690.0).min(height / 606.0).clamp(0.01, 1.0);
        (
            (width / zoom).clamp(690.0, 1550.0),
            (height / zoom).clamp(606.0, 900.0),
        )
    };
    let (width_normal, height_normal) = size(columns);
    let (width_last, height_last) = size(last);
    Grid {
        columns,
        rows,
        last,
        height,
        width_normal,
        height_normal,
        width_last,
        height_last,
    }
}
#[derive(Debug, Clone, Copy)]
pub struct Tile {
    pub page: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub zoom: f32,
}
impl Tile {
    fn new(page: usize, x: f32, y: f32, w: f32, h: f32) -> Self {
        let (min_w, min_h) = match page {
            0 => (735., 425.),
            2 => (700., 290.),
            _ => (706., 609.),
        };
        let zoom = (w / min_w).min(h / min_h).min(1.);
        Self {
            page,
            x,
            y,
            w,
            h,
            zoom,
        }
    }
}

// A month and a time series use horizontal space well. Give the remaining
// (usually weather) page the uninterrupted height it needs for its rows.
pub fn dashboard(ids: &[usize], w: f32, h: f32, fit: bool) -> Option<[Tile; 3]> {
    if ids.len() != 3
        || !ids.contains(&0)
        || !ids.contains(&2)
        || w < 120.
        || h < 120.
        || (!fit && (w < 1080. || h < 570.))
    {
        return None;
    }
    let other = *ids.iter().find(|&&id| id != 0 && id != 2)?;
    let gap = (w.min(h) * 0.016).clamp(6., 14.).round();
    if w / h < 1.08 {
        let unit = (h - 2. * gap) / 1324.;
        let net = (425. * unit).round();
        let month = (290. * unit).round();
        return Some([
            Tile::new(0, 0., 0., w, net),
            Tile::new(other, 0., net + gap, w, h - net - month - 2. * gap),
            Tile::new(2, 0., h - month, w, month),
        ]);
    }
    if w / h > 2.7 {
        return None;
    }
    let left = ((w - gap) * 0.54).round();
    let top = ((h - gap) * 0.59).round();
    Some([
        Tile::new(0, 0., 0., left, top),
        Tile::new(2, 0., top + gap, left, h - top - gap),
        Tile::new(other, left + gap, 0., w - left - gap, h),
    ])
}

// Minimum logical sizes of the compact renderers. Calendar and quotes can
// share a row with a holdings table without forcing all three to table width.
const COMPACT: [(f32, f32); 6] = [
    (735., 425.),
    (760., 455.),
    (390., 330.),
    (495., 330.),
    (620., 330.),
    (570., 330.),
];

pub fn overview(ids: &[usize], w: f32, h: f32, fit: bool) -> Option<Vec<Tile>> {
    if !matches!(ids.len(), 4 | 5) || w < 120. || h < 120. {
        return None;
    }
    // Reserve the first two places for the longer trend and weather data.
    // If one is off, promote the widest selected table in its place.
    let mut pages = ids.to_vec();
    if ids.contains(&0) ^ ids.contains(&1) {
        let index = pages
            .iter()
            .position(|&p| p == 4)
            .unwrap_or(pages.len() - 1);
        let table = pages.remove(index);
        pages.insert(1, table);
    }
    let gap = (w.min(h) * 0.016).clamp(6., 14.).round();
    let layouts: &[&[usize]] = if pages.len() == 4 {
        &[&[2, 2], &[1, 1, 2], &[1, 1, 1, 1], &[4]]
    } else {
        &[&[2, 3], &[1, 2, 2], &[1, 1, 1, 2], &[1, 1, 1, 1, 1], &[5]]
    };
    let row_height = |row: &[usize]| row.iter().map(|&i| COMPACT[i].1).fold(0., f32::max);
    // Prefer aligned halves for a pair. More crowded rows use actual content widths.
    let weight = |page: usize, count: usize| if count == 2 { 1. } else { COMPACT[page].0 };
    let mut best = 0.;
    let mut selected = &[][..];
    let mut total_height = 0.;
    for &layout in layouts {
        let mut remaining = &pages[..];
        let mut scale = f32::MAX;
        let mut height = 0.;
        for &n in layout {
            let (row, rest) = remaining.split_at(n);
            remaining = rest;
            height += row_height(row);
            let span = w - gap * (n - 1) as f32;
            let sum: f32 = row.iter().map(|&i| weight(i, n)).sum();
            for &i in row {
                scale = scale.min(span * weight(i, n) / sum / COMPACT[i].0);
            }
        }
        scale = scale.min((h - gap * (layout.len() - 1) as f32) / height);
        if scale > best {
            best = scale;
            selected = layout;
            total_height = height;
        }
    }
    // Readable mode keeps full, scrollable pages when the window is small.
    if !fit && best < 0.82 {
        return None;
    }
    let body = h - gap * (selected.len() - 1) as f32;
    let mut tiles = Vec::with_capacity(pages.len());
    let mut remaining = &pages[..];
    let mut y = 0.;
    for &n in selected {
        let (row, rest) = remaining.split_at(n);
        remaining = rest;
        let height = if rest.is_empty() {
            h - y
        } else {
            (body * row_height(row) / total_height).round()
        };
        let span = w - gap * (n - 1) as f32;
        let sum: f32 = row.iter().map(|&i| weight(i, n)).sum();
        let mut x = 0.;
        for (j, &page) in row.iter().enumerate() {
            let width = if j + 1 == n {
                w - x
            } else {
                (span * weight(page, n) / sum).round()
            };
            let (min_w, min_h) = COMPACT[page];
            tiles.push(Tile {
                page,
                x,
                y,
                w: width,
                h: height,
                zoom: (width / min_w).min(height / min_h).min(1.),
            });
            x += width + gap;
        }
        y += height + gap;
    }
    Some(tiles)
}

#[test]
fn all_four_and_five_page_selections_fit() {
    for mask in 1u32..64 {
        let ids: Vec<_> = (0..6).filter(|i| mask & (1 << i) != 0).collect();
        if !matches!(ids.len(), 4 | 5) {
            continue;
        }
        for (w, h) in [
            (1394., 758.),
            (1181., 727.),
            (685., 530.),
            (730., 1490.),
            (2950., 580.),
            (945.5, 669.5),
        ] {
            let tiles = overview(&ids, w, h, true).unwrap();
            let mut found: Vec<_> = tiles.iter().map(|t| t.page).collect();
            found.sort_unstable();
            assert_eq!(ids, found);
            for (i, t) in tiles.iter().enumerate() {
                let (mw, mh) = COMPACT[t.page];
                assert!(t.zoom > 0. && t.w / t.zoom >= mw - 0.01 && t.h / t.zoom >= mh - 0.01);
                assert!(t.x >= 0. && t.y >= 0. && t.x + t.w <= w + 0.01 && t.y + t.h <= h + 0.01);
                for u in &tiles[..i] {
                    assert!(
                        t.x >= u.x + u.w
                            || u.x >= t.x + t.w
                            || t.y >= u.y + u.h
                            || u.y >= t.y + t.h
                    );
                }
            }
            if w == 1394. {
                assert_eq!(tiles.iter().filter(|t| t.y == 0.).count(), 2);
                assert!(tiles.iter().all(|t| t.zoom >= 0.8));
            }
        }
        assert!(overview(&ids, 730., 550., false).is_none());
    }
}

#[test]
fn dashboard_keeps_all_panels_usable() {
    for (w, h) in [
        (1394., 758.),
        (1181., 727.),
        (730., 850.),
        (980., 570.),
        (1660., 690.),
    ] {
        let tiles = dashboard(&[0, 1, 2], w, h, true).unwrap();
        for (i, t) in tiles.iter().enumerate() {
            assert!(t.x >= 0. && t.y >= 0. && t.x + t.w <= w && t.y + t.h <= h);
            assert!(t.w / t.zoom >= 699.9 && t.h / t.zoom >= [424.9, 608.9, 289.9][t.page]);
            for u in &tiles[..i] {
                assert!(
                    t.x >= u.x + u.w || u.x >= t.x + t.w || t.y >= u.y + u.h || u.y >= t.y + t.h
                );
            }
        }
    }
    assert!(dashboard(&[0, 1, 2], 1394., 758., true)
        .unwrap()
        .iter()
        .all(|t| t.zoom >= 0.89));
    assert!(dashboard(&[0, 1, 2], 790., 500., false).is_none());
    assert!(dashboard(&[0, 1, 4], 1394., 758., true).is_none());
}

#[test]
fn uneven_panels() {
    let a = grid(5, 2100., 1250., 17., true);
    assert_eq!((a.columns, a.rows, a.last), (3, 2, 2));
    assert!(a.width_last > a.width_normal);
    let b = grid(6, 950., 690., 17., false);
    assert_eq!((b.columns, b.rows, b.height), (1, 6, 502.));
}
