use alloc::sync::Arc;

use crate::imports::*;

#[derive(Clone, Debug, Default)]
pub struct PlaybackDeviceContext {
    pub graphics_environment: GraphicsEnvironment,
    /// Maps world coordinates, which the drawing records use, to page
    /// coordinates. Call `apply_transformation` after a change.
    pub world_transform: crate::parser::XForm,
    /// Maps world coordinates to device coordinates.
    pub xform: crate::parser::XForm,
}

impl PlaybackDeviceContext {
    /// Derives `xform` from the world transform and the mapping of the
    /// window to the viewport.
    pub fn apply_transformation(&mut self) {
        self.xform = self.world_transform.then(&self.page_transform());
    }

    /// Maps page coordinates to device coordinates.
    fn page_transform(&self) -> crate::parser::XForm {
        let PlaybackStateRegions { viewport, window } =
            &self.graphics_environment.regions;

        // `SizeL` stores negative extents, which flip an axis, as their
        // u32 bit pattern. A window without an extent has no scale.
        let scale = |device: u32, logical: u32| match logical as i32 {
            0 => 1.0,
            divisor => device as i32 as f32 / divisor as f32,
        };
        let sx = scale(viewport.extent.cx, window.extent.cx);
        let sy = scale(viewport.extent.cy, window.extent.cy);

        // The mapping of a window to a viewport is
        //   device_x = (page_x - window.x) * sx + viewport.x
        //   device_y = (page_y - window.y) * sy + viewport.y
        crate::parser::XForm {
            m11: sx,
            m12: 0.0,
            m21: 0.0,
            m22: sy,
            dx: viewport.origin.x as f32 - window.origin.x as f32 * sx,
            dy: viewport.origin.y as f32 - window.origin.y as f32 * sy,
        }
    }

    /// Whether the mapping of the window to the viewport flips one of the
    /// axes, which reverses the direction in which angles grow.
    pub fn is_page_mirrored(&self) -> bool {
        let page = self.page_transform();

        (page.m11 < 0.0) != (page.m22 < 0.0)
    }

    /// Returns -1 for each axis that the mapping of the window to the
    /// viewport flips, and 1 for another. Text of the compatible graphics
    /// mode is scaled by it, so that it stays readable.
    pub fn page_signs(&self) -> (f32, f32) {
        let page = self.page_transform();
        let sign = |scale: f32| if scale < 0.0 { -1.0 } else { 1.0 };

        (sign(page.m11), sign(page.m22))
    }

    /// Returns M11, M12, M21 and M22 of the transform that turns, mirrors
    /// or shears text, or `None` for upright text. It leaves out the scale,
    /// which the font size already contains.
    ///
    /// Text of the compatible graphics mode stays readable when the mapping
    /// of the window to the viewport flips an axis. In the advanced mode,
    /// text conforms to the whole transform.
    pub fn text_orientation(
        &self,
        mode: crate::parser::GraphicsMode,
    ) -> Option<[f32; 4]> {
        let xform = match mode {
            crate::parser::GraphicsMode::GM_ADVANCED => self.xform.clone(),
            crate::parser::GraphicsMode::GM_COMPATIBLE => {
                let (m11, m22) = self.page_signs();

                crate::parser::XForm {
                    m11,
                    m22,
                    ..crate::parser::XForm::default()
                }
                .then(&self.xform)
            }
        };

        if xform.is_upright() {
            return None;
        }

        let scale = xform.calc_scale();

        // A transform that flattens the text, or that is out of range, has
        // no orientation.
        if !scale.is_normal() {
            return None;
        }

        // Adding zero turns a negative zero into a positive one.
        let orientation = [xform.m11, xform.m12, xform.m21, xform.m22]
            .map(|v| v / scale + 0.0);

        orientation.iter().all(|v| v.is_finite()).then_some(orientation)
    }

