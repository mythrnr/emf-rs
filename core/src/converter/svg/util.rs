// use wmf_core::parser::*;

use crate::converter::{svg::*, *};

impl LogFont {
    pub fn set_props(
        &self,
        ctx: &PlaybackDeviceContext,
        mut elem: Node,
        point: &wmf_core::parser::PointL,
    ) -> (Node, Vec<String>) {
        let mut styles = vec![];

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

        if self.escapement != 0 {
            elem = elem.set(
                "transform",
                format!(
                    "rotate({}, {} {})",
                    -self.escapement / 10,
                    point.x,
                    point.y
                ),
            );
        }

        // orientation は文字の絶対角度、escapement はベースラインの
        // 角度。transform で既にベースライン回転が適用されているため、
        // rotate にはベースラインとの差分のみ設定する。
        let char_rotation = self.orientation - self.escapement;

        if char_rotation != 0 {
            elem = elem.set("rotate", (-char_rotation / 10).to_string());
        }

        let scale = ctx.xform.calc_scale();
        let font_size =
            (f64::from(self.height.abs()) * f64::from(scale)).round() as i32;

        elem = elem
            .set("font-family", self.facename.as_str())
            .set("font-size", font_size.to_string())
            .set("font-weight", self.weight.to_string());

        (elem, styles)
    }
}

#[derive(Clone, Debug)]
pub enum Fill {
    Pattern { pattern: Node },
    Value { value: String },
}

