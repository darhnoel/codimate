//! Drawing a picture that is not turned or skewed, a row at a time.
//!
//! `tiny_skia` draws a picture through a chain of general steps, eight pixels
//! at a time, and reads each of the four pixels around every point from the
//! source again. A full-screen backdrop is then most of the cost of a frame.
//! For a picture that is only moved and sized, the columns are the same on
//! every row, so they are worked out once. The sums are `tiny_skia`'s own, in
//! its order, so every byte is too: `the_rows_match_tiny_skia` holds it to that.

use tiny_skia::{Pixmap, PixmapRef, Transform};

/// Beyond these `tiny_skia` splits the frame into tiles, or clips a path
/// before it is drawn, and rounds elsewhere.
const LARGEST_FRAME: u32 = 8191;
const FARTHEST: f32 = 30_000.0;

/// Where the pixels of one row or column of the frame come from.
struct Reach {
    /// The first pixel of the frame that is covered.
    first: usize,
    /// For each covered one, the two pixels of the source it lies between and
    /// how much of each it takes.
    from: Vec<([usize; 2], [f32; 2])>,
}

impl Reach {
    /// `scale` and `shift` lead to the source, `size` long, from the frame's
    /// pixels `low` to `high`, which are where the picture's sides fall.
    fn new(low: f32, high: f32, limit: u32, scale: f32, shift: f32, size: u32) -> Self {
        let edge = |v: f32| ((((v * 64.0) as i32) + 32) >> 6).clamp(0, limit as i32) as usize;
        let (first, last) = (edge(low), edge(high));
        // The largest number below `size`.
        let end = f32::from_bits((size as f32).to_bits() - 1);
        let from = (first..last.max(first))
            .map(|i| {
                let at = (i as f32 + 0.5) * scale + shift;
                let next = at + 0.5;
                let part = next - next.floor();
                let before = at - 0.5;
                let pixel = |v: f32| v.max(0.0).min(end) as usize;
                ([pixel(before), pixel(before + 1.0)], [1.0 - part, part])
            })
            .collect();
        Self { first, from }
    }
}

/// One row of the source as numbers from 0 to 1, kept until another is asked
/// for: neighbouring rows of the frame mostly share theirs.
struct Row {
    number: usize,
    colours: Vec<[f32; 4]>,
    /// From the first pixel with anything in it to the last. A table in front
    /// of a scene is a picture as large as the frame, and mostly empty.
    seen: std::ops::Range<usize>,
}

impl Row {
    fn read(&mut self, number: usize, source: &[u8], width: usize) {
        if self.number == number {
            return;
        }
        self.number = number;
        let bytes = &source[number * width * 4..(number + 1) * width * 4];
        let full = |pixel: &[u8]| pixel != [0; 4];
        let first = bytes.chunks_exact(4).position(full).unwrap_or(width);
        let last = bytes
            .chunks_exact(4)
            .rposition(full)
            .map_or(first, |i| i + 1);
        // The row that was here before is wiped, so what is outside is empty.
        self.colours[self.seen.clone()].fill([0.0; 4]);
        self.seen = first..last;
        let pixels = bytes[first * 4..last * 4].chunks_exact(4);
        for (colour, pixel) in self.colours[first..last].iter_mut().zip(pixels) {
            for (c, p) in colour.iter_mut().zip(pixel) {
                *c = f32::from(*p) * (1.0 / 255.0);
            }
        }
    }
}

/// Rounds a number from 0 to 1 to a byte, a half to the even one, as the
/// processors `tiny_skia` runs on do.
#[inline(always)]
#[allow(clippy::manual_clamp)] // Held as `tiny_skia` holds it, a lowest then a highest.
fn byte(v: f32) -> u8 {
    // Added to this, a small number leaves its whole part in the low bits.
    const WHOLE: f32 = 12_582_912.0;
    (v.max(0.0).min(1.0) * 255.0 + WHOLE).to_bits() as u8
}

