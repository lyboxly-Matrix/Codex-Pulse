//! Cover-cropped opaque JPEG photos for a top-down 32-bit DIB.
use super::Image;

const RGB32: i32 = 0x0002_2009; // PixelFormat32bppRGB

#[repr(C)]
#[derive(Default)]
struct BitmapData {
    width: u32,
    height: u32,
    stride: i32,
    format: i32,
    scan0: isize,
    reserved: usize,
}

#[link(name = "gdiplus")]
extern "system" {
    fn GdipBitmapLockBits(
        image: isize,
        rect: &[i32; 4],
        flags: u32,
        format: i32,
        data: &mut BitmapData,
    ) -> i32;
    fn GdipBitmapUnlockBits(image: isize, data: &mut BitmapData) -> i32;
}

#[derive(Clone, Copy)]
struct Tap {
    lo: u32,
    hi: u32,
    fraction: u32,
}

fn tap(i: u32, size: u32, source: u32, scale: f64) -> Tap {
    sample(i, size, source, scale, 0.5)
}

fn sample(i: u32, size: u32, source: u32, scale: f64, anchor: f64) -> Tap {
    // Map pixel centers, replicating the edge pixel beyond the outer centers.
    let last = source - 1;
    let crop = source as f64 - size as f64 * scale;
    let p =
        ((i as f64 + 0.5 - size as f64 * 0.5) * scale + last as f64 * 0.5 + (anchor - 0.5) * crop)
            .clamp(0., last as f64);
    let lo = p as u32;
    Tap {
        lo,
        hi: (lo + 1).min(last),
        fraction: ((p - lo as f64) * 256. + 0.5) as u32,
    }
}

// Parallel RGB interpolation in three 16-bit lanes. The coefficients add up
// to 256, so even the largest sum plus the rounding bias fits in one lane.
const LANES: u64 = 0x00ff_00ff_00ff;

#[inline]
fn spread(px: u32) -> u64 {
    (px & 0xff00ff) as u64 | ((px & 0xff00) as u64) << 24
}

#[inline]
fn mix(a: u64, b: u64, fraction: u32) -> u64 {
    let delta = b.wrapping_sub(a).wrapping_mul(fraction as u64);
    (((a << 8).wrapping_add(delta) + 0x0080_0080_0080) >> 8) & LANES
}

#[inline]
fn rgb(pixel: u64) -> u32 {
    0xff00_0000 | pixel as u32 | ((pixel >> 24) as u32 & 0xff00)
}

// Apply a full-width studio tint while the output row is already hot.
#[derive(Clone, Copy)]
pub(super) struct Tint(pub u32, pub u32, pub f32);
impl Tint {
    fn at(self, y: usize, height: u32) -> (u64, u32) {
        let t = (((y as f32 + 0.5 + self.2) / (height as f32 + 2. * self.2)) * 256.).round() as u32;
        let a = ((self.0 >> 24) * (256 - t) + (self.1 >> 24) * t + 128) >> 8;
        (mix(spread(self.0), spread(self.1), t), a + (a >> 7))
    }
}
unsafe fn scale_into(
    src: &BitmapData,
    dst: &mut [u32],
    width: usize,
    scale: f64,
    anchor: f64,
    tint: Option<Tint>,
) -> bool {
    if src.scan0 == 0
        || src.scan0 & 3 != 0
        || src.stride & 3 != 0
        || src.stride.unsigned_abs() / 4 < src.width
        || src.format != RGB32
    {
        return false;
    }
    // Scan0 is the first logical row even for a bottom-up source.
    let row = |y: u32| {
        let start = (src.scan0 as *const u8).offset(y as isize * src.stride as isize);
        std::slice::from_raw_parts(start.cast::<u32>(), src.width as usize)
    };
    let height = (dst.len() / width) as u32;
    if src.width as usize == width && src.height == height && tint.is_none() {
        for (y, line) in dst.chunks_exact_mut(width).enumerate() {
            for (out, px) in line.iter_mut().zip(row(y as u32)) {
                *out = *px | 0xff00_0000;
            }
        }
        return true;
    }

    // A single allocation contains the fixed horizontal mapping and the
    // horizontally interpolated values for the two most recent source rows.
    let mut columns = Vec::new();
    if columns.try_reserve_exact(width).is_err() {
        return false;
    }
    columns.extend((0..width as u32).map(|i| {
        let x = tap(i, width as u32, src.width, scale);
        (x.lo, x.fraction, [0u64; 2])
    }));
    // Adjacent source rows always occupy different slots.
    let mut cached = [u32::MAX; 2];
    for (y, line) in dst.chunks_exact_mut(width).enumerate() {
        let v = sample(y as u32, height, src.height, scale, anchor);
        for sy in [v.lo, v.hi] {
            let slot = sy as usize & 1;
            if cached[slot] != sy {
                let pixels = row(sy);
                for (lo, frac, pair) in &mut columns {
                    let l = *lo as usize;
                    let r = (l + 1).min(pixels.len() - 1);
                    pair[slot] = mix(spread(pixels[l]), spread(pixels[r]), *frac);
                }
                cached[slot] = sy;
            }
        }
        let top = v.lo as usize & 1;
        let bottom = v.hi as usize & 1;
        if let Some(t) = tint {
            let (ink, alpha) = t.at(y, height);
            for (out, &(_, _, pair)) in line.iter_mut().zip(&columns) {
                *out = rgb(mix(mix(pair[top], pair[bottom], v.fraction), ink, alpha));
            }
        } else {
            for (out, &(_, _, pair)) in line.iter_mut().zip(&columns) {
                *out = rgb(mix(pair[top], pair[bottom], v.fraction));
            }
        }
    }
    true
}