impl Fill {
    pub fn from(ctx: &PlaybackDeviceContext, v: LogBrushEx) -> Self {
        match v {
            LogBrushEx::Solid { color } => {
                Fill::Value { value: color_from_color_ref(&color) }
            }
            LogBrushEx::Null => Fill::Value { value: "none".to_owned() },
            LogBrushEx::Hatched { color, brush_hatch } => {
                let ten = (10_f32 * ctx.xform.calc_scale()) as i32;
                let path = match brush_hatch {
                    HatchStyle::HS_HORIZONTAL => {
                        let data = Data::new()
                            .move_to("0 0")
                            .line_to(format!("{ten} 0"));

                        Node::new("path")
                            .set("stroke", color_from_color_ref(&color))
                            .set("data", data.to_string())
                    }
                    HatchStyle::HS_VERTICAL => {
                        let data = Data::new()
                            .move_to("0 0")
                            .line_to(format!("0 {ten}"));

                        Node::new("path")
                            .set("stroke", color_from_color_ref(&color))
                            .set("data", data.to_string())
                    }
                    HatchStyle::HS_FDIAGONAL => {
                        let data = Data::new()
                            .move_to(format!("0 {ten}"))
                            .line_to(format!("{ten} 0"));

                        Node::new("path")
                            .set("stroke", color_from_color_ref(&color))
                            .set("data", data.to_string())
                    }
                    HatchStyle::HS_BDIAGONAL => {
                        let data = Data::new()
                            .move_to("0 0")
                            .line_to(format!("{ten} {ten}"));

                        Node::new("path")
                            .set("stroke", color_from_color_ref(&color))
                            .set("data", data.to_string())
                    }
                    HatchStyle::HS_CROSS => {
                        let data = Data::new()
                            .move_to("0 0")
                            .line_to(format!("{ten} 0"))
                            .move_to("0 0")
                            .line_to(format!("0 {ten}"));

                        Node::new("path")
                            .set("stroke", color_from_color_ref(&color))
                            .set("data", data.to_string())
                    }
                    HatchStyle::HS_DIAGCROSS => {
                        let data = Data::new()
                            .move_to("0 0")
                            .line_to(format!("{ten} {ten}"))
                            .move_to(format!("{ten} 0"))
                            .line_to(format!("0 {ten}"));

                        Node::new("path")
                            .set("stroke", color_from_color_ref(&color))
                            .set("data", data.to_string())
                    }
                    HatchStyle::HS_SOLIDCLR => {
                        return Fill::Value {
                            value: color_from_color_ref(&color),
                        };
                    }
                    HatchStyle::HS_DITHEREDCLR => {
                        info!(?brush_hatch, "HatchStyle is not implemented.");

                        return Fill::Value {
                            value: color_from_color_ref(&color),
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

                let pattern = Node::new("pattern")
                    .set("patternUnits", "userSpaceOnUse")
                    .set("patternContentUnits", "userSpaceOnUse")
                    .set("x", 0.to_string())
                    .set("y", 0.to_string())
                    .set("width", ten.to_string())
                    .set("height", ten.to_string())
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
    width: i16,
    /// sets the opacity of the line around an element
    opacity: f32,
    /// sets the shape of the end-lines for a line or open path
    line_cap: String,
    /// sets the line to show as a dashed line
    dash_array: String,
    /// sets the shape of the corners where two lines meet
    line_join: String,
}

impl Default for Stroke {
    fn default() -> Self {
        Self {
            color: wmf_core::parser::ColorRef::black(),
            width: 1,
            opacity: 1_f32,
            line_cap: "butt".to_owned(),
            dash_array: "none".to_owned(),
            line_join: "miter".to_owned(),
        }
    }
}

impl From<&LogPenEx> for Stroke {
    fn from(v: &LogPenEx) -> Self {
        let mut stroke = match &v.brush {
            LogPenExBrush::DIBPattern { .. }
            | LogPenExBrush::DIBPatternPT { .. } => {
                Self { opacity: 0_f32, ..Default::default() }
            }
            LogPenExBrush::Hatched { color_ref, .. }
            | LogPenExBrush::Solid { color_ref } => {
                Self { color: color_ref.clone(), ..Default::default() }
            }
            LogPenExBrush::Pattern { .. } => Self::default(),
            LogPenExBrush::Null => {
                Self { width: 0, opacity: 0_f32, ..Default::default() }
            }
        };

        stroke.width = v.width as i16;

        for style in v.pen_style.iter() {
            stroke = match style {
                PenStyle::PS_SOLID => stroke,
                PenStyle::PS_DASH => {
                    stroke.dash_array =
                        format!("{v} {v}", v = stroke.width * 10);
                    stroke
                }
                PenStyle::PS_DOT | PenStyle::PS_ALTERNATE => {
                    stroke.dash_array =
                        format!("{} {}", stroke.width, stroke.width * 10);
                    stroke
                }
                PenStyle::PS_DASHDOT => {
                    stroke.dash_array = format!(
                        "{} {} {} {}",
                        stroke.width * 10,
                        stroke.width * 2,
                        stroke.width,
                        stroke.width * 2,
                    );
                    stroke
                }
                PenStyle::PS_DASHDOTDOT => {
                    stroke.dash_array = format!(
                        "{} {} {} {} {} {}",
                        stroke.width * 10,
                        stroke.width * 2,
                        stroke.width,
                        stroke.width * 2,
                        stroke.width,
                        stroke.width * 2,
                    );
                    stroke
                }
                PenStyle::PS_NULL => {
                    stroke.opacity = 0_f32;
                    stroke
                }
                PenStyle::PS_ENDCAP_SQUARE | PenStyle::PS_ENDCAP_FLAT => {
                    "square".clone_into(&mut stroke.line_cap);
                    stroke
                }
                PenStyle::PS_JOIN_BEVEL => {
                    "bevel".clone_into(&mut stroke.line_join);
                    stroke
                }
                PenStyle::PS_JOIN_MITER => {
                    "miter".clone_into(&mut stroke.line_join);
                    stroke
                }
                // not implemented
                PenStyle::PS_INSIDEFRAME
                | PenStyle::PS_USERSTYLE
                | PenStyle::PS_GEOMETRIC => {
                    info!(?style, "pen style is not implemented");
                    stroke
                }
            };
        }

        stroke
    }
}

impl Stroke {
    pub fn color(&self) -> String {
        color_from_color_ref(&self.color)
    }

    pub fn dash_array(&self) -> String {
        self.dash_array.clone()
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

    pub fn width(&self) -> i16 {
        self.width
    }

    pub fn set_props(&self, ctx: &PlaybackDeviceContext, elem: Node) -> Node {
        if self.opacity == 0_f32 {
            return elem.set("stroke", "none");
        }

        let scale = ctx.xform.calc_scale();
        let width = core::cmp::max((f32::from(self.width()) * scale) as i32, 1);
        let mut elem = elem
            .set("stroke", self.color())
            .set("stroke-dasharray", self.dash_array())
            .set("stroke-linecap", self.line_cap())
            .set("stroke-linejoin", self.line_join())
            .set("stroke-opacity", self.opacity())
            .set("stroke-width", width.to_string());

        if let Some(ref limit) = ctx.graphics_environment.drawing.miter_limit {
            // MS-EMF 2.3.11.21 / SVG: the miter limit is a unitless
            // ratio of miter length to stroke width, so it must not
            // be scaled by the world transform. SVG additionally
            // requires the value to be >= 1.
            let limit = core::cmp::max(*limit, 1);
            elem = elem.set("stroke-miterlimit", limit.to_string());
        }

        elem
    }
}

// `TA_CENTER` (0x0006) shares its low bit with `TA_RIGHT` (0x0002),
// so the horizontal portion must be masked against 0x0006 and matched
// as a whole instead of probing for individual flags.
#[inline]
pub fn text_align(value: u32) -> String {
    match value & 0x0000_0006 {
        0x0000_0006 => "middle".to_owned(),
        0x0000_0002 => "end".to_owned(),
        _ => "start".to_owned(),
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
pub fn as_point_string_from_point_s(
    point: &wmf_core::parser::PointS,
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

#[inline]
pub fn polygon_fill_rule(polyfill_mode: PolygonFillMode) -> String {
    match polyfill_mode {
        PolygonFillMode::ALTERNATE => "evenodd",
        PolygonFillMode::WINDING => "nonzero",
    }
    .to_owned()
}
