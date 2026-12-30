//! Keeping what stays still at the back of a film from being painted again.
//!
//! A frame is a list of commands, painted back to front. When the first of
//! them are those the frame before began with, so are the pixels they leave,
//! and a copy of those takes a fraction of the time. A film set in a room
//! repaints the room only when it, or the camera, moves.

use crate::raster::{bitmap_of, new_canvas, paint};
use crate::{Bitmap, RenderCommand, RenderFrame};
use codimate_layout::Viewport;
use std::sync::{Arc, Mutex};
use tiny_skia::Pixmap;

/// The first commands of some frame, painted.
struct Painted {
    viewport: Viewport,
    pixel_scale: f32,
    frame: Arc<RenderFrame>,
    count: usize,
    canvas: Pixmap,
}

#[derive(Default)]
struct Kept {
    painted: Option<Arc<Painted>>,
    /// The frame painted last, to see what the next has in common with it.
    last: Option<Arc<RenderFrame>>,
}

/// Paints the frames of one film. Threads may share it, in any order: what it
/// keeps decides how fast a frame is painted, never what it looks like.
#[derive(Default)]
pub struct Backdrop(Mutex<Kept>);

impl Backdrop {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The frame as [`rasterize_scaled`](crate::rasterize_scaled) paints it.
    #[must_use]
    pub fn rasterize(&self, frame: RenderFrame, pixel_scale: f32) -> Bitmap {
        let pixel_scale = pixel_scale.max(1.0);
        let frame = Arc::new(frame);
        let (painted, last) = {
            let mut kept = self.0.lock().expect("nothing panics while it is held");
            let last = kept.last.replace(frame.clone());
            (kept.painted.clone(), last)
        };

        let commands = &frame.commands[..];
        let start = painted.filter(|p| {
            p.viewport == frame.viewport
                && p.pixel_scale == pixel_scale
                && shared(&p.frame.commands[..p.count], commands) == p.count
        });
        let still = last.map_or(0, |last| shared(&last.commands, commands));

        let (mut canvas, mut count) = match &start {
            Some(p) => (p.canvas.clone(), p.count),
            None => (new_canvas(frame.viewport, pixel_scale), 0),
        };
        if still > count {
            paint(&mut canvas, &commands[count..still], pixel_scale);
            count = still;
            let painted = Arc::new(Painted {
                viewport: frame.viewport,
                pixel_scale,
                frame: frame.clone(),
                count,
                canvas: canvas.clone(),
            });
            self.0
                .lock()
                .expect("nothing panics while it is held")
                .painted = Some(painted);
        }
        paint(&mut canvas, &commands[count..], pixel_scale);
        bitmap_of(&canvas)
    }
}

/// How many commands two lists begin with in common.
fn shared(a: &[RenderCommand], b: &[RenderCommand]) -> usize {
    a.iter().zip(b).take_while(|(a, b)| is_same(a, b)).count()
}

fn is_same(a: &RenderCommand, b: &RenderCommand) -> bool {
    match (a, b) {
        // Looking through millions of pixels would take longer than painting.
        (
            RenderCommand::Image {
                pixels: a,
                transform: at,
                opacity: strength,
            },
            RenderCommand::Image {
                pixels: b,
                transform,
                opacity,
            },
        ) => Arc::ptr_eq(a, b) && at == transform && strength == opacity,
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rasterize_scaled;
    use codimate_core::{Color, Pixels};

    fn film() -> Vec<RenderFrame> {
        let room = Arc::new(Pixels {
            width: 3,
            height: 2,
            rgba: (0..24)
                .map(|i| if i % 4 == 3 { 255 } else { i * 9 })
                .collect(),
        });
        let picture = |x: f32| RenderCommand::Image {
            pixels: room.clone(),
            transform: [20.0, 0.0, 0.0, 20.0, x, 0.0],
            opacity: 1.0,
        };
        let ball = |x: f32| RenderCommand::Circle {
            x,
            y: 20.0,
            radius: 7.5,
            fill: Color::RED,
        };
        let seen = |commands: Vec<RenderCommand>| RenderFrame {
            name: "film".into(),
            elapsed_seconds: 0.0,
            viewport: Viewport::new(60.0, 40.0),
            commands,
        };
        let mut out = Vec::new();
        for i in 0..60 {
            let x = i as f32;
            out.push(seen(match i {
                // A ball in a still room, then one more thing that is still.
                0..=19 => vec![picture(0.0), ball(x)],
                20..=29 => vec![picture(0.0), ball(9.0), ball(x)],
                // The room moves, goes, and comes back behind another ball.
                30..=39 => vec![picture(x), ball(9.0)],
                40..=44 => vec![],
                45..=49 => vec![ball(x), picture(5.5)],
                _ => vec![picture(0.0), ball(12.0)],
            }));
        }
        out
    }

    #[test]
    fn a_frame_over_a_backdrop_is_the_frame() {
        for scale in [1.0, 1.5] {
            let backdrop = Backdrop::new();
            for (i, frame) in film().into_iter().enumerate() {
                let plain = rasterize_scaled(&frame, scale);
                assert!(backdrop.rasterize(frame, scale) == plain, "frame {i}");
            }
        }
    }

    #[test]
    fn the_order_and_the_thread_make_no_difference() {
        let backdrop = Backdrop::new();
        let film = film();
        std::thread::scope(|scope| {
            for turn in 0..4 {
                let (film, backdrop) = (&film, &backdrop);
                scope.spawn(move || {
                    for i in 0..film.len() * 5 {
                        let frame = &film[(i * 7 + turn * 13) % film.len()];
                        let plain = rasterize_scaled(frame, 1.0);
                        assert!(backdrop.rasterize(frame.clone(), 1.0) == plain);
                    }
                });
            }
        });
    }

    #[test]
    fn what_stays_still_is_kept() {
        let backdrop = Backdrop::new();
        for frame in film().into_iter().take(20) {
            let _ = backdrop.rasterize(frame, 1.0);
        }
        let kept = backdrop.0.lock().unwrap();
        assert_eq!(kept.painted.as_ref().map(|p| p.count), Some(1));
    }
}
