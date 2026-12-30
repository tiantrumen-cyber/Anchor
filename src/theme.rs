//! Cerulean Air tokens and native egui surfaces shared across the application.
use eframe::egui::*;
pub const INK: Color32 = Color32::from_rgb(12, 36, 56);
pub const MUTED: Color32 = Color32::from_rgb(72, 100, 122);
/// Readable placeholder, visibly lighter than entered text on input surfaces.
pub const HINT: Color32 = Color32::from_rgb(92, 112, 129);
pub const LINE: Color32 = Color32::from_rgb(215, 231, 244);
// Keep control outlines stronger than list dividers at every zoom level.
pub const EDGE: Color32 = Color32::from_rgb(130, 169, 194);
pub const CANVAS: Color32 = Color32::from_rgb(233, 244, 252);
pub const PALE: Color32 = Color32::from_rgb(237, 245, 252);
pub const WHITE: Color32 = Color32::WHITE;
pub const TEAL: Color32 = Color32::from_rgb(3, 88, 135);
pub const PRIMARY: Color32 = Color32::from_rgb(2, 119, 181);
pub const TINT: Color32 = Color32::from_rgb(223, 241, 254);
pub const BLUE: Color32 = Color32::from_rgb(40, 86, 128);
pub const RUST: Color32 = Color32::from_rgb(170, 49, 56);
pub const ATMOS_FROM: Color32 = Color32::from_rgb(3, 105, 161);
pub const ATMOS_TO: Color32 = Color32::from_rgb(10, 110, 102);

/// Rounded, vertex-coloured hero surface; no raster assets or external renderer.
pub fn atmos(painter: &Painter, rect: Rect) {
    let radius = 28_f32.min(rect.width() / 2.).min(rect.height() / 2.);
    let mut mesh = epaint::Mesh::default();
    let color = |pos: Pos2| {
        let t = ((pos.x - rect.left()) / rect.width()).clamp(0., 1.);
        let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Color32::from_rgb(
            mix(ATMOS_FROM.r(), ATMOS_TO.r()),
            mix(ATMOS_FROM.g(), ATMOS_TO.g()),
            mix(ATMOS_FROM.b(), ATMOS_TO.b()),
        )
    };
    let center = rect.center();
    mesh.colored_vertex(center, color(center));
    for (corner, start) in [
        (
            pos2(rect.right() - radius, rect.top() + radius),
            -std::f32::consts::FRAC_PI_2,
        ),
        (pos2(rect.right() - radius, rect.bottom() - radius), 0.),
        (
            pos2(rect.left() + radius, rect.bottom() - radius),
            std::f32::consts::FRAC_PI_2,
        ),
        (
            pos2(rect.left() + radius, rect.top() + radius),
            std::f32::consts::PI,
        ),
    ] {
        for i in 0..=6 {
            let angle = start + std::f32::consts::FRAC_PI_2 * i as f32 / 6.;
            let point = corner + Vec2::angled(angle) * radius;
            mesh.colored_vertex(point, color(point));
        }
    }
    let n = mesh.vertices.len() as u32 - 1;
    for i in 1..=n {
        mesh.add_triangle(0, i, if i == n { 1 } else { i + 1 });
    }
    painter.add(Shape::mesh(mesh));
}

pub fn button_edge(fill: Color32) -> Color32 {
    match fill {
        TEAL | PRIMARY | RUST => INK,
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
            .fill(fill)
            .corner_radius(14)
            .stroke(Stroke::NONE),
    )
}

pub fn install(ctx: &Context, mut fonts: FontDefinitions) {
    fonts.font_data.insert(
        "ca-body".into(),
        FontData::from_static(include_bytes!(
            "../assets/fonts/cerulean/DMSans-Regular.ttf"
        ))
        .into(),
    );
    fonts.font_data.insert(
        "ca-display".into(),
        FontData::from_static(include_bytes!("../assets/fonts/cerulean/Outfit-Light.ttf")).into(),
    );
    fonts.font_data.insert(
        "ca-mono".into(),
        FontData::from_static(include_bytes!(
            "../assets/fonts/cerulean/DMMono-Regular.ttf"
        ))
        .into(),
    );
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
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "ca-body".into());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "ca-mono".into());
    fonts.families.insert(
        FontFamily::Name("Display".into()),
        vec!["ca-display".into(), "body-sc".into()],
    );
    ctx.set_fonts(fonts);
    ctx.set_visuals(Visuals::light());
    ctx.all_styles_mut(|s| {
        // Do not let egui snap a pointer in the gutter to a nearby action.
        s.interaction.interact_radius = 0.;
        s.spacing.button_padding = vec2(18., 8.);
        s.spacing.item_spacing = vec2(10., 10.);
        s.spacing.interact_size = vec2(40., 40.);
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
        v.window_corner_radius = 28.into();
        v.window_stroke = Stroke::NONE;
        v.panel_fill = CANVAS;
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
            state.corner_radius = 20.into();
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
        for surface in [WHITE, PALE] {
            let ratio = (luminance(surface) + 0.05) / (luminance(HINT) + 0.05);
            assert!(ratio >= 4.5, "placeholder contrast: {ratio}");
        }
        assert!(luminance(HINT) > luminance(INK));
    }
}
