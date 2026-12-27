//! Shared desktop type scale and four functional palettes.
// Warm neutral surfaces; sage actions; slate progress; clay warnings.
use eframe::egui::*;
pub const INK: Color32 = Color32::from_rgb(38, 41, 39);
pub const MUTED: Color32 = Color32::from_rgb(90, 94, 91);
pub const LINE: Color32 = Color32::from_rgb(214, 217, 212);
// Keep control outlines stronger than list dividers at every zoom level.
pub const EDGE: Color32 = Color32::from_rgb(163, 170, 164);
pub const PALE: Color32 = Color32::from_rgb(247, 247, 244);
pub const WHITE: Color32 = Color32::WHITE;
pub const TEAL: Color32 = Color32::from_rgb(64, 95, 85);
pub const TINT: Color32 = Color32::from_rgb(231, 238, 233);
pub const BLUE: Color32 = Color32::from_rgb(74, 95, 115);
pub const RUST: Color32 = Color32::from_rgb(148, 69, 53);

pub fn button_edge(fill: Color32) -> Color32 {
    match fill {
        TEAL | RUST => INK,
        TINT => TEAL,
        _ => EDGE,
    }
}

/// The supporting pane takes the smaller golden section at normal window sizes.
pub fn support_width(total: f32) -> f32 {
    (total * 0.381_966).round().clamp(352., 600.)
}

pub fn choice(ui: &mut Ui, selected: bool, text: impl Into<String>) -> Response {
    let fill = if selected { TINT } else { WHITE };
    ui.add(
        Button::new(RichText::new(text.into()).color(if selected { TEAL } else { INK }))
            .selected(selected)
            .frame(true)
            .stroke(Stroke::new(1_f32, button_edge(fill))),
    )
}

pub fn install(ctx: &Context, mut fonts: FontDefinitions) {
    for (name, family, bytes) in [
        (
            "body-sc",
            FontFamily::Proportional,
            &include_bytes!("../assets/fonts/AnchorSansSC-Regular.ttf")[..],
        ),
        (
            "semibold-sc",
            FontFamily::Name("Bold".into()),
            &include_bytes!("../assets/fonts/AnchorSansSC-Semibold.ttf")[..],
        ),
    ] {
        fonts
            .font_data
            .insert(name.into(), FontData::from_static(bytes).into());
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, name.into());
    }
    ctx.set_fonts(fonts);
    ctx.set_visuals(Visuals::light());
    ctx.all_styles_mut(|s| {
        // Do not let egui snap a pointer in the gutter to a nearby action.
        s.interaction.interact_radius = 0.;
        s.spacing.button_padding = vec2(14., 7.);
        s.spacing.item_spacing = vec2(10., 10.);
        s.spacing.interact_size = vec2(40., 36.);
        s.spacing.icon_width = 18.;
        s.spacing.icon_spacing = 8.;
        s.spacing.scroll.bar_width = 7.;
        s.animation_time = 0.14;
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(16.));
        s.text_styles
            .insert(TextStyle::Small, FontId::proportional(14.));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(15.));
        s.text_styles
            .insert(TextStyle::Monospace, FontId::monospace(15.));
        s.text_styles.insert(
            TextStyle::Heading,
            FontId::new(24., FontFamily::Name("Bold".into())),
        );
        let v = &mut s.visuals;
        v.collapsing_header_frame = true;
        v.window_fill = WHITE;
        v.window_corner_radius = 14.into();
        v.window_stroke = Stroke::new(1_f32, LINE);
        v.panel_fill = WHITE;
        v.override_text_color = Some(INK);
        v.extreme_bg_color = WHITE;
        v.faint_bg_color = PALE;
        v.selection.bg_fill = TINT;
        v.selection.stroke = Stroke::new(1.6_f32, TEAL);
        v.hyperlink_color = TEAL;
        v.error_fg_color = RUST;
        v.warn_fg_color = RUST;
        for (state, fill, border, fg) in [
            (&mut v.widgets.noninteractive, PALE, LINE, MUTED),
            (&mut v.widgets.inactive, WHITE, EDGE, MUTED),
            (&mut v.widgets.hovered, PALE, MUTED, INK),
            (&mut v.widgets.active, TINT, TEAL, TEAL),
            (&mut v.widgets.open, TINT, TEAL, TEAL),
        ] {
            state.corner_radius = 8.into();
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::new(1_f32, border);
            state.fg_stroke = Stroke::new(1.5_f32, fg);
            state.expansion = 0.;
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    fn luminance(c: Color32) -> f32 {
        let linear = |x: u8| {
            let x = x as f32 / 255.;
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(c.r()) + 0.7152 * linear(c.g()) + 0.0722 * linear(c.b())
    }
    #[test]
    fn supporting_pane_and_button_edges() {
        for width in [900., 1160., 1240., 1320., 1920.] {
            let pane = support_width(width);
            assert!(pane >= 352. && width - pane >= 548.);
            if pane > 352. && pane < 600. {
                assert!(((width - pane) / pane - 1.618).abs() < 0.005);
            }
        }
        for fill in [WHITE, TINT, TEAL, RUST, Color32::TRANSPARENT] {
            assert_ne!(button_edge(fill), fill);
            assert_eq!(button_edge(fill).a(), 255);
        }
    }
    #[test]
    fn text_and_control_contrast() {
        for foreground in [INK, MUTED, TEAL, BLUE, RUST] {
            for surface in [WHITE, PALE, TINT] {
                let ratio = (luminance(surface) + 0.05) / (luminance(foreground) + 0.05);
                assert!(ratio >= 4.5, "{foreground:?} on {surface:?}: {ratio}");
            }
        }
    }
}