/// Draws `picture` as `tiny_skia`'s bilinear `draw_pixmap` would. False, and
/// nothing drawn, when it is turned, skewed or otherwise not for this.
pub(crate) fn draw_straight(
    canvas: &mut Pixmap,
    picture: PixmapRef,
    opacity: f32,
    placed: Transform,
) -> bool {
    let (width, height) = (canvas.width(), canvas.height());
    if placed.has_skew() || width > LARGEST_FRAME || height > LARGEST_FRAME {
        return false;
    }
    let (left, top) = (placed.tx, placed.ty);
    let right = picture.width() as f32 * placed.sx + placed.tx;
    let bottom = picture.height() as f32 * placed.sy + placed.ty;
    let sides = [left, top, right, bottom];
    if !sides.iter().all(|v| v.abs() < FARTHEST) || right - left < 1.0 || bottom - top < 1.0 {
        return false;
    }
    let Some(back) = placed.invert() else {
        return false;
    };
    // Only moved, it is copied, not mixed.
    if back.is_identity() || back.is_translate() {
        return false;
    }

    let columns = Reach::new(left, right, width, back.sx, back.tx, picture.width());
    let lines = Reach::new(top, bottom, height, back.sy, back.ty, picture.height());
    let wide = picture.width() as usize;
    let empty = || Row {
        number: usize::MAX,
        colours: vec![[0.0; 4]; wide],
        seen: 0..0,
    };
    let (mut above, mut below) = (empty(), empty());
    let opacity = opacity.clamp(0.0, 1.0);
    let out = canvas.data_mut();
    for (j, (rows, down)) in lines.from.iter().enumerate() {
        // Going down, the lower row becomes the upper one.
        if above.number != rows[0] && below.number == rows[0] {
            std::mem::swap(&mut above, &mut below);
        }
        above.read(rows[0], picture.data(), wide);
        below.read(rows[1], picture.data(), wide);
        // Nothing painted over a pixel leaves it as it is.
        let first = above.seen.start.min(below.seen.start);
        let last = above.seen.end.max(below.seen.end);
        let low = columns.from.partition_point(|(cols, _)| cols[1] < first);
        let high = columns.from.partition_point(|(cols, _)| cols[0] < last);
        if low >= high {
            continue;
        }
        let start = ((lines.first + j) * width as usize + columns.first + low) * 4;
        let line = &mut out[start..start + (high - low) * 4];
        for (pixel, (cols, across)) in line.chunks_exact_mut(4).zip(&columns.from[low..high]) {
            let corners = [
                (&above.colours[cols[0]], across[0] * down[0]),
                (&above.colours[cols[1]], across[1] * down[0]),
                (&below.colours[cols[0]], across[0] * down[1]),
                (&below.colours[cols[1]], across[1] * down[1]),
            ];
            let mut mixed = [0.0f32; 4];
            for (colour, share) in corners {
                for k in 0..4 {
                    mixed[k] += share * colour[k];
                }
            }
            if opacity != 1.0 {
                for v in &mut mixed {
                    *v *= opacity;
                }
            }
            let behind = 1.0 - mixed[3];
            for k in 0..4 {
                pixel[k] = byte(f32::from(pixel[k]) * (1.0 / 255.0) * behind + mixed[k]);
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::{Color, FilterQuality, PixmapPaint};

    /// Numbers that look random and are the same every time.
    struct Dice(u64);

    impl Dice {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn under(&mut self, n: u64) -> u64 {
            (self.next() >> 11) % n
        }

        /// Often a whole number, a half or a 64th, where rounding is decided.
        fn place(&mut self, low: f32, high: f32) -> f32 {
            let v = low + (high - low) * (self.under(1 << 20) as f32 / (1 << 20) as f32);
            match self.under(4) {
                0 => v.round(),
                1 => v.round() + 0.5,
                2 => (v * 64.0).round() / 64.0,
                _ => v,
            }
        }
    }

    fn picture(dice: &mut Dice) -> Pixmap {
        let (w, h) = (1 + dice.under(40) as u32, 1 + dice.under(40) as u32);
        let mut out = Pixmap::new(w, h).unwrap();
        let solid = dice.under(2) == 0;
        // Some have empty parts, as a cut-out picture does.
        let holes = dice.under(3) * 45;
        for pixel in out.data_mut().chunks_exact_mut(4) {
            let alpha = match (dice.under(100) < holes, solid) {
                (true, _) => 0,
                (false, true) => 255,
                (false, false) => dice.under(256),
            };
            for value in &mut pixel[..3] {
                *value = dice.under(alpha + 1) as u8;
            }
            pixel[3] = alpha as u8;
        }
        out
    }

    #[test]
    fn the_rows_match_tiny_skia() {
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
        let mut drawn = 0;
        for round in 0..20_000 {
            let source = picture(&mut dice);
            let (w, h) = (1 + dice.under(60) as u32, 1 + dice.under(60) as u32);
            let mut ours = Pixmap::new(w, h).unwrap();
            let shade = dice.under(256) as u8;
            ours.fill(Color::from_rgba8(
                shade,
                255 - shade,
                90,
                if dice.under(3) == 0 { 120 } else { 255 },
            ));
            let mut theirs = ours.clone();
            let opacity = if dice.under(2) == 0 {
                1.0
            } else {
                dice.under(101) as f32 / 100.0
            };
            let (x, y) = (dice.place(-30.0, 60.0), dice.place(-30.0, 60.0));
            let sx = dice.place(1.0, 90.0) / source.width() as f32;
            let sy = dice.place(1.0, 90.0) / source.height() as f32;
            let placed = Transform::from_row(sx, 0.0, 0.0, sy, x, y);
            if !draw_straight(&mut ours, source.as_ref(), opacity, placed) {
                continue;
            }
            drawn += 1;
            let paint = PixmapPaint {
                opacity,
                quality: FilterQuality::Bilinear,
                ..Default::default()
            };
            theirs.draw_pixmap(0, 0, source.as_ref(), &paint, placed, None);
            let wrong = ours
                .data()
                .iter()
                .zip(theirs.data())
                .position(|(a, b)| a != b);
            assert_eq!(
                wrong,
                None,
                "round {round}: {}x{} on {w}x{h}, {placed:?}, {opacity}",
                source.width(),
                source.height()
            );
        }
        assert!(drawn > 15_000, "only {drawn} were drawn by rows");
    }

    #[test]
    fn a_turned_picture_is_left_to_tiny_skia() {
        let mut canvas = Pixmap::new(20, 20).unwrap();
        let source = Pixmap::new(4, 4).unwrap();
        let turned = Transform::from_rotate(10.0);
        assert!(!draw_straight(&mut canvas, source.as_ref(), 1.0, turned));
    }
}