    /// Returns the device area that `rect` covers. The transform has to be
    /// axis-aligned: the image of `rect` is no rectangle otherwise.
    pub fn transform_rect(&self, rect: &wmf_core::parser::RectL) -> Area {
        let [a, _, b, _] = self.transform_corners(rect);

        Area::between(&a, &b)
    }

    /// Returns the corners of `rect` in device coordinates, one after the
    /// other along its outline.
    pub fn transform_corners(
        &self,
        rect: &wmf_core::parser::RectL,
    ) -> [wmf_core::parser::PointL; 4] {
        [
            (rect.left, rect.top),
            (rect.right, rect.top),
            (rect.right, rect.bottom),
            (rect.left, rect.bottom),
        ]
        .map(|(x, y)| {
            self.transform_point_l(&wmf_core::parser::PointL { x, y })
        })
    }

    /// Transforms a position, which can lie between the integer coordinates
    /// of a file, to device coordinates.
    pub fn transform(&self, x: f64, y: f64) -> (f64, f64) {
        self.xform.transform(x, y)
    }

    /// Transforms a point to device coordinates, and rounds it like GDI.
    pub fn transform_point_l(
        &self,
        p: &wmf_core::parser::PointL,
    ) -> wmf_core::parser::PointL {
        let (x, y) = self.transform(p.x.into(), p.y.into());

        wmf_core::parser::PointL {
            x: round_half_up(x) as i32,
            y: round_half_up(y) as i32,
        }
    }

    pub fn transform_point_s(
        &self,
        p: &wmf_core::parser::PointS,
    ) -> wmf_core::parser::PointL {
        self.transform_point_l(&point_s_to_point_l(p))
    }
}

/// Rounds a coordinate to a pixel like GDI, which rounds halves up, even
/// negative ones.
pub fn round_half_up(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// Returns `value * num / denom` like the function MulDiv of Windows, which
/// rounds halves away from zero. A result out of range is clamped. `denom`
/// must not be zero.
pub fn mul_div(value: i32, num: i32, denom: i32) -> i32 {
    let product = i64::from(value) * i64::from(num);
    let half = i64::from(denom.unsigned_abs() / 2);
    let product = if product < 0 { product - half } else { product + half };

    (product / i64::from(denom)).clamp(i32::MIN.into(), i32::MAX.into()) as i32
}

/// An axis-aligned area.
///
/// SVG rejects negative sizes, so the corners are sorted: a transform that
/// flips an axis swaps the edges of a rectangle.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Area {
    fn between(
        a: &wmf_core::parser::PointL,
        b: &wmf_core::parser::PointL,
    ) -> Self {
        Self {
            left: a.x.min(b.x),
            top: a.y.min(b.y),
            right: a.x.max(b.x),
            bottom: a.y.max(b.y),
        }
    }
}

impl From<&wmf_core::parser::RectL> for Area {
    fn from(v: &wmf_core::parser::RectL) -> Self {
        Self::between(
            &wmf_core::parser::PointL { x: v.left, y: v.top },
            &wmf_core::parser::PointL { x: v.right, y: v.bottom },
        )
    }
}

impl Area {
    pub fn width(&self) -> u32 {
        self.right.abs_diff(self.left)
    }

    pub fn height(&self) -> u32 {
        self.bottom.abs_diff(self.top)
    }

    pub fn moved_by(self, (x, y): (i32, i32)) -> Self {
        Self {
            left: self.left.saturating_add(x),
            top: self.top.saturating_add(y),
            right: self.right.saturating_add(x),
            bottom: self.bottom.saturating_add(y),
        }
    }
}

/// The device that a metafile was recorded on, from its header.
#[derive(Clone, Debug)]
pub struct ReferenceDevice {
    pub pixels: wmf_core::parser::SizeL,
    pub millimeters: wmf_core::parser::SizeL,
}

