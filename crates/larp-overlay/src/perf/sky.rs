//! The panel's sky: the moon stands as high as the frame rate, and the frame times are the sea below it.

use super::PerfView;
use crate::{Canvas, Point, Rect, Rgb, Theme};

const MOON: Rgb = Rgb::hex(0xffffff);
const MOON_LOW: Rgb = Rgb::hex(0xbdbdbd);
const RADIUS: f32 = 18.0;
/// The moon touches the sea at 20 FPS and is at its height from 75.
const LOW_FPS: f32 = 20.0;
const HIGH_FPS: f32 = 75.0;
const SLOW_FPS: f32 = 27.0;

/// The sea's fill and its surface.
pub(super) fn sea(t: &Theme) -> (Rgb, Rgb) {
    (t.surface, Rgb::hex(0xc8c8c8))
}

/// How the game feels, in one word; none until there are frames enough to say.
pub(super) fn feel(view: &PerfView) -> Option<(&'static str, bool)> {
    let fps = view.frame_generation.as_ref().map(|f| f.fps).or(view.fps)?;
    let mut times: Vec<f32> = view.frames_ms.iter().copied().filter(|v| v.is_finite() && *v > 0.0).collect();
    if times.len() < 60 {
        return None;
    }
    if fps < SLOW_FPS {
        return Some(("Slow", true));
    }
    times.sort_unstable_by(f32::total_cmp);
    let median = times[times.len() / 2];
    let low = median / times[times.len() * 99 / 100];
    let late = times.iter().filter(|&&v| v > 1.8 * median).count();
    Some(if low < 0.45 || late * 100 > times.len() {
        ("Stuttering", true)
    } else if low < 0.65 {
        ("Uneven", true)
    } else {
        ("Smooth", false)
    })
}

fn height(view: &PerfView) -> f32 {
    let fps = view.frame_generation.as_ref().map(|f| f.fps).or(view.fps).filter(|f| f.is_finite());
    fps.map_or(0.0, |fps| ((fps - LOW_FPS) / (HIGH_FPS - LOW_FPS)).clamp(0.0, 1.0))
}

/// `r` ends at the horizon; the sea is drawn over the moon's lower half afterwards.
pub(super) fn draw(c: &mut Canvas, t: &Theme, r: Rect, view: &PerfView) {
    c.shade(r, t.bg, t.bg.mix(MOON, 0.15));
    let h = height(view);
    let at = Point::new(moon_x(r, view), r.bottom() - h * (r.height - 64.0));
    c.clipped(r, |c| {
        c.glow(at, 58.0, MOON, 0.35);
        c.disc(at, RADIUS, MOON, MOON_LOW);
    });
}

/// With generated frames the real rate stands beside the large figure, so the moon keeps to the edge.
fn moon_x(r: Rect, view: &PerfView) -> f32 {
    r.right() - if view.frame_generation.is_some() { 27.0 } else { 48.0 }
}

/// The horizon and the moon's light on the water, over the sea.
pub(super) fn light(c: &mut Canvas, r: Rect, view: &PerfView) {
    c.glow_line(Rect::new(r.x, r.y, r.width, 1.0), MOON, 0.35);
    c.glow_line(Rect::new(moon_x(r, view) - 15.0, r.y + 3.5, 30.0, 1.5), MOON, 0.5);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_follows_the_frames() {
        let word = |fps, frames: Vec<f32>| {
            feel(&PerfView { fps: Some(fps), frames_ms: frames, ..PerfView::default() }).map(|f| f.0)
        };
        let with = |slow: f32, every: usize| (0..600).map(|i| if i % every == 1 { slow } else { 16.0 }).collect();
        assert_eq!(word(60.0, vec![16.0; 600]), Some("Smooth"));
        assert_eq!(word(60.0, with(27.0, 50)), Some("Uneven"));
        assert_eq!(word(60.0, with(48.0, 40)), Some("Stuttering"));
        assert_eq!(word(22.0, vec![45.0; 600]), Some("Slow"));
        assert_eq!(word(60.0, vec![16.0; 10]), None);
        assert_eq!(word(f32::NAN, vec![f32::NAN; 600]), None);
    }

    #[test]
    fn the_moon_rises_with_the_rate() {
        let at = |fps| height(&PerfView { fps: Some(fps), ..PerfView::default() });
        assert_eq!((at(10.0), at(75.0), at(f32::INFINITY)), (0.0, 1.0, 0.0));
        assert!(at(30.0) < at(50.0));
    }
}
