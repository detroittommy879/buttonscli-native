//! "Copied to clipboard": a label near the pointer after a terminal copy
//! (copy on selection, right-click copy, the Copy shortcut). It sits on a
//! fully opaque, feathered backing (the terminal text backing renderer at
//! opacity 100%), so it stays readable over any shader, with a thin accent
//! outline around that cloud. Its typeface is the pane hover label's
//! (Settings → Terminal hover label), at a smaller size.

use super::*;

/// How long the label stays solid, then how long it fades.
const SOLID_SECONDS: f64 = 1.2;
const FADE_SECONDS: f64 = 0.8;
const FEATHER: f32 = 22.0;

/// Text size for a hover label of `hover_size` points: three quarters of it,
/// kept between 18 and 26 so it is always clearly bigger than UI text.
pub(super) fn toast_size(hover_size: f32) -> f32 {
    if hover_size.is_finite() {
        (hover_size * 0.75).clamp(18.0, 26.0)
    } else {
        21.0
    }
}

/// Opacity of the toast `age` seconds after the copy; `None` once gone.
pub(super) fn toast_alpha(age: f64) -> Option<f32> {
    if !(0.0..SOLID_SECONDS + FADE_SECONDS).contains(&age) {
        return None;
    }
    if age <= SOLID_SECONDS {
        return Some(1.0);
    }
    Some((1.0 - (age - SOLID_SECONDS) / FADE_SECONDS).clamp(0.0, 1.0) as f32)
}

impl ButtonsApp {
    pub(super) fn copied_toast(&mut self, ctx: &egui::Context) {
        let Some((at, pos)) = egui_term::last_copied(ctx) else {
            return;
        };
        let now = ctx.input(|input| input.time);
        let Some(alpha) = toast_alpha(now - at) else {
            return;
        };
        if alpha < 1.0 {
            ctx.request_repaint();
        } else {
            let remaining = (SOLID_SECONDS - (now - at)).max(0.0);
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(remaining));
        }
        let colors = self.colors();
        let text = crate::i18n::literal(&self.locale, "Copied to clipboard");
        let zone = &self.preferences.pane_hover_label.font;
        let font = egui::FontId::new(
            toast_size(zone.size),
            self.font_catalog.font_family(zone, false),
        );
        let galley = ctx.fonts(|fonts| {
            fonts.layout_no_wrap(text.to_string(), font, colors.text.gamma_multiply(alpha))
        });
        let screen = ctx.screen_rect();
        let anchor = pos.unwrap_or(screen.center());
        // Above and right of the pointer, kept on screen with room for the feather.
        let margin = FEATHER + 14.0;
        let size = galley.size();
        let min = egui::pos2(
            (anchor.x + 12.0).clamp(
                screen.left() + margin,
                (screen.right() - margin - size.x).max(screen.left() + margin),
            ),
            (anchor.y - size.y - 18.0).clamp(
                screen.top() + margin,
                (screen.bottom() - margin - size.y).max(screen.top() + margin),
            ),
        );
        let rect = egui::Rect::from_min_size(min, size);
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::new("copied-to-clipboard-toast"),
        ));
        let backing = rect.expand2(egui::vec2(10.0, 4.0));
        painter.extend(egui_term::backing_shapes(
            backing,
            colors.canvas,
            alpha,
            FEATHER,
        ));
        // The outline traces the soft edge of the backing: a pill shape.
        let outline = backing.expand(FEATHER * 0.45);
        painter.rect_stroke(
            outline,
            outline.height() / 2.0,
            Stroke::new(1.5_f32, colors.accent.gamma_multiply(0.85 * alpha)),
            egui::StrokeKind::Middle,
        );
        painter.galley(rect.min, galley, colors.text);
    }
}

#[cfg(test)]
mod tests {
    use super::{toast_alpha, toast_size};

    #[test]
    fn copied_toast_text_follows_the_hover_label_size() {
        assert_eq!(toast_size(28.0), 21.0);
        assert_eq!(toast_size(8.0), 18.0);
        assert_eq!(toast_size(64.0), 26.0);
        assert_eq!(toast_size(f32::NAN), 21.0);
    }

    #[test]
    fn copied_toast_stays_solid_then_fades_away() {
        assert_eq!(toast_alpha(-0.1), None);
        assert_eq!(toast_alpha(0.0), Some(1.0));
        assert_eq!(toast_alpha(1.2), Some(1.0));
        assert!(toast_alpha(1.6).is_some_and(|alpha| alpha > 0.0 && alpha < 1.0));
        assert_eq!(toast_alpha(2.0), None);
    }
}