impl ReferenceDevice {
    /// Returns the extents of the window and the viewport for a mapping
    /// mode whose unit is a physical length. `None` stands for every other
    /// mode, and for a device without a usable size.
    pub fn fixed_extents(
        &self,
        mode: crate::parser::MapMode,
    ) -> Option<(wmf_core::parser::SizeL, wmf_core::parser::SizeL)> {
        use crate::parser::MapMode;

        // Units per 254 millimeters, which are ten inches.
        let units = match mode {
            MapMode::MM_LOMETRIC => 2_540,
            MapMode::MM_HIMETRIC => 25_400,
            MapMode::MM_LOENGLISH => 1_000,
            MapMode::MM_HIENGLISH => 10_000,
            MapMode::MM_TWIPS => 14_400,
            MapMode::MM_TEXT
            | MapMode::MM_ISOTROPIC
            | MapMode::MM_ANISOTROPIC => return None,
        };
        let positive =
            |value: u32| i32::try_from(value).ok().filter(|v| *v > 0);
        let window = |millimeters: u32| {
            positive(millimeters)
                .map(|extent| mul_div(extent, units, 254).cast_unsigned())
        };

        Some((
            wmf_core::parser::SizeL {
                cx: window(self.millimeters.cx)?,
                cy: window(self.millimeters.cy)?,
            },
            // The y axis of these modes points up.
            wmf_core::parser::SizeL {
                cx: positive(self.pixels.cx)?.cast_unsigned(),
                cy: (-positive(self.pixels.cy)?).cast_unsigned(),
            },
        ))
    }
}

pub fn point_s_to_point_l(
    v: &wmf_core::parser::PointS,
) -> wmf_core::parser::PointL {
    wmf_core::parser::PointL { x: v.x.into(), y: v.y.into() }
}

/// The EMF object table is an element of the state maintained during EMF
/// metafile playback. It contains data used for managing graphics objects as
/// they are created, activated, used, deactivated, and deleted by the
/// processing of EMF records.
///
/// EMFObject (variable): A graphics object and its associated index.
///
/// When a graphics object is created by an object creation record, the record
/// specifies a numerical index. The object can be referenced by its index
/// during metafile processing until the object is deleted. Object indexes start
/// at 1; zero is reserved for references to the metafile itself.
///
/// An object manipulation record can use the index of a graphics object to
/// select it into the playback device context. This has the effect of
/// activating the object so that it can be used in graphics operations
/// specified by subsequent metafile records. Until the object is activated, it
/// is not used. Later, if a different object of the same type is activated, the
/// former object is deactivated but not deleted. An object is not deleted until
/// an object manipulation record is processed that deletes it.
///
/// Before a graphics object is instantiated and activated, a default stock
/// object for that type is used in graphics operations.
#[derive(Clone, Debug)]
pub struct EmfObjectTable(Vec<GraphicsObject>, GraphicsObject);

impl EmfObjectTable {
    pub fn new(v: usize) -> Self {
        let mut objects = vec![GraphicsObject::Null; v + 1];
        objects[0] = GraphicsObject::ReferenceSelf;

        Self(objects, GraphicsObject::Null)
    }

    pub fn delete(&mut self, i: usize) {
        self.set(i, GraphicsObject::Null);
    }

    pub fn get(&self, i: usize) -> &GraphicsObject {
        self.0.get(i).unwrap_or(&self.1)
    }

    /// Stores `g` at `idx`. GDI ignores an index outside the table that the
    /// header declared.
    pub fn set(&mut self, idx: usize, g: GraphicsObject) {
        let len = self.0.len();

        if let Some(slot) = self.0.get_mut(idx) {
            *slot = g;
        } else {
            info!(
                index = %format_args!("{idx:#010X}"),
                %len,
                "an object outside the object table is ignored",
            );
        }
    }
}

/// The objects currently selected into the playback device context.
///
/// Large objects are shared with the object table: a file can select
/// them, or save them along with the device context, any number of times,
/// and copying them each time would multiply their size by the number of
/// records.
#[derive(Clone, Debug)]
pub struct SelectedObject {
    pub brush: Brush,
    // pub color_space: Option<wmf_core::parser::LogColorSpace>,
    // pub color_space_w: Option<wmf_core::parser::LogColorSpaceW>,
    pub font: Arc<crate::parser::LogFont>,
    pub palette: Option<Arc<crate::parser::LogPalette>>,
    pub pen: Pen,
}