/// The caller owns a writable, tightly packed DIB of width * height pixels
/// and must finish any pending GDI operations on it before writing directly.
pub(super) unsafe fn fill_region(
    image: &Image,
    bits: isize,
    width: i32,
    height: i32,
    y_anchor: f64,
) -> bool {
    fill(image, bits, width, height, y_anchor, None)
}
pub(super) unsafe fn fill(
    image: &Image,
    bits: isize,
    width: i32,
    height: i32,
    y_anchor: f64,
    tint: Option<Tint>,
) -> bool {
    let (sw, sh) = (image.w as i32, image.h as i32);
    if image.img == 0
        || sw <= 0
        || sh <= 0
        || bits == 0
        || bits & 3 != 0
        || width <= 0
        || height <= 0
        || !(0.0..=1.0).contains(&y_anchor)
    {
        return false;
    }
    let n = width as usize * height as usize;
    if n > isize::MAX as usize / 4 {
        return false;
    }
    let scale = (sw as f64 / width as f64).min(sh as f64 / height as f64);
    let mut src = BitmapData::default();
    if GdipBitmapLockBits(image.img, &[0, 0, sw, sh], 1, RGB32, &mut src) != 0 {
        return false;
    }
    let ok = src.width == sw as u32
        && src.height == sh as u32
        && scale_into(
            &src,
            std::slice::from_raw_parts_mut(bits as *mut u32, n),
            width as usize,
            scale,
            y_anchor,
            tint,
        );
    GdipBitmapUnlockBits(image.img, &mut src) == 0 && ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centered_crop_and_clamped_edges() {
        let crop = tap(0, 2, 4, 1.);
        assert_eq!((crop.lo, crop.fraction), (1, 0));
        let first = tap(0, 4, 2, 0.5);
        let last = tap(3, 4, 2, 0.5);
        assert_eq!((first.lo, first.fraction), (0, 0));
        assert_eq!((last.lo, last.hi), (1, 1));
        assert_eq!(tap(1, 4, 2, 0.5).fraction, 64);
    }

    #[test]
    fn weather_crop_offsets_only_the_unused_height() {
        // A 4-pixel-high crop from 10 leaves 6 pixels to distribute.
        let top = sample(0, 4, 10, 1., 0.19);
        assert_eq!((top.lo, top.fraction), (1, 36));
        assert_eq!(sample(0, 4, 10, 1., 0.5).lo, 3);
        assert_eq!(sample(0, 4, 10, 1., 1.).lo, 6);
        assert_eq!(sample(0, 4, 4, 1., 0.19).lo, 0);
    }

    #[test]
    fn tint_interpolates_color_and_coverage_independently() {
        let gradient = Tint(0x00ff0000, 0xff0000ff, 1.5);
        let (color, opacity) = gradient.at(10, 21);
        assert_eq!(rgb(color), 0xff800080);
        assert!((128..=129).contains(&opacity));
        assert_eq!(Tint(0, 0, 1.).at(0, 1).1, 0);
        assert_eq!(Tint(u32::MAX, u32::MAX, 1.).at(0, 1).1, 256);
    }
    #[test]
    fn independent_rgb_channels_ignore_source_alpha() {
        let (a, b) = (spread(0x22ff0080), spread(0x0000ff00));
        assert_eq!(rgb(mix(a, b, 0)), 0xffff0080);
        assert_eq!(rgb(mix(a, b, 128)), 0xff808040);
        assert_eq!(rgb(mix(a, b, 256)), 0xff00ff00);
        assert_eq!(
            rgb(mix(spread(0xffffff), spread(0xffffff), 135)),
            0xffffffff
        );
    }
}
