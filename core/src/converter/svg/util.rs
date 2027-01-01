use crate::converter::{svg::*, *};

impl LogFont {
    /// Font size in pixels for a height of zero, which leaves the choice to
    /// the font mapper: the 12 points that Windows uses, at 96 DPI. The
    /// stock fonts have no height either.
    const DEFAULT_SIZE: i32 = 16;
    /// Unit of the angles of a font.
    const TENTHS_PER_DEGREE: f64 = 10.0;

    /// Returns the angles of the baseline and of the characters, which grow
    /// counterclockwise on the device.
    fn angles(
        &self,
        ctx: &PlaybackDeviceContext,
        graphics_mode: GraphicsMode,
    ) -> (i32, i32) {
        match graphics_mode {
            GraphicsMode::GM_ADVANCED => (self.escapement, self.orientation),
            // GDI ignores the orientation in this mode. Text stays readable
            // when the mapping flips an axis, but turns the other way.
            GraphicsMode::GM_COMPATIBLE => {
                let angle = if ctx.is_page_mirrored() {
                    self.escapement.saturating_neg()
                } else {
                    self.escapement
                };

                (angle, angle)
            }
        }
    }

    /// Returns the offsets that one logical unit along the baseline, and one
    /// above it, are in the coordinates of a `text` element. Its transform
    /// turns these coordinates along with the baseline.
    pub(crate) fn axes_of_text(
        &self,
        ctx: &PlaybackDeviceContext,
        graphics_mode: GraphicsMode,
    ) -> [(f64, f64); 2] {
        // The transform of the element contains all of the one of the device
        // context but the scale.
        if ctx.text_orientation(graphics_mode).is_some() {
            let scale = f64::from(ctx.xform.calc_scale());

            return [(scale, 0.0), (0.0, -scale)];
        }

        let (sin, cos) = self.turn_of_baseline(ctx, graphics_mode);
        let linear = XForm { dx: 0.0, dy: 0.0, ..ctx.xform.clone() };

        [(1.0, 0.0), (0.0, 1.0)].map(|(along, above)| {
            let (x, y) =
                self.offset_from_baseline(ctx, graphics_mode, along, above);
            let (x, y) = linear.transform(x, y);

            (x * cos - y * sin, x * sin + y * cos)
        })
    }

    /// Returns the offset in logical units that leads `along` the baseline,
    /// and then to a position `above` it.
    pub(crate) fn offset_from_baseline(
        &self,
        ctx: &PlaybackDeviceContext,
        graphics_mode: GraphicsMode,
        along: f64,
        above: f64,
    ) -> (f64, f64) {
        let (sin, cos) = self.turn_of_baseline(ctx, graphics_mode);
        let (x_sign, y_sign) = match graphics_mode {
            GraphicsMode::GM_ADVANCED => (1.0, 1.0),
            GraphicsMode::GM_COMPATIBLE => ctx.page_signs(),
        };

        (
            f64::from(x_sign) * (along * cos - above * sin),
            f64::from(y_sign) * (-along * sin - above * cos),
        )
    }

    /// Applies the font to a `text` element at `point`. `placement` is the
    /// transform of the text as a whole, around the turn of the font.
    pub fn set_props(
        &self,
        ctx: &PlaybackDeviceContext,
        graphics_mode: GraphicsMode,
        mut elem: Node,
        point: &wmf_core::parser::PointL,
        placement: Option<String>,
    ) -> (Node, Vec<String>) {
        let mut styles = vec![];
        let mut transforms = Vec::from_iter(placement);

        if self.italic {
            styles.push("font-style: italic;".to_owned());
        }

        {
            let mut v = vec![];

            if self.underline {
                v.push("underline");
            }

            if self.strike_out {
                v.push("line-through");
            }

            if !v.is_empty() {
                styles.push(format!("text-decoration: {};", v.join(" ")));
            }
        };

        let (escapement, orientation) = self.angles(ctx, graphics_mode);

        if escapement != 0 {
            transforms.push(format!(
                "rotate({}, {} {})",
                -f64::from(escapement) / Self::TENTHS_PER_DEGREE,
                point.x,
                point.y
            ));
        }

        if !transforms.is_empty() {
            elem = elem.set("transform", transforms.join(" "));
        }

        // `orientation` is the absolute angle of the characters, and the
        // transform above has already turned them along with the baseline.
        // The rotate attribute takes what is left between the two.
        let char_rotation = escapement.saturating_sub(orientation);

        if char_rotation != 0 {
            elem = elem.set(
                "rotate",
                (f64::from(char_rotation) / Self::TENTHS_PER_DEGREE)
                    .to_string(),
            );
        }

        let font_size = if self.height == 0 {
            Self::DEFAULT_SIZE
        } else {
            let scale = f64::from(ctx.xform.calc_scale());

            (f64::from(self.height.unsigned_abs()) * scale).round() as i32
        };

        elem = elem
            .set("font-family", self.facename.as_str())
            .set("font-size", font_size.to_string())
            .set("font-weight", self.weight.to_string());

        (elem, styles)
    }