impl Default for SelectedObject {
    fn default() -> Self {
        Self {
            brush: Brush::LogBrushEx(crate::parser::LogBrushEx::white_brush()),
            // color_space: None,
            // color_space_w: None,
            font: Arc::new(system_font()),
            palette: None,
            pen: Pen::LogPenEx(Arc::new(crate::parser::LogPenEx::black_pen())),
        }
    }
}

/// A brush that can be selected into the playback device context.
#[derive(Clone, Debug)]
pub enum Brush {
    LogBrushEx(crate::parser::LogBrushEx),
    Pattern(Arc<PatternBrush>),
}

/// A brush that repeats a bitmap.
#[derive(Clone, Debug)]
pub struct PatternBrush {
    /// Tells the brush apart from all others of the metafile.
    pub id: usize,
    pub dib: wmf_core::parser::DeviceIndependentBitmap,
    /// Whether the pixels select the text color and the background color
    /// of the device context, instead of colors of the bitmap itself.
    pub is_monochrome: bool,
}

/// A pen that can be selected into the playback device context.
#[derive(Clone, Debug)]
pub enum Pen {
    LogPen(crate::parser::LogPen),
    LogPenEx(Arc<crate::parser::LogPenEx>),
}

#[derive(Clone, Debug)]
pub enum GraphicsObject {
    Brush(Brush),
    // LogColorSpace(wmf_core::parser::LogColorSpace),
    // LogColorSpaceW(wmf_core::parser::LogColorSpaceW),
    LogFont(Arc<crate::parser::LogFont>),
    LogPalette(Arc<crate::parser::LogPalette>),
    Pen(Pen),
    ReferenceSelf,
    Null,
}

impl GraphicsObject {
    fn log_brush(brush: crate::parser::LogBrushEx) -> Self {
        Self::Brush(Brush::LogBrushEx(brush))
    }

    fn log_pen_ex(pen: crate::parser::LogPenEx) -> Self {
        Self::Pen(Pen::LogPenEx(Arc::new(pen)))
    }
}

