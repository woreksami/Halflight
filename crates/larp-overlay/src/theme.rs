//! Halflight's one look, obsidian: the same colours as the launcher (`launcher/src/theme.css`).

/// A display colour, as the launcher's CSS has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Rgb(pub [u8; 3]);

impl Rgb {
    pub const fn hex(v: u32) -> Self {
        Self([(v >> 16) as u8, (v >> 8) as u8, v as u8])
    }

    #[cfg(test)]
    fn luminance(self) -> f64 {
        let [r, g, b] = self.0.map(|channel| {
            let c = f64::from(channel) / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    #[cfg(test)]
    fn contrast(self, other: Self) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// This colour moved by `t` (0 to 1) towards `to`.
    pub fn mix(self, to: Rgb, t: f32) -> Self {
        Self(std::array::from_fn(|i| {
            let (a, b) = (f32::from(self.0[i]), f32::from(to.0[i]));
            (a + (b - a) * t).round().clamp(0.0, 255.0) as u8
        }))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    /// A panel's background.
    pub bg: Rgb,
    /// Cards and bars on it.
    pub panel: Rgb,
    /// Controls, and the selected row.
    pub surface: Rgb,
    pub hover: Rgb,
    pub line: Rgb,
    pub line_strong: Rgb,
    pub fg: Rgb,
    pub muted: Rgb,
    /// Tertiary captions and inactive glyphs.
    pub subtle: Rgb,
    pub accent: Rgb,
    /// Text on the accent.
    pub on_accent: Rgb,
    pub ok: Rgb,
    pub warn: Rgb,
    /// Text on the warning colour.
    pub on_warn: Rgb,
    pub danger: Rgb,
}

impl Theme {
    /// As more of the scene shows through, move secondary ink towards
    /// the foreground. Keep captions distinct.
    pub fn for_opacity(self, percent: u32) -> Self {
        let amount = (80 - percent.clamp(40, 80)) as f32 / 40.0;
        Self {
            muted: self.muted.mix(self.fg, amount * 0.8),
            subtle: self.subtle.mix(self.fg, amount * 0.6),
            ..self
        }
    }

    pub const OBSIDIAN: Self = Self {
        bg: Rgb::hex(0x0c0c0c),
        panel: Rgb::hex(0x121212),
        surface: Rgb::hex(0x181818),
        hover: Rgb::hex(0x222222),
        line: Rgb::hex(0x262626),
        line_strong: Rgb::hex(0x3e3e3e),
        fg: Rgb::hex(0xf2f2f2),
        muted: Rgb::hex(0xa3a3a3),
        subtle: Rgb::hex(0x6e6e6e),
        accent: Rgb::hex(0xf5f5f5),
        on_accent: Rgb::hex(0x0c0c0c),
        ok: Rgb::hex(0x7fa68a),
        warn: Rgb::hex(0xbfa06c),
        on_warn: Rgb::hex(0x1a1200),
        danger: Rgb::hex(0xbf7575),
    };

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secondary_ink_gains_contrast_only_below_default_opacity() {
        let base = Theme::OBSIDIAN;
        for percent in [80, 90, 100] {
            assert_eq!(base.for_opacity(percent), base, "{percent}");
        }
        let mut previous = base;
        for percent in [70, 60, 50, 40] {
            let t = base.for_opacity(percent);
            assert_eq!(Theme { muted: base.muted, subtle: base.subtle, ..t }, base);
            for bg in [base.bg, base.panel, base.surface] {
                assert!(t.muted.contrast(bg) > previous.muted.contrast(bg), "{percent}");
                assert!(t.subtle.contrast(bg) > previous.subtle.contrast(bg), "{percent}");
                assert!(t.fg.contrast(bg) > t.muted.contrast(bg));
                assert!(t.muted.contrast(bg) > t.subtle.contrast(bg));
            }
            previous = t;
        }
        assert_eq!(base.for_opacity(0), previous);
    }

    #[test]
    fn translucent_surfaces_keep_premultiplied_edges_and_solid_ink() {
        use crate::{Canvas, Point, Rect, Size, text::{Face, TextStyle}};
        let t = Theme::OBSIDIAN;
        for (opacity, alpha) in [(40, 102), (80, 204), (100, 255)] {
            let mut c = Canvas::panel(Size::new(144.0, 64.0), 1.0, t.bg, opacity);
            c.surface(Rect::new(12.0, 12.0, 56.0, 40.0), 4.0, t.panel);
            c.surface(Rect::new(76.0, 12.0, 56.0, 40.0), 4.0, t.surface);
            c.text(Point::new(19.0, 39.0), "60", TextStyle::new(Face::Bold, 24.0), t.fg);
            c.circle(Point::new(100.0, 32.0), 6.0, t.accent);
            c.outline(Rect::new(0.0, 0.0, 144.0, 64.0), 10.0, 1.0, t.line);
            let p = c.finish(10.0);
            let at = |x: usize, y: usize| (p.pixels[y * 144 + x], p.alpha[y * 144 + x]);
            for (x, colour) in [(6, t.bg), (61, t.panel), (118, t.surface)] {
                let rgb = colour.0.map(|v| ((u16::from(v) * u16::from(alpha) + 127) / 255) as u8);
                assert_eq!(at(x, 32), (rgb, alpha), "{opacity}");
            }
            assert_eq!(at(100, 32), (t.accent.0, 255));
            assert_eq!(at(72, 0), (t.line.0, 255));
            assert_eq!(at(0, 0), ([0; 3], 0));
            assert!((0..10).any(|x| (1..255).contains(&at(x, 0).1)));
            assert!((15..50).any(|y| (18..55).any(|x| at(x, y) == (t.fg.0, 255))));
            assert!(p.pixels.iter().zip(&p.alpha).all(|(rgb, a)| rgb.iter().all(|v| v <= a)));
            for y in 0..10 {
                for x in 0..10 {
                    assert_eq!(at(x, y), at(143 - x, 63 - y));
                }
            }
        }
    }

    #[test]
    fn matches_the_launcher() {
        let css = include_str!("../../../launcher/src/theme.css");
        let t = Theme::OBSIDIAN;
        for (token, Rgb([r, g, b])) in [
            ("bg", t.bg), ("bg-elevated", t.panel), ("surface", t.surface), ("surface-hover", t.hover),
            ("border", t.line), ("border-strong", t.line_strong), ("fg", t.fg), ("fg-muted", t.muted),
            ("fg-subtle", t.subtle), ("accent", t.accent), ("accent-fg", t.on_accent), ("ok", t.ok),
            ("warn", t.warn), ("danger", t.danger),
        ] {
            let rule = format!("--{token}: #{r:02x}{g:02x}{b:02x};");
            assert!(css.contains(&rule), "{rule}");
        }
    }

    #[test]
    fn text_has_contrast_on_its_surfaces() {
        let theme = Theme::OBSIDIAN;
        assert!(theme.on_accent.contrast(theme.accent) >= 4.5);
        assert!(theme.on_warn.contrast(theme.warn) >= 4.5);
        for surface in [theme.bg, theme.panel, theme.surface, theme.hover] {
            assert!(theme.muted.contrast(surface) >= 4.5, "on {surface:?}");
            assert!(theme.warn.contrast(surface) >= 4.5, "warning on {surface:?}");
        }
    }
}