    /// Returns the sine and the cosine of the angle of the baseline.
    fn turn_of_baseline(
        &self,
        ctx: &PlaybackDeviceContext,
        graphics_mode: GraphicsMode,
    ) -> (f64, f64) {
        let (escapement, _) = self.angles(ctx, graphics_mode);

        (f64::from(escapement) / Self::TENTHS_PER_DEGREE).to_radians().sin_cos()
    }
}

#[derive(Clone, Debug)]
pub enum Fill {
    Pattern { pattern: Node },
    Value { value: String },
}

impl Fill {
    pub fn from(ctx: &PlaybackDeviceContext, v: &LogBrushEx) -> Self {
        match v {
            LogBrushEx::Solid { color } => {
                Fill::Value { value: color_from_color_ref(color) }
            }
            LogBrushEx::Null => Fill::Value { value: "none".to_owned() },
            LogBrushEx::Hatched { color, brush_hatch } => {
                // A pattern without a size would disable the fill.
                let size = ((10_f32 * ctx.xform.calc_scale()) as i32).max(1);
                let data = match brush_hatch {
                    HatchStyle::HS_HORIZONTAL => {
                        Data::new().move_to("0 0").line_to(format!("{size} 0"))
                    }
                    HatchStyle::HS_VERTICAL => {
                        Data::new().move_to("0 0").line_to(format!("0 {size}"))
                    }
                    HatchStyle::HS_FDIAGONAL => Data::new()
                        .move_to("0 0")
                        .line_to(format!("{size} {size}")),
                    HatchStyle::HS_BDIAGONAL => Data::new()
                        .move_to(format!("0 {size}"))
                        .line_to(format!("{size} 0")),
                    HatchStyle::HS_CROSS => Data::new()
                        .move_to("0 0")
                        .line_to(format!("{size} 0"))
                        .move_to("0 0")
                        .line_to(format!("0 {size}")),
                    HatchStyle::HS_DIAGCROSS => Data::new()
                        .move_to("0 0")
                        .line_to(format!("{size} {size}"))
                        .move_to(format!("0 {size}"))
                        .line_to(format!("{size} 0")),
                    HatchStyle::HS_SOLIDCLR => {
                        return Fill::Value {
                            value: color_from_color_ref(color),
                        };
                    }
                    HatchStyle::HS_DITHEREDCLR => {
                        info!(?brush_hatch, "HatchStyle is not implemented.");

                        return Fill::Value {
                            value: color_from_color_ref(color),
                        };
                    }
                    HatchStyle::HS_SOLIDTEXTCLR => {
                        return Fill::Value {
                            value: color_from_color_ref(
                                &ctx.graphics_environment.drawing.text_color,
                            ),
                        };
                    }
                    HatchStyle::HS_DITHEREDTEXTCLR => {
                        info!(?brush_hatch, "HatchStyle is not implemented.");

                        return Fill::Value {
                            value: color_from_color_ref(
                                &ctx.graphics_environment.drawing.text_color,
                            ),
                        };
                    }
                    HatchStyle::HS_SOLIDBKCLR => {
                        return Fill::Value {
                            value: color_from_color_ref(
                                &ctx.graphics_environment
                                    .drawing
                                    .background_color,
                            ),
                        };
                    }
                    HatchStyle::HS_DITHEREDBKCLR => {
                        info!(?brush_hatch, "HatchStyle is not implemented.");

                        return Fill::Value {
                            value: color_from_color_ref(
                                &ctx.graphics_environment
                                    .drawing
                                    .background_color,
                            ),
                        };
                    }
                };

                let path = Node::new("path")
                    .set("stroke", color_from_color_ref(color))
                    .set("d", data.to_string());
                let pattern = Node::new("pattern")
                    .set("patternUnits", "userSpaceOnUse")
                    .set("patternContentUnits", "userSpaceOnUse")
                    .set("x", 0.to_string())
                    .set("y", 0.to_string())
                    .set("width", size.to_string())
                    .set("height", size.to_string())
                    .add(path);

                Fill::Pattern { pattern }
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Stroke {
    /// sets the color of the line around an element
    color: wmf_core::parser::ColorRef,
    /// sets the width of the line around an element
    width: u32,
    /// sets the opacity of the line around an element
    opacity: f32,
    /// sets the shape of the end-lines for a line or open path
    line_cap: String,
    /// sets the line to show as a dashed line: the lengths of each dash and
    /// the gap behind it as multiples of the width, or empty for a solid line
    dash_pattern: &'static [(u32, u32)],
    /// sets whether lines of more than a single pixel show these dashes, too
    dashes_wide_lines: bool,
    /// sets the shape of the corners where two lines meet
    line_join: String,
    /// sets the shape of these corners for lines of a single pixel
    thin_line_join: &'static str,
}

impl Default for Stroke {
    fn default() -> Self {
        Self {
            color: wmf_core::parser::ColorRef::black(),
            width: 1,
            opacity: 1_f32,
            line_cap: "round".to_owned(),
            dash_pattern: &[],
            dashes_wide_lines: true,
            line_join: "round".to_owned(),
            thin_line_join: Self::MITERED,
        }
    }
}

impl From<&Pen> for Stroke {
    fn from(v: &Pen) -> Self {
        match v {
            // GDI draws the wide lines of these pens solid.
            Pen::LogPen(pen) => Self {
                dashes_wide_lines: false,
                ..Self::from(&LogPenEx::from(pen.clone()))
            },
            Pen::LogPenEx(pen) => Self::from(pen.as_ref()),
        }
    }
}

impl From<&LogPenEx> for Stroke {
    fn from(v: &LogPenEx) -> Self {
        let mut stroke = match &v.brush {
            LogPenExBrush::DIBPattern { .. }
            | LogPenExBrush::DIBPatternPT { .. }
            | LogPenExBrush::Null => {
                Self { opacity: 0_f32, ..Default::default() }
            }
            LogPenExBrush::Hatched { color_ref, .. }
            | LogPenExBrush::Solid { color_ref } => {
                Self { color: color_ref.clone(), ..Default::default() }
            }
            LogPenExBrush::Pattern { .. } => Self::default(),
        };

        // GDI draws a pen without PS_GEOMETRIC a single pixel wide, whatever
        // its width says. No transform makes a width of zero larger than that.
        stroke.width = if v.pen_style.contains(PenStyle::PS_GEOMETRIC) {
            v.width
        } else {
            0
        };

        // The line style is a number in the low bits, while the caps and
        // the joins are flags. Round ones are the default and have no flag.
        match LogPenEx::line_style(v.pen_style) {
            Some(PenStyle::PS_DASH) => stroke.dash_pattern = &[(10, 10)],
            Some(PenStyle::PS_DOT | PenStyle::PS_ALTERNATE) => {
                stroke.dash_pattern = &[(1, 10)];
            }
            Some(PenStyle::PS_DASHDOT) => {
                stroke.dash_pattern = &[(10, 2), (1, 2)];
            }
            Some(PenStyle::PS_DASHDOTDOT) => {
                stroke.dash_pattern = &[(10, 2), (1, 2), (1, 2)];
            }
            Some(PenStyle::PS_NULL) => stroke.opacity = 0_f32,
            Some(
                style @ (PenStyle::PS_INSIDEFRAME | PenStyle::PS_USERSTYLE),
            ) => {
                info!(?style, "pen style is drawn as a solid line");
            }
            _ => {}
        }

        if v.pen_style.contains(PenStyle::PS_ENDCAP_SQUARE) {
            "square".clone_into(&mut stroke.line_cap);
        } else if v.pen_style.contains(PenStyle::PS_ENDCAP_FLAT) {
            Self::NO_CAP.clone_into(&mut stroke.line_cap);
        }

        if v.pen_style.contains(PenStyle::PS_JOIN_BEVEL) {
            Self::BEVELED.clone_into(&mut stroke.line_join);
            stroke.thin_line_join = Self::BEVELED;
        } else if v.pen_style.contains(PenStyle::PS_JOIN_MITER) {
            Self::MITERED.clone_into(&mut stroke.line_join);
        }

        stroke
    }
}

impl Stroke {
    /// The value of `stroke-linejoin` for corners that are cut off.
    const BEVELED: &'static str = "bevel";
    /// The value of `stroke-linejoin` for sharp corners.
    const MITERED: &'static str = "miter";
    /// The value of `stroke-linecap` that adds nothing to the ends of a line.
    const NO_CAP: &'static str = "butt";

    pub fn color(&self) -> String {
        color_from_color_ref(&self.color)
    }

    /// The dashes and gaps of a line that is `width` wide and has `line_cap`
    /// at the ends of its dashes, in the form of `dash_pattern`. Like in GDI,
    /// the two caps, each of which is half as long as the line is wide, are a
    /// part of the length of a dash.
    fn dash_array(
        dash_pattern: &[(u32, u32)],
        width: u32,
        line_cap: &str,
    ) -> String {
        if dash_pattern.is_empty() {
            return "none".to_owned();
        }

        let caps = u32::from(line_cap != Self::NO_CAP);

        dash_pattern
            .iter()
            .flat_map(|(dash, gap)| [dash - caps, gap + caps])
            .map(|length| length.saturating_mul(width).to_string())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Returns the width in pixels where lengths are multiplied by `scale`.
    fn device_width(&self, scale: f64) -> u32 {
        let scaled = if scale.is_finite() && scale > 0.0 {
            (f64::from(self.width()) * scale).round()
        } else {
            0.0
        };

        (scaled as u32).max(1)
    }

    pub fn line_cap(&self) -> String {
        self.line_cap.clone()
    }

    pub fn line_join(&self) -> String {
        self.line_join.clone()
    }

    pub fn opacity(&self) -> String {
        format!("{:.02}", self.opacity)
    }

    /// Sets the attributes for the lines of a shape.
    pub fn set_props(&self, ctx: &PlaybackDeviceContext, elem: Node) -> Node {
        self.set_scaled_props(ctx, ctx.xform.horizontal_scale(), elem)
    }

    /// Sets the attributes for the outlines of text. Its size grows with the
    /// mean of both scales, and its transform applies to the lines as well.
    pub fn set_props_of_text(
        &self,
        ctx: &PlaybackDeviceContext,
        elem: Node,
    ) -> Node {
        self.set_scaled_props(ctx, f64::from(ctx.xform.calc_scale()), elem)
    }

    fn set_scaled_props(
        &self,
        ctx: &PlaybackDeviceContext,
        scale: f64,
        elem: Node,
    ) -> Node {
        if self.opacity == 0_f32 {
            return elem.set("stroke", "none");
        }

        let width = self.device_width(scale);
        // GDI takes the width of a pen for the length of a horizontal line.
        let is_wide = self.device_width(ctx.xform.horizontal_scale()) > 1;
        let dash_pattern = if is_wide && !self.dashes_wide_lines {
            &[]
        } else {
            self.dash_pattern
        };
        let (line_cap, line_join) = if is_wide {
            (self.line_cap(), self.line_join())
        } else {
            // GDI draws lines of a single pixel without caps and joins. A
            // bevel comes closest to that, but cuts off the corners of
            // rectangles, so only the pens that ask for it have one.
            (Self::NO_CAP.to_owned(), self.thin_line_join.to_owned())
        };
        // GDI gives lines of a single pixel no joins, so they stay with the
        // limit of an SVG, which is lower.
        let has_miters = is_wide && line_join == Self::MITERED;
        let elem = elem
            .set("stroke", self.color())
            .set(
                "stroke-dasharray",
                Self::dash_array(dash_pattern, width, &line_cap),
            )
            .set("stroke-linecap", line_cap)
            .set("stroke-linejoin", line_join)
            .set("stroke-opacity", self.opacity())
            .set("stroke-width", width.to_string());

        if !has_miters {
            return elem;
        }

        // MS-EMF 2.3.11.21 / SVG: the miter limit is a unitless ratio of
        // miter length to stroke width, so it must not be scaled by the world
        // transform.
        elem.set(
            "stroke-miterlimit",
            ctx.graphics_environment.drawing.miter_limit.to_string(),
        )
    }

    pub fn width(&self) -> u32 {
        self.width
    }
}

// `TA_CENTER` (0x0006) shares its low bit with `TA_RIGHT` (0x0002),
// so the horizontal portion must be masked against 0x0006 and matched
// as a whole instead of probing for individual flags.
fn horizontal_alignment(value: u32) -> wmf_core::parser::TextAlignmentMode {
    match value & 0x0000_0006 {
        0x0000_0006 => wmf_core::parser::TextAlignmentMode::TA_CENTER,
        0x0000_0002 => wmf_core::parser::TextAlignmentMode::TA_RIGHT,
        _ => wmf_core::parser::TextAlignmentMode::TA_LEFT,
    }
}

#[inline]
pub fn text_align(value: u32) -> String {
    match horizontal_alignment(value) {
        wmf_core::parser::TextAlignmentMode::TA_CENTER => "middle".to_owned(),
        wmf_core::parser::TextAlignmentMode::TA_RIGHT => "end".to_owned(),
        _ => "start".to_owned(),
    }
}

/// Returns how much of a string lies ahead of its reference point, as a
/// fraction of the length of the string.
pub fn share_ahead_of_reference(value: u32) -> f64 {
    match horizontal_alignment(value) {
        wmf_core::parser::TextAlignmentMode::TA_CENTER => 0.5,
        wmf_core::parser::TextAlignmentMode::TA_RIGHT => 1.0,
        _ => 0.0,
    }
}

/// Whether text is drawn at the current position instead of the reference
/// point of its record.
#[inline]
pub fn is_at_current_position(value: u32) -> bool {
    value & wmf_core::parser::TextAlignmentMode::TA_UPDATECP as u32 != 0
}

/// Returns the direction in which text moves the current position along its
/// baseline, or `None` when the position stays.
pub fn direction_of_move(value: u32) -> Option<f64> {
    if !is_at_current_position(value) {
        return None;
    }

    match horizontal_alignment(value) {
        wmf_core::parser::TextAlignmentMode::TA_CENTER => None,
        wmf_core::parser::TextAlignmentMode::TA_RIGHT => Some(-1.0),
        _ => Some(1.0),
    }
}

// `TA_BASELINE` (0x0018) and `TA_BOTTOM` (0x0008) overlap on bit 0x08,
// so the vertical portion is masked against 0x0018 and matched as a
// whole. Without this attribute, SVG anchors the text y at the
// alphabetic baseline; EMF's TA_TOP reference would then render about
// one font-size above the intended position.
#[inline]
pub fn text_baseline(value: u32) -> String {
    match value & 0x0000_0018 {
        0x0000_0018 => "alphabetic".to_owned(),
        0x0000_0008 => "text-after-edge".to_owned(),
        _ => "text-before-edge".to_owned(),
    }
}

#[inline]
pub fn as_point_string_from_point_l(
    point: &wmf_core::parser::PointL,
) -> String {
    format!("{},{}", point.x, point.y)
}

#[inline]
pub fn color_from_color_ref(c: &wmf_core::parser::ColorRef) -> String {
    format!("#{:02X}{:02X}{:02X}", c.red, c.green, c.blue)
}

#[inline]
pub fn url_string(link: &str) -> String {
    format!("url({link})")
}

/// Whether `fill`, the value of a `fill` attribute, refers to a pattern
/// instead of a color.
#[inline]
pub fn is_pattern(fill: &str) -> bool {
    fill.starts_with("url(")
}

#[inline]
pub fn polygon_fill_rule(polyfill_mode: PolygonFillMode) -> String {
    match polyfill_mode {
        PolygonFillMode::ALTERNATE => "evenodd",
        PolygonFillMode::WINDING => "nonzero",
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pen_with_width(width: u32, style: PenStyle) -> LogPenEx {
        LogPenEx {
            pen_style: PenStyleFlags::from_raw(
                style as u32 | PenStyle::PS_GEOMETRIC as u32,
            ),
            width,
            brush: LogPenExBrush::Solid {
                color_ref: wmf_core::parser::ColorRef::black(),
            },
            num_style_entries: 0,
            style_entry: vec![],
        }
    }

    fn context_with_scale(scale: f32) -> PlaybackDeviceContext {
        PlaybackDeviceContext {
            xform: XForm { m11: scale, m22: scale, ..XForm::default() },
            ..PlaybackDeviceContext::default()
        }
    }

    #[test]
    fn stroke_preserves_32bit_pen_widths_and_handles_boundaries() {
        // (logical width, scale, expected stroke-width)
        let cases = [
            (0_u32, 1.0_f32, "1"),
            (0, 0.01, "1"),
            (40_000, 1.0, "40000"),
            (40_000, 0.01, "400"),
            (65_536, 1.0, "65536"),
            (70_000, 1.0, "70000"),
            (70_000, 0.01, "700"),
            (u32::MAX, 1.0, "4294967295"),
            (u32::MAX, 0.01, "42949672"),
            (u32::MAX, 2.0, "4294967295"),
            (40_000, 0.0, "1"),
            (40_000, f32::NAN, "1"),
            (40_000, f32::INFINITY, "1"),
        ];

        for (width, scale, expected) in cases {
            let pen = pen_with_width(width, PenStyle::PS_SOLID);
            let stroke = Stroke::from(&pen);
            assert_eq!(stroke.width(), width);
            let ctx = context_with_scale(scale);
            let svg = stroke.set_props(&ctx, Node::new("path")).to_string();

            assert!(
                svg.contains(&format!(r#"stroke-width="{expected}""#)),
                "width={width}, scale={scale}: {svg}",
            );
        }
    }

    #[test]
    fn stroke_widths_and_dashes_are_rounded_and_saturate() {
        // (logical width, scale, expected stroke-width, expected
        // stroke-dasharray)
        let cases = [
            (1_u32, 1.0_f32, "1", "10 10"),
            (1, 1.25, "1", "10 10"),
            (1, 1.5, "2", "18 22"),
            (2, 1.75, "4", "36 44"),
            (3, 0.5, "2", "18 22"),
            (5, 0.25, "1", "10 10"),
            (1, 0.25, "1", "10 10"),
            (u32::MAX, 1.0, "4294967295", "4294967295 4294967295"),
        ];

        for (width, scale, expected_width, expected_dashes) in cases {
            let pen = pen_with_width(width, PenStyle::PS_DASH);
            let ctx = context_with_scale(scale);
            let svg = Stroke::from(&pen)
                .set_props(&ctx, Node::new("path"))
                .to_string();

            for attribute in [
                format!(r#"stroke-width="{expected_width}""#),
                format!(r#"stroke-dasharray="{expected_dashes}""#),
            ] {
                assert!(
                    svg.contains(&attribute),
                    "width={width}, scale={scale}, {attribute}: {svg}",
                );
            }
        }
    }

    #[test]
    fn stroke_preserves_width_under_mirrored_transform() {
        let pen = pen_with_width(40_000, PenStyle::PS_SOLID);
        let stroke = Stroke::from(&pen);
        let ctx = PlaybackDeviceContext {
            xform: XForm { m11: -0.01, m22: 0.01, ..XForm::default() },
            ..PlaybackDeviceContext::default()
        };
        let svg = stroke.set_props(&ctx, Node::new("path")).to_string();

        assert!(svg.contains(r#"stroke-width="400""#), "{svg}");
    }
}