impl From<crate::parser::StockObject> for GraphicsObject {
    fn from(v: crate::parser::StockObject) -> Self {
        use crate::parser::StockObject;

        match v {
            // The colors of the DC_BRUSH and the DC_PEN belong to the device
            // context. No record changes them: GDI records another brush or
            // pen instead.
            StockObject::WHITE_BRUSH | StockObject::DC_BRUSH => {
                Self::log_brush(crate::parser::LogBrushEx::white_brush())
            }
            StockObject::LTGRAY_BRUSH => {
                Self::log_brush(crate::parser::LogBrushEx::Solid {
                    color: wmf_core::parser::ColorRef {
                        red: 0xC0,
                        green: 0xC0,
                        blue: 0xC0,
                        reserved: 0x00,
                    },
                })
            }
            StockObject::GRAY_BRUSH => {
                Self::log_brush(crate::parser::LogBrushEx::Solid {
                    color: wmf_core::parser::ColorRef {
                        red: 0x80,
                        green: 0x80,
                        blue: 0x80,
                        reserved: 0x00,
                    },
                })
            }
            StockObject::DKGRAY_BRUSH => {
                Self::log_brush(crate::parser::LogBrushEx::Solid {
                    color: wmf_core::parser::ColorRef {
                        red: 0x40,
                        green: 0x40,
                        blue: 0x40,
                        reserved: 0x00,
                    },
                })
            }
            StockObject::BLACK_BRUSH => {
                Self::log_brush(crate::parser::LogBrushEx::black_brush())
            }
            StockObject::NULL_BRUSH => {
                Self::log_brush(crate::parser::LogBrushEx::Null)
            }
            StockObject::WHITE_PEN => {
                Self::log_pen_ex(crate::parser::LogPenEx::white_pen())
            }
            StockObject::BLACK_PEN | StockObject::DC_PEN => {
                Self::log_pen_ex(crate::parser::LogPenEx::black_pen())
            }
            StockObject::NULL_PEN => {
                Self::log_pen_ex(crate::parser::LogPenEx::null_pen())
            }
            StockObject::OEM_FIXED_FONT => {
                Self::LogFont(Arc::new(crate::parser::LogFont {
                    height: 0,
                    width: 0,
                    escapement: 0,
                    orientation: 0,
                    weight: 400,
                    italic: false,
                    underline: false,
                    strike_out: false,
                    charset: wmf_core::parser::CharacterSet::OEM_CHARSET,
                    out_precision:
                        wmf_core::parser::OutPrecision::OUT_DEFAULT_PRECIS,
                    clip_precision: BTreeSet::new(),
                    quality: wmf_core::parser::FontQuality::DEFAULT_QUALITY,
                    pitch_and_family: wmf_core::parser::PitchAndFamily {
                        family: wmf_core::parser::FamilyFont::FF_DONTCARE,
                        pitch: wmf_core::parser::PitchFont::FIXED_PITCH,
                    },
                    facename: "monospace".to_owned(),
                }))
            }
            StockObject::ANSI_FIXED_FONT => {
                Self::LogFont(Arc::new(crate::parser::LogFont {
                    height: 0,
                    width: 0,
                    escapement: 0,
                    orientation: 0,
                    weight: 400,
                    italic: false,
                    underline: false,
                    strike_out: false,
                    charset: wmf_core::parser::CharacterSet::ANSI_CHARSET,
                    out_precision:
                        wmf_core::parser::OutPrecision::OUT_DEFAULT_PRECIS,
                    clip_precision: BTreeSet::new(),
                    quality: wmf_core::parser::FontQuality::DEFAULT_QUALITY,
                    pitch_and_family: wmf_core::parser::PitchAndFamily {
                        family: wmf_core::parser::FamilyFont::FF_DONTCARE,
                        pitch: wmf_core::parser::PitchFont::FIXED_PITCH,
                    },
                    // The names of stock fonts are written to `font-family`
                    // as they are. A generic one keeps the pitch where the
                    // font itself is missing.
                    facename: "Courier, monospace".to_owned(),
                }))
            }
            StockObject::ANSI_VAR_FONT => {
                Self::LogFont(Arc::new(crate::parser::LogFont {
                    height: 0,
                    width: 0,
                    escapement: 0,
                    orientation: 0,
                    weight: 400,
                    italic: false,
                    underline: false,
                    strike_out: false,
                    charset: wmf_core::parser::CharacterSet::ANSI_CHARSET,
                    out_precision:
                        wmf_core::parser::OutPrecision::OUT_DEFAULT_PRECIS,
                    clip_precision: BTreeSet::new(),
                    quality: wmf_core::parser::FontQuality::DEFAULT_QUALITY,
                    pitch_and_family: wmf_core::parser::PitchAndFamily {
                        family: wmf_core::parser::FamilyFont::FF_DONTCARE,
                        pitch: wmf_core::parser::PitchFont::VARIABLE_PITCH,
                    },
                    facename: "MS Sans Serif, sans-serif".to_owned(),
                }))
            }
            StockObject::DEFAULT_GUI_FONT
            | StockObject::SYSTEM_FONT
            | StockObject::DEVICE_DEFAULT_FONT => {
                Self::LogFont(Arc::new(system_font()))
            }
            StockObject::DEFAULT_PALETTE => {
                Self::LogPalette(Arc::new(crate::parser::LogPalette {
                    version: 0x0300,
                    number_of_entries: 0,
                    palette_entries: vec![],
                }))
            }
            StockObject::SYSTEM_FIXED_FONT => {
                Self::LogFont(Arc::new(crate::parser::LogFont {
                    height: 0,
                    width: 0,
                    escapement: 0,
                    orientation: 0,
                    weight: 400,
                    italic: false,
                    underline: false,
                    strike_out: false,
                    charset: wmf_core::parser::CharacterSet::ANSI_CHARSET,
                    out_precision:
                        wmf_core::parser::OutPrecision::OUT_DEFAULT_PRECIS,
                    clip_precision: BTreeSet::new(),
                    quality: wmf_core::parser::FontQuality::DEFAULT_QUALITY,
                    pitch_and_family: wmf_core::parser::PitchAndFamily {
                        family: wmf_core::parser::FamilyFont::FF_DONTCARE,
                        pitch: wmf_core::parser::PitchFont::FIXED_PITCH,
                    },
                    facename: "monospace".to_owned(),
                }))
            }
        }
    }
}

/// The font that draws text until a file selects another one.
fn system_font() -> crate::parser::LogFont {
    crate::parser::LogFont {
        height: 0,
        width: 0,
        escapement: 0,
        orientation: 0,
        weight: 400,
        italic: false,
        underline: false,
        strike_out: false,
        charset: wmf_core::parser::CharacterSet::ANSI_CHARSET,
        out_precision: wmf_core::parser::OutPrecision::OUT_DEFAULT_PRECIS,
        clip_precision: BTreeSet::new(),
        quality: wmf_core::parser::FontQuality::DEFAULT_QUALITY,
        pitch_and_family: wmf_core::parser::PitchAndFamily {
            family: wmf_core::parser::FamilyFont::FF_DONTCARE,
            pitch: wmf_core::parser::PitchFont::VARIABLE_PITCH,
        },
        facename: "Tahoma".to_owned(),
    }
}

/// PlaybackState: The playback device context at some point in EMF record
/// processing, including region definitions, color profiles, fonts and text
/// properties, and graphics drawing metadata. The elements of the PlaybackState
/// are grouped as shown in the following table.
#[derive(Clone, Debug)]
pub struct GraphicsEnvironment {
    pub regions: PlaybackStateRegions,
    pub color: PlaybackStateColors,
    pub text: PlaybackStateText,
    pub drawing: PlaybackStateDrawing,
}

impl Default for GraphicsEnvironment {
    fn default() -> Self {
        let (extent, origin) = (
            wmf_core::parser::SizeL { cx: 1000, cy: 1000 },
            wmf_core::parser::PointL { x: 0, y: 0 },
        );

        Self {
            regions: PlaybackStateRegions {
                // clipping: None,
                // meta_clipping: None,
                viewport: Viewport {
                    extent: extent.clone(),
                    origin: origin.clone(),
                },
                window: Window { extent, origin },
            },
            color: PlaybackStateColors::default(),
            text: PlaybackStateText::default(),
            drawing: PlaybackStateDrawing::default(),
        }
    }
}

/// The Regions group of elements control the output area and clipping
/// properties in the playback device context.
#[derive(Clone, Debug)]
pub struct PlaybackStateRegions {
    /// Clipping: The current clipping region, which with MetaClipping defines
    /// the bounds of the drawing area. The default value for the Clipping
    /// element is implementation-specific.
    // pub clipping: Option<crate::parser::RegionData>,
    /// MetaClipping: The current metaregion, which with the Clipping region
    /// defines the bounds of the drawing area.
    // pub meta_clipping: Option<crate::parser::RegionData>,
    /// Viewport: A rectangular drawing area using coordinates in the device
    /// space.
    pub viewport: Viewport,
    /// Window: A rectangular drawing area using the coordinates of the page
    /// space.
    pub window: Window,
}

/// Viewport: A rectangular drawing area using coordinates in the device space.
#[derive(Clone, Debug)]
pub struct Viewport {
    /// Extent: Horizontal and vertical sizes of the drawing area in device
    /// units.
    pub extent: wmf_core::parser::SizeL,
    /// Origin: Point value of the origin of the drawing area in device units.
    pub origin: wmf_core::parser::PointL,
}

/// Window: A rectangular drawing area using the coordinates of the page space.
#[derive(Clone, Debug)]
pub struct Window {
    /// Extent: Horizontal and vertical sizes of the drawing area in logical
    /// units.
    pub extent: wmf_core::parser::SizeL,
    /// Origin: Point value of the origin of the drawing area in logical units.
    pub origin: wmf_core::parser::PointL,
}

/// The Colors group of elements define the current state of color management in
/// the playback device context.
#[derive(Clone, Debug)]
pub struct PlaybackStateColors {
    pub color_adjustment: crate::parser::ColorAdjustment,
    /// Data field in `EMR_COLORMATCHTOTARGETW`, `EMR_SETICMPROFILEA`,
    /// `EMR_SETICMPROFILEW`.
    // pub color_profile: Vec<u8>,
    // pub color_profile_embedded: bool,
    // pub color_proofing: u32,
    // pub color_transform: Vec<u8>,
    pub icm_mode: crate::parser::ICMMode,
    pub pixel_format: Option<crate::parser::PixelFormatDescriptor>,
}

impl Default for PlaybackStateColors {
    fn default() -> Self {
        Self {
            color_adjustment: crate::parser::ColorAdjustment::default(),
            // color_profile: vec![],
            // color_profile_embedded: false,
            // color_proofing: 0,
            // color_transform: vec![],
            icm_mode: crate::parser::ICMMode::ICM_OFF,
            pixel_format: None,
        }
    }
}

/// The Text group of elements define the current font and text properties in
/// the playback device context.
///
/// Text elements are used by the following EMF text drawing records.
///
/// - EMR_EXTTEXTOUTA
/// - EMR_EXTTEXTOUTW
/// - EMR_POLYTEXTOUTA
/// - EMR_POLYTEXTOUTW
/// - EMR_SMALLTEXTOUT
#[derive(Clone, Debug, Default)]
pub struct PlaybackStateText {
    pub font_mapper_flags: u32,
    pub force_ufi_mapping: Option<crate::parser::UniversalFontId>,
    pub text_alignment: u32,
    pub text_justification: (i32, i32),
}

/// The Drawing group of elements define various graphics flags and other
/// metadata values that affect how the image in the EMF metafile is rendered.
#[derive(Clone, Debug)]
pub struct PlaybackStateDrawing {
    /// ArcDirection: The drawing direction for arcs and rectangles, from the
    /// ArcDirection enumeration.
    pub arc_direction: crate::parser::ArcDirection,
    /// BackgroundColor: The color used as background for drawing text, hatched
    /// brushes, and pen styles that are not solid lines, depending on the
    /// BackgroundMode value.
    pub background_color: wmf_core::parser::ColorRef,
    /// BackgroundMode: How to combine the drawing background with the
    /// BackgroundColor value, from the BackgroundMode enumeration.
    pub background_mode: crate::parser::BackgroundMode,
    /// BrushOrigin: The horizontal and vertical origin of the current brush in
    /// logical units, which is used as needed to maintain an alignment of
    /// patterns on the display surface.
    pub brush_origin: wmf_core::parser::PointL,
    pub current_position: wmf_core::parser::PointL,
    pub layout_mode: crate::parser::LayoutMode,
    // pub line_cap: u32,
    // pub line_join: u32,
    pub mapping_mode: crate::parser::MapMode,
    pub miter_limit: u32,
    pub path_bracket: bool,
    pub polyfill_mode: crate::parser::PolygonFillMode,
    pub rop2: wmf_core::parser::BinaryRasterOperation,
    pub stretch_blt_mode: crate::parser::StretchMode,
    pub text_color: wmf_core::parser::ColorRef,
}

impl Default for PlaybackStateDrawing {
    fn default() -> Self {
        Self {
            arc_direction: crate::parser::ArcDirection::AD_COUNTERCLOCKWISE,
            background_color: wmf_core::parser::ColorRef::white(),
            background_mode: crate::parser::BackgroundMode::OPAQUE,
            brush_origin: wmf_core::parser::PointL { x: 0, y: 0 },
            current_position: wmf_core::parser::PointL { x: 0, y: 0 },
            layout_mode: crate::parser::LayoutMode::LAYOUT_LTR,
            // line_cap: 0,
            // line_join: 0,
            mapping_mode: crate::parser::MapMode::MM_TEXT,
            miter_limit: 10,
            path_bracket: false,
            polyfill_mode: crate::parser::PolygonFillMode::ALTERNATE,
            rop2: wmf_core::parser::BinaryRasterOperation::R2_COPYPEN,
            stretch_blt_mode: crate::parser::StretchMode::STRETCH_ANDSCANS,
            text_color: wmf_core::parser::ColorRef::black(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_without_a_usable_size_has_no_extents() {
        let size = |(cx, cy): (u32, u32)| wmf_core::parser::SizeL { cx, cy };
        let usable = (100, 50);

        for unusable in [(0, 50), (100, 0), (1 << 31, 50), (100, 1 << 31)] {
            for (pixels, millimeters) in
                [(usable, unusable), (unusable, usable)]
            {
                let device = ReferenceDevice {
                    pixels: size(pixels),
                    millimeters: size(millimeters),
                };
                let extents =
                    device.fixed_extents(crate::parser::MapMode::MM_LOMETRIC);

                assert!(extents.is_none(), "{pixels:?}, {millimeters:?}");
            }
        }
    }

    #[test]
    fn extents_of_a_physical_unit_are_rounded() {
        let device = ReferenceDevice {
            pixels: wmf_core::parser::SizeL { cx: 400, cy: 200 },
            millimeters: wmf_core::parser::SizeL { cx: 100, cy: 50 },
        };
        let cases = [
            (crate::parser::MapMode::MM_LOMETRIC, (1_000, 500)),
            (crate::parser::MapMode::MM_HIMETRIC, (10_000, 5_000)),
            (crate::parser::MapMode::MM_LOENGLISH, (394, 197)),
            (crate::parser::MapMode::MM_HIENGLISH, (3_937, 1_969)),
            (crate::parser::MapMode::MM_TWIPS, (5_669, 2_835)),
        ];

        for (mode, expected) in cases {
            let (window, viewport) = device.fixed_extents(mode).unwrap();

            assert_eq!((window.cx, window.cy), expected, "{mode:?}");
            assert_eq!(
                (viewport.cx, viewport.cy.cast_signed()),
                (400, -200),
                "{mode:?}",
            );
        }
    }

    #[test]
    fn object_table_ignores_indexes_outside_the_table() {
        // (handles, index, whether the table has the index)
        let cases = [
            (0, 0, true),
            (0, 1, false),
            (3, 3, true),
            (3, 4, false),
            (3, 0x8000_0000, false),
            (3, usize::MAX, false),
        ];

        for (handles, index, is_inside) in cases {
            let mut table = EmfObjectTable::new(handles);
            let font = GraphicsObject::LogFont(Arc::new(system_font()));

            table.set(index, font);

            assert_eq!(
                matches!(table.get(index), GraphicsObject::LogFont(_)),
                is_inside,
                "set({index}) on a table of {handles} handles",
            );

            table.delete(index);

            assert!(
                matches!(table.get(index), GraphicsObject::Null),
                "delete({index}) on a table of {handles} handles",
            );
            assert_eq!(table.0.len(), handles + 1);
        }
    }

    #[test]
    fn cloning_a_variable_length_object_shares_its_data() {
        let pen = Arc::new(crate::parser::LogPenEx::black_pen());
        let object = GraphicsObject::Pen(Pen::LogPenEx(Arc::clone(&pen)));

        let GraphicsObject::Pen(Pen::LogPenEx(cloned)) = object.clone() else {
            panic!("the clone must keep the variant");
        };

        assert!(Arc::ptr_eq(&pen, &cloned));
    }
}
