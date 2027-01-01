mod arc;
mod bitmap;
mod block;
mod clip;
mod document;
mod emf_plus;
mod node;
mod path;
mod text;
mod util;

use alloc::sync::Arc;

use wmf_core::parser::{CharacterSet, PointL, RectL, SizeL};

use crate::{
    converter::{
        ConvertError, EmfPlusDispatcher, EmfPlusPlayer, PlayError,
        playback_device_context::{
            Area, Brush, EmfObjectTable, GraphicsEnvironment, GraphicsObject,
            PatternBrush, PlaybackDeviceContext, PlaybackStateColors,
            PlaybackStateDrawing, PlaybackStateRegions, PlaybackStateText,
            ReferenceDevice, SelectedObject, Viewport, Window, mul_div,
            point_s_to_point_l, round_half_up,
        },
        svg::{
            arc::{Ellipse, Position, sweep_between},
            block::Block,
            clip::{Clip, Shape, everything},
            node::{Data, Node},
            path::Path,
            util::{
                Fill, Stroke, as_point_string_from_point_l,
                color_from_color_ref, direction_of_move,
                is_at_current_position, is_pattern, polygon_fill_rule,
                share_ahead_of_reference, text_align, text_baseline,
                url_string,
            },
        },
    },
    imports::*,
    parser::{
        emf_plus::{
            EmfPlusDrawImage, EmfPlusHeader, is_emf_plus_comment,
            objects::EmfPlusObjectData,
        },
        *,
    },
};

/// Parses the EMF records in `buffer` and renders them into an SVG
/// document with the built-in [`SVGPlayer`]. When the input turns out
/// to be a WMF file, conversion falls back to the SVG player of
/// [`wmf_core`](crate::wmf_core) automatically.
///
/// This is a shorthand for [`convert`](crate::converter::convert) for
/// callers that do not need a custom
/// [`Player`](crate::converter::Player).
///
/// # Example
///
/// ```no_run
/// let emf_data = std::fs::read("input.emf").expect("failed to read file");
///
/// let svg = emf_core::converter::convert_to_svg(emf_data.as_slice())
///     .expect("failed to convert");
/// ```
pub fn convert_to_svg<B>(buffer: B) -> Result<Vec<u8>, ConvertError>
where
    B: crate::Read,
{
    crate::converter::convert(
        buffer,
        SVGPlayer::new(),
        wmf_core::converter::SVGPlayer::new(),
    )
}

/// The state of the player that EMR_SAVEDC saves.
struct SavedContext {
    clip: Clip,
    context: PlaybackDeviceContext,
    path: Path,
    selected_emf_object: SelectedObject,
}

pub struct SVGPlayer {
    context_stack: Vec<SavedContext>,
    clip: Clip,
    context: PlaybackDeviceContext,
    document: document::Document,
    emf_object_table: EmfObjectTable,
    emf_plus: emf_plus::State,
    // Reassembles and dispatches the EMF+ records embedded in
    // EMR_COMMENT payloads. Held here (not in the converter) so the
    // comment handler owns the EMF+ routing decision; its object
    // assembler must persist across comment records.
    emf_plus_dispatcher: EmfPlusDispatcher,
    selected_emf_object: SelectedObject,
    path: Path,
    // How many pattern brushes the metafile has created.
    pattern_brush_count: usize,
    // The definitions of the pattern brushes that have been used, by the id
    // of the brush and whether it is a mask. Encoding a bitmap again for
    // every small record that fills with it would multiply its size.
    pattern_tiles: BTreeMap<(usize, bool), String>,
    // The color that a block transfer has inverted the drawing with, until a
    // second inversion reverts the first one.
    inversion: Option<wmf_core::parser::ColorRef>,
    reference_device: Option<ReferenceDevice>,
    // How many bytes of paths EMR_SAVEDC has copied so far.
    saved_path_bytes: usize,
    window: Window,
}

impl Default for SVGPlayer {
    fn default() -> Self {
        Self {
            clip: Clip::default(),
            context_stack: vec![],
            context: PlaybackDeviceContext::default(),
            document: document::Document::default(),
            emf_object_table: EmfObjectTable::new(0),
            emf_plus: emf_plus::State::default(),
            emf_plus_dispatcher: EmfPlusDispatcher::new(),
            selected_emf_object: SelectedObject::default(),
            path: Path::default(),
            pattern_brush_count: 0,
            pattern_tiles: BTreeMap::new(),
            inversion: None,
            reference_device: None,
            saved_path_bytes: 0,
            window: Window {
                extent: wmf_core::parser::SizeL { cx: 0, cy: 0 },
                origin: wmf_core::parser::PointL { x: 0, y: 0 },
            },
        }
    }
}

impl SVGPlayer {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SVGPlayer {
    /// Upper bound on the device contexts that EMR_SAVEDC can stack.
    ///
    /// An 8-byte record saves a context of a few hundred bytes. The bound
    /// is far above any realistic nesting depth, even for producers that
    /// never restore a saved context, and keeps the stack within a few
    /// tens of megabytes.
    const MAX_SAVED_CONTEXTS: usize = 64 * 1024;
    /// Upper bound on the bytes of the paths that EMR_SAVEDC copies in the
    /// course of a metafile.
    ///
    /// An 8-byte record copies a path of any length, and each copy can be
    /// drawn once more. The bound is far above what a drawing needs that
    /// fills and outlines its paths one after the other, and keeps a file
    /// from multiplying a long path.
    const MAX_SAVED_PATH_BYTES: usize = 16 * 1024 * 1024;
    /// Corners that a polygon needs to add a figure to a path.
    const MIN_POLYGON_CORNERS: usize = 2;
    /// Points that a polyline needs to draw a line. Leaving out shorter
    /// ones keeps a record of many tiny polylines from expanding into as
    /// many invisible elements.
    const MIN_POLYLINE_POINTS: u32 = 2;

    /// Adds an element, of which only the part in the clipping region shows.
    fn push_element(&mut self, record_number: usize, element: Node) {
        let clip = self.clip.reference(&self.window, &mut self.document);

        self.document.clip_to(clip);
        self.document.push_element(record_number, element);
    }

    /// Adds an element that is blended with what has been drawn, of which
    /// only the part in the clipping region shows.
    fn push_blended_element(
        &mut self,
        record_number: usize,
        element: Node,
        mode: &str,
    ) {
        let clip = self.clip.reference(&self.window, &mut self.document);

        self.document.push_blended_element(record_number, element, mode, clip);
    }

    /// Makes the page white within `area`, of which only the part in the
    /// clipping region shows.
    fn lay_paper(&mut self, area: Node) {
        let clip = self.clip.reference(&self.window, &mut self.document);

        self.document.lay_paper(area, clip);
    }

    /// Combines the clipping region with `shape`.
    fn combine_clip(&mut self, shape: Shape, mode: RegionMode) {
        self.clip.combine(shape, mode, &self.window, &mut self.document);
    }

    /// Returns `rect`, which is in logical coordinates, as a shape to clip
    /// with.
    fn clip_rectangle(&self, rect: &RectL) -> Shape {
        if self.context.xform.is_axis_aligned() {
            return Shape::Area(self.context.transform_rect(rect));
        }

        Shape::Path {
            data: Self::polygon_outline(&self.context.transform_corners(rect)),
            fill_rule: "nonzero".to_owned(),
            texts: String::new(),
        }
    }

    /// The `fill` attribute value of the selected brush.
    fn current_fill(&mut self) -> String {
        let brush = self.selected_emf_object.brush.clone();

        self.fill_with(&brush)
    }

    /// The `fill` attribute value of `brush`.
    fn fill_with(&mut self, brush: &Brush) -> String {
        let brush = match brush {
            Brush::LogBrushEx(brush) => brush,
            Brush::Pattern(brush) => return self.pattern_fill(brush),
        };

        match Fill::from(&self.context, brush) {
            Fill::Pattern { pattern } => {
                let id = self.document.define(pattern);
                url_string(format!("#{id}").as_str())
            }
            Fill::Value { value } => value,
        }
    }

    /// The `fill` attribute value of a brush that repeats a bitmap. One
    /// pixel of it covers one unit of the device, whatever the transform.
    ///
    /// GDI has no translucent brushes, so files imitate them: they invert
    /// the drawing with a color, clear the black pixels of a pattern with
    /// R2_MASKPEN and invert the drawing again. This leaves the color where
    /// the pattern is black, and what was there before where it is white.
    fn pattern_fill(&mut self, brush: &PatternBrush) -> String {
        let header = &brush.dib.dib_header_info;
        let (width, height) = (header.width(), header.height());

        if width == 0 || height == 0 {
            return "none".to_owned();
        }

        let drawing = &self.context.graphics_environment.drawing;
        let is_translucent = !brush.is_monochrome
            && drawing.rop2
                == wmf_core::parser::BinaryRasterOperation::R2_MASKPEN
            && bitmap::is_black_and_white(&brush.dib);
        // The colors of the dark and the light pixels, unless the bitmap
        // brings along its own ones.
        let colors = if is_translucent {
            let color = self
                .inversion
                .as_ref()
                .map_or_else(|| "#000000".to_owned(), color_from_color_ref);

            Some((color, None))
        } else if brush.is_monochrome {
            Some((
                color_from_color_ref(&drawing.text_color),
                Some(color_from_color_ref(&drawing.background_color)),
            ))
        } else {
            None
        };
        let PointL { x, y } = drawing.brush_origin;

        let key = (brush.id, colors.is_some());
        let tile = if let Some(id) = self.pattern_tiles.get(&key) {
            id.clone()
        } else {
            let tile = bitmap::brush_tile(brush, colors.is_some());
            let id = self.document.define(tile);
            self.pattern_tiles.insert(key, id.clone());

            id
        };

        let pattern = Node::new("pattern").set("x", x).set("y", y);
        let pattern = if let Some((dark, light)) = colors {
            let area =
                Node::new("rect").set("width", width).set("height", height);
            let mut pattern = pattern
                .set("patternUnits", "userSpaceOnUse")
                .set("width", width)
                .set("height", height);

            if let Some(light) = light {
                pattern = pattern.add(area.clone().set("fill", light));
            }

            pattern.add(
                area.set("fill", dark)
                    .set("mask", url_string(&format!("#{tile}"))),
            )
        } else if (x, y) == (0, 0) {
            return url_string(&format!("#{tile}"));
        } else {
            // Takes everything else from the pattern that it refers to.
            pattern.set("href", format!("#{tile}"))
        };
        let id = self.document.define(pattern);

        url_string(&format!("#{id}"))
    }

    /// Adds a brush that repeats `dib` to the object table.
    fn create_pattern_brush(
        &mut self,
        index: u32,
        dib: wmf_core::parser::DeviceIndependentBitmap,
        is_monochrome: bool,
    ) {
        let brush = PatternBrush {
            id: self.pattern_brush_count,
            is_monochrome: is_monochrome
                && dib.dib_header_info.bit_count()
                    == wmf_core::parser::BitCount::BI_BITCOUNT_1,
            dib,
        };

        self.pattern_brush_count += 1;
        self.emf_object_table.set(
            index as usize,
            GraphicsObject::Brush(Brush::Pattern(Arc::new(brush))),
        );
    }

    /// The stroke of the selected pen.
    fn current_stroke(&self) -> Stroke {
        Stroke::from(self.selected_emf_object.pen.as_ref())
    }

    /// Draws the figures of a record that moves the current position to their
    /// end: they extend the path that is under construction, or are stroked
    /// right away outside of a path bracket.
    fn draw_figures(&mut self, record_number: usize, figures: &Data) {
        if self.context.graphics_environment.drawing.path_bracket {
            self.path.add_figures(figures);
        } else {
            self.stroke_figures(record_number, figures);
        }
    }

    /// Draws the figures of a record like `draw_figures`, but leaves the
    /// current position as it is.
    fn draw_separate_figures(&mut self, record_number: usize, figures: &Data) {
        if self.context.graphics_environment.drawing.path_bracket {
            self.path.add_separate_figures(figures);
        } else {
            self.stroke_figures(record_number, figures);
        }
    }

    fn stroke_figures(&mut self, record_number: usize, figures: &Data) {
        let path = Node::new("path").set("d", figures.to_string());

        self.stroke_shape(record_number, path);
    }

    /// Strokes `shape` with the selected pen.
    fn stroke_shape(&mut self, record_number: usize, shape: Node) {
        let shape = shape.set("fill", "none");
        let shape = self.current_stroke().set_props(&self.context, shape);

        self.push_element(record_number, shape);
    }

    /// Draws polygons, given by their corners in device coordinates: they
    /// extend the path that is under construction, or are drawn right away
    /// outside of a path bracket.
    ///
    /// Several polygons are a single shape, because the fill mode decides
    /// about the areas in which they overlap.
    fn draw_polygons(
        &mut self,
        record_number: usize,
        polygons: &[Vec<PointL>],
    ) {
        let outline = |min_corners: usize| {
            polygons
                .iter()
                .filter(|corners| corners.len() >= min_corners)
                .fold(Data::new(), |data, corners| {
                    data.append(&Self::polygon_outline(corners))
                })
        };

        if self.context.graphics_environment.drawing.path_bracket {
            self.extend_path(&outline(Self::MIN_POLYGON_CORNERS));
            return;
        }

        let shape = match polygons {
            [] => return,
            [corners] => Self::polygon_node(corners),
            _ => Node::new("path").set("d", outline(1).to_string()),
        };

        self.draw_shape(record_number, shape);
    }

    /// Fills and strokes `shape` with the selected brush and pen.
    fn draw_shape(&mut self, record_number: usize, shape: Node) {
        let stroke = self.current_stroke();
        let fill = self.current_fill();
        let fill_rule = polygon_fill_rule(
            self.context.graphics_environment.drawing.polyfill_mode,
        );
        let shape = shape.set("fill", fill).set("fill-rule", fill_rule);
        let shape = stroke.set_props(&self.context, shape);

        self.push_element(record_number, shape);
    }

    /// Fills the figures and the characters of `path` with the selected brush.
    fn fill_outlines(&mut self, record_number: usize, mut path: Path) {
        let fill = self.current_fill();

        // Text can have a transform, which would apply to a pattern as well,
        // while GDI aligns its brushes with the device.
        if is_pattern(&fill) && path.has_texts() {
            let texts = Node::new_raw(path.take_texts());
            let id = self.document.define(Node::new("clipPath").add(texts));
            let area = everything(&self.window);
            let node = Self::place(Node::new("rect"), &area)
                .set("clip-path", url_string(&format!("#{id}")))
                .set("fill", fill.as_str());

            self.push_element(record_number, node);
        }

        let fill_rule = polygon_fill_rule(
            self.context.graphics_environment.drawing.polyfill_mode,
        );

        for node in path.into_nodes() {
            let node = node
                .set("fill", fill.as_str())
                .set("fill-rule", fill_rule.as_str());

            self.push_element(record_number, node);
        }
    }

    /// Splits the corners of a record into its polygons. An empty polygon
    /// draws nothing, so it is left out.
    fn split_polygons(
        number_of_polygons: u32,
        polygon_point_count: &[u32],
        corners: Vec<PointL>,
    ) -> Result<Vec<Vec<PointL>>, PlayError> {
        let mut corners = corners.into_iter();
        let mut index = 0;
        let mut polygons = vec![];

        for i in 0..number_of_polygons {
            let Some(count) = polygon_point_count.get(i as usize) else {
                return Err(PlayError::invalid_record(format!(
                    "PolygonPointCount[{i}] is not defined"
                )));
            };

            if *count == 0 {
                continue;
            }

            let mut polygon = vec![];

            for _ in 0..*count {
                let Some(corner) = corners.next() else {
                    return Err(PlayError::invalid_record(format!(
                        "aPoints[{index}] is not defined"
                    )));
                };

                polygon.push(corner);
                index += 1;
            }

            polygons.push(polygon);
        }

        Ok(polygons)
    }

    /// Draws lines and curves from points in logical and in device
    /// coordinates, each of which has a type that tells what it is for.
    ///
    /// When a type makes no sense, GDI draws nothing, and the current position
    /// stays. Only a path still gets the figures ahead of that type.
    fn draw_typed_points(
        &mut self,
        record_number: usize,
        points: &[(PointL, PointL)],
        types: &[Point],
    ) {
        let figures = self.typed_figures(points, types);
        let drawing = &mut self.context.graphics_environment.drawing;

        match figures {
            Ok(figures) => {
                // This is the last point even if it closes a figure. Only the
                // lines of this record and of a path continue from the start
                // of the figure.
                if let Some((position, _)) = points.last() {
                    drawing.current_position = position.clone();
                }

                // Without lines, only the position of a path can change.
                if figures.has_segments() || drawing.path_bracket {
                    self.draw_figures(record_number, &figures);
                }
            }
            Err(figures) if drawing.path_bracket => {
                self.path.add_interrupted_figures(&figures);
            }
            Err(_) => {}
        }
    }

    /// Returns the lines and curves of points like `draw_typed_points`, or as
    /// an error those ahead of the first type that makes no sense.
    fn typed_figures(
        &self,
        points: &[(PointL, PointL)],
        types: &[Point],
    ) -> Result<Data, Data> {
        let text =
            |(_, point): &(PointL, PointL)| format!("{} {}", point.x, point.y);
        let mut figures = Data::new();
        let mut i = 0;

        while let (Some(point), Some(typ)) = (points.get(i), types.get(i)) {
            if *typ == Point::PT_MOVETO {
                figures = figures.move_to(text(point));
                i += 1;
                continue;
            }

            let (count, closes) = match types[i..] {
                [Point::PT_LINETO, ..] => (1, false),
                [Point::PT_LINETO_CLOSEFIGURE, ..] => (1, true),
                [
                    Point::PT_BEZIERTO,
                    Point::PT_BEZIERTO,
                    Point::PT_BEZIERTO,
                    ..,
                ] => (3, false),
                [
                    Point::PT_BEZIERTO,
                    Point::PT_BEZIERTO,
                    Point::PT_BEZIERTO_CLOSEFIGURE,
                    ..,
                ] => (3, true),
                _ => {
                    info!(?typ, "the type of a point is out of place");
                    return Err(figures);
                }
            };
            let Some(ends) = points.get(i..i + count) else {
                return Err(figures);
            };

            if figures.is_empty() {
                figures = self.figure_from_current_position();
            }

            figures = match ends {
                [end] => figures.line_to(text(end)),
                curve => {
                    figures.curve_to(curve.iter().map(text).collect::<Vec<_>>())
                }
            };

            if closes {
                figures = figures.close();
            }

            i += count;
        }

        Ok(figures)
    }

    /// Adds closed figures to the path that is under construction. They do
    /// not move the current position, so nothing continues from their end.
    fn extend_path(&mut self, figures: &Data) {
        self.path.add_separate_figures(figures);
    }

    /// Takes the path for a record that uses it up, or returns `None` when
    /// there is none. A path that is still under construction cannot be
    /// used, and stays as it is.
    fn take_path(&mut self) -> Option<Path> {
        if self.context.graphics_environment.drawing.path_bracket {
            info!("the path is not finished yet");
            return None;
        }

        let path = core::mem::take(&mut self.path);

        path.has_outlines().then_some(path)
    }

    /// Returns the start of the figure of a record that draws from the
    /// current position. This is a moveto, unless the path that is under
    /// construction ends there.
    fn figure_from_current_position(&self) -> Data {
        let drawing = &self.context.graphics_environment.drawing;

        if drawing.path_bracket {
            self.path.start()
        } else {
            self.figure_from(&drawing.current_position)
        }
    }

    /// Returns the start of a figure at `position`.
    fn figure_from(&self, position: &PointL) -> Data {
        let start = self.context.transform_point_l(position);

        Data::new().move_to(format!("{} {}", start.x, start.y))
    }

    /// Moves the current position without drawing a line.
    fn move_to(&mut self, position: PointL) {
        self.context.graphics_environment.drawing.current_position = position;

        // Only reflect MOVETO into the shared path while inside a path
        // bracket. Outside the bracket, updating the current position
        // is sufficient: subsequent LINETO/POLYLINETO records will
        // start drawing from that position.
        if self.context.graphics_environment.drawing.path_bracket {
            self.move_path();
        }
    }

    /// Lets the next figure of the path begin at the current position.
    fn move_path(&mut self) {
        let drawing = &self.context.graphics_environment.drawing;
        let start = self.figure_from(&drawing.current_position);

        self.path.move_to(start);
    }

    /// Places a `rect` or `image` element.
    fn place(node: Node, area: &Area) -> Node {
        node.set("x", area.left.to_string())
            .set("y", area.top.to_string())
            .set("width", area.width().to_string())
            .set("height", area.height().to_string())
    }

    /// Returns the element that outlines `rect`.
    fn rectangle_node(&self, rect: &RectL) -> Node {
        if self.context.xform.is_axis_aligned() {
            return Self::place(
                Node::new("rect"),
                &self.context.transform_rect(rect),
            );
        }

        Self::polygon_node(&self.context.transform_corners(rect))
    }

    /// Returns the closed figure that connects `corners`, which are in
    /// device coordinates.
    fn polygon_outline(corners: &[PointL]) -> Data {
        let Some((start, rest)) = corners.split_first() else {
            return Data::new();
        };

        rest.iter()
            .fold(
                Data::new().move_to(format!("{} {}", start.x, start.y)),
                |data, corner| {
                    data.line_to(format!("{} {}", corner.x, corner.y))
                },
            )
            .close()
    }

    /// Returns the element that connects `corners`, which are in device
    /// coordinates.
    fn polygon_node(corners: &[PointL]) -> Node {
        Node::new("polygon").set(
            "points",
            corners
                .iter()
                .map(as_point_string_from_point_l)
                .collect::<Vec<_>>()
                .join(" "),
        )
    }

    /// Returns the outline of `rect` as a figure of a path. Its direction
    /// decides whether the winding fill mode leaves a hole where figures
    /// overlap.
    fn rectangle_outline(&self, rect: &RectL) -> Data {
        let Area { left, top, right, bottom } = Area::from(rect);
        let [left_top, right_top, right_bottom, left_bottom] =
            self.context.transform_corners(&RectL { left, top, right, bottom });

        Self::polygon_outline(&match self
            .context
            .graphics_environment
            .drawing
            .arc_direction
        {
            ArcDirection::AD_COUNTERCLOCKWISE => {
                [right_top, left_top, left_bottom, right_bottom]
            }
            ArcDirection::AD_CLOCKWISE => {
                [right_bottom, left_bottom, left_top, right_top]
            }
        })
    }

    /// Returns the outline of the ellipse inside of `rect`, with a curve
    /// for each quarter. A curve can be transformed by its points, while an
    /// `ellipse` element has no way to express a rotation other than a
    /// transform, which would also distort its stroke.
    fn ellipse_outline(&self, rect: &RectL, direction: ArcDirection) -> Data {
        /// Distance of the control points from the ends of a quarter, which
        /// makes the curve follow a circle of radius 1.
        const KAPPA: f64 = 0.552_284_749_8;

        let area = Area::from(rect);
        let (rx, ry) =
            (f64::from(area.width()) / 2.0, f64::from(area.height()) / 2.0);
        let (cx, cy) = (f64::from(area.left) + rx, f64::from(area.top) + ry);
        // The quarters below run clockwise, as the y axis points down.
        let ry = match direction {
            ArcDirection::AD_CLOCKWISE => ry,
            ArcDirection::AD_COUNTERCLOCKWISE => -ry,
        };
        let point =
            |x: f64, y: f64| self.path_position((cx + x * rx, cy + y * ry));

        // The starts of the quarters. The next one is a quarter turn away.
        [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)]
            .into_iter()
            .fold(Data::new().move_to(point(1.0, 0.0)), |data, (x, y)| {
                data.curve_to(vec![
                    point(x - KAPPA * y, y + KAPPA * x),
                    point(KAPPA * x - y, x + KAPPA * y),
                    point(-y, x),
                ])
            })
            .close()
    }

    /// Returns the coordinates of `position` in path data.
    fn path_position(&self, (x, y): Position) -> String {
        let (x, y) = self.context.transform(x, y);

        format!("{} {}", round_half_up(x) as i32, round_half_up(y) as i32)
    }

    /// Adds an arc of `ellipse` to `data`, which ends at the start of it.
    fn append_arc(
        &self,
        data: Data,
        ellipse: &Ellipse,
        start: f64,
        sweep: f64,
    ) -> Data {
        ellipse.curves(start, sweep).into_iter().fold(data, |data, curve| {
            data.curve_to(Vec::from(curve.map(|v| self.path_position(v))))
        })
    }

    /// Returns the ellipse of a record with the start and the sweep of the
    /// arc between two radials, or `None` for an ellipse that is flat.
    fn arc_between(
        &self,
        rect: &RectL,
        start: &PointL,
        end: &PointL,
    ) -> Option<(Ellipse, f64, f64)> {
        let ellipse = Ellipse::within(rect)?;
        // The direction is the one on the device, unless a world transform
        // mirrors the arc.
        let direction = match (
            self.context.graphics_environment.drawing.arc_direction,
            self.context.is_page_mirrored(),
        ) {
            (ArcDirection::AD_CLOCKWISE, true) => {
                ArcDirection::AD_COUNTERCLOCKWISE
            }
            (ArcDirection::AD_COUNTERCLOCKWISE, true) => {
                ArcDirection::AD_CLOCKWISE
            }
            (direction, false) => direction,
        };
        let start = ellipse.angle_towards(start);
        let end = ellipse.angle_towards(end);

        Some((ellipse, start, sweep_between(start, end, direction)))
    }

    /// Whether GDI draws no figure within `rect`, because it has no width or
    /// no height on the device. An SVG would show the caps of its lines. A
    /// path takes the figure nevertheless.
    fn is_too_flat_to_draw(&self, rect: &RectL) -> bool {
        if self.context.graphics_environment.drawing.path_bracket {
            return false;
        }

        // Two corners of a rectangle that is turned can lie above each other
        // although it has an extent.
        let [start, others @ ..] = self.context.transform_corners(rect);

        Ellipse::within(rect).is_none()
            || others.iter().all(|corner| corner.x == start.x)
            || others.iter().all(|corner| corner.y == start.y)
    }

    /// Draws a line from the current position to the start of an arc and the
    /// arc itself, whose end becomes the current position.
    fn draw_arc_to(
        &mut self,
        record_number: usize,
        ellipse: &Ellipse,
        start: f64,
        sweep: f64,
    ) {
        let data = self
            .figure_from_current_position()
            .line_to(self.path_position(ellipse.point(start)));
        let figures = self.append_arc(data, ellipse, start, sweep);
        let (x, y) = ellipse.point(start + sweep);

        self.context.graphics_environment.drawing.current_position =
            PointL { x: round_half_up(x) as i32, y: round_half_up(y) as i32 };
        self.draw_figures(record_number, &figures);
    }

    /// Fills and strokes a closed figure, or adds it to the path that is
    /// under construction.
    fn draw_closed_figure(&mut self, record_number: usize, outline: &Data) {
        if self.context.graphics_environment.drawing.path_bracket {
            self.extend_path(outline);
            return;
        }

        self.draw_shape(
            record_number,
            Node::new("path").set("d", outline.to_string()),
        );
    }

    /// Returns the outline of `rect` with corners that are quarters of an
    /// ellipse of the size `corner`.
    fn round_rectangle_outline(&self, rect: &RectL, corner: &SizeL) -> Data {
        use core::f64::consts::FRAC_PI_2;

        let area = Area::from(rect);
        // `SizeL` stores negative sizes as their u32 bit pattern.
        let radius = |size: u32, side: u32| {
            f64::from(size.cast_signed().unsigned_abs().min(side)) / 2.0
        };
        let radii =
            (radius(corner.cx, area.width()), radius(corner.cy, area.height()));

        if radii.0 == 0.0 || radii.1 == 0.0 {
            return self.rectangle_outline(rect);
        }

        let left = f64::from(area.left) + radii.0;
        let top = f64::from(area.top) + radii.1;
        let right = f64::from(area.right) - radii.0;
        let bottom = f64::from(area.bottom) - radii.1;
        // The centers of the corners with the angle at which their quarter
        // starts, clockwise from the top right one.
        let mut corners = [
            ((right, top), -FRAC_PI_2),
            ((right, bottom), 0.0),
            ((left, bottom), FRAC_PI_2),
            ((left, top), 2.0 * FRAC_PI_2),
        ];
        let sweep =
            match self.context.graphics_environment.drawing.arc_direction {
                ArcDirection::AD_CLOCKWISE => FRAC_PI_2,
                ArcDirection::AD_COUNTERCLOCKWISE => {
                    corners.reverse();
                    -FRAC_PI_2
                }
            };

        corners
            .into_iter()
            .fold(Data::new(), |data, (center, angle)| {
                let start = if sweep < 0.0 { angle + FRAC_PI_2 } else { angle };
                let ellipse = Ellipse { center, radii };
                let position = self.path_position(ellipse.point(start));
                let data = if data.is_empty() {
                    data.move_to(position)
                } else {
                    data.line_to(position)
                };

                self.append_arc(data, &ellipse, start, sweep)
            })
            .close()
    }

    /// Draws `text` along with its rectangle, which can have the background
    /// color, and limit the characters.
    fn draw_text(
        &mut self,
        record_number: usize,
        graphics_mode: GraphicsMode,
        text: &TextLine<'_>,
    ) {
        let options = text.options;
        let former_clip = self.clip.clone();
        // Only the outlines of the characters become part of a path.
        let rectangle = text.rectangle.filter(|_| {
            !options.contains(ExtTextOutOptions::ETO_NO_RECT)
                && !self.context.graphics_environment.drawing.path_bracket
        });

        if let Some(rectangle) = rectangle {
            if options.contains(ExtTextOutOptions::ETO_OPAQUE)
                && rectangle.left != rectangle.right
                && rectangle.top != rectangle.bottom
            {
                let color = color_from_color_ref(
                    &self.context.graphics_environment.drawing.background_color,
                );

                self.fill_block(record_number, rectangle, &color);
            }

            if options.contains(ExtTextOutOptions::ETO_CLIPPED)
                && !text.string.is_empty()
            {
                let shape = self.clip_rectangle(rectangle);

                self.combine_clip(shape, RegionMode::RGN_AND);
            }
        }

        self.draw_characters(record_number, graphics_mode, text);
        self.clip = former_clip;
    }

    /// Draws the characters of `text` with the selected font.
    fn draw_characters(
        &mut self,
        record_number: usize,
        graphics_mode: GraphicsMode,
        &TextLine { string, places, reference, options, .. }: &TextLine<'_>,
    ) {
        if string.is_empty() {
            return;
        }

        let font = &self.selected_emf_object.font;
        let alignment = self.context.graphics_environment.text.text_alignment;
        let reference = if is_at_current_position(alignment) {
            &self.context.graphics_environment.drawing.current_position
        } else {
            reference
        };
        let point = self.context.transform_point_l(reference);
        // The transform of turned text moves it to its reference point, so
        // that the text itself starts at the origin.
        let (point, placement) = match self
            .context
            .text_orientation(graphics_mode)
        {
            Some([m11, m12, m21, m22]) => {
                let PointL { x, y } = point;

                (
                    PointL { x: 0, y: 0 },
                    Some(format!("matrix({m11} {m12} {m21} {m22} {x} {y})")),
                )
            }
            None => (point, None),
        };

        // A line below or through the text would have gaps between characters
        // that are placed one by one.
        let placed = if font.underline || font.strike_out {
            None
        } else {
            crate::converter::svg::text::place_characters(
                string,
                places,
                share_ahead_of_reference(alignment),
                font.axes_of_text(&self.context, graphics_mode),
                &point,
            )
        };
        let text = placed
            .unwrap_or_else(|| {
                Node::new("text")
                    .set("x", point.x.to_string())
                    .set("y", point.y.to_string())
                    .set("text-anchor", text_align(alignment))
                    .add(Node::new_text(string))
            })
            .set("dominant-baseline", text_baseline(alignment));
        let (text, styles) = font.set_props(
            &self.context,
            graphics_mode,
            text,
            &point,
            placement,
        );
        let text = text.set("style", styles.join(""));

        // Only the outlines of the characters become part of the path, not
        // their color.
        if self.context.graphics_environment.drawing.path_bracket {
            if options.contains(ExtTextOutOptions::ETO_GLYPH_INDEX) {
                self.path.add_glyphs(&text);
            } else if !self.is_blank(string) {
                self.path.add_text(&text);
            }

            return;
        }

        let color = color_from_color_ref(
            &self.context.graphics_environment.drawing.text_color,
        );

        self.push_element(record_number, text.set("fill", color));
    }

    /// Whether the selected font has no outline for any character of
    /// `string`.
    fn is_blank(&self, string: &str) -> bool {
        let charset = self.selected_emf_object.font.charset;
        // A font of symbols has characters of its own behind the space, and
        // all of them also from U+F000 on.
        let is_blank = if charset == CharacterSet::SYMBOL_CHARSET {
            |c| matches!(c, '\0'..=' ' | '\u{F000}'..='\u{F020}')
        } else {
            |c: char| c.is_whitespace() || c.is_control()
        };

        string.chars().all(is_blank)
    }

    /// Draws the strings of a record in which they share all attributes.
    fn draw_texts(
        &mut self,
        record_number: usize,
        graphics_mode: GraphicsMode,
        texts: &[EmrText],
    ) {
        let charset = self.selected_emf_object.font.charset;

        for text in texts {
            let places = text.places(charset);

            self.draw_text(record_number, graphics_mode, &TextLine {
                string: &text.decode(charset),
                places: &places,
                reference: &text.reference,
                rectangle: text.rectangle.as_ref(),
                options: text.options,
            });

            // Without spacing, only the font tells where the text ends, and
            // the current position stays.
            if let Some(end) = places.last() {
                self.move_behind_text(graphics_mode, *end);
            }
        }
    }

    /// Moves the current position past text if the text alignment asks for
    /// it: to its end, or to its start if it is right-aligned. Centered text
    /// does not move the position. The text ends `along` the baseline and
    /// `above` it.
    fn move_behind_text(
        &mut self,
        graphics_mode: GraphicsMode,
        (along, above): (f64, f64),
    ) {
        let alignment = self.context.graphics_environment.text.text_alignment;
        let Some(direction) = direction_of_move(alignment) else {
            return;
        };
        let (x, y) = self.selected_emf_object.font.offset_from_baseline(
            &self.context,
            graphics_mode,
            direction * along,
            direction * above,
        );
        let start = &self.context.graphics_environment.drawing.current_position;
        let end = PointL {
            x: round_half_up(f64::from(start.x) + x) as i32,
            y: round_half_up(f64::from(start.y) + y) as i32,
        };

        self.move_to(end);
    }

    /// Draws `picture`, which shows the source of `block`, over the
    /// destination.
    fn draw_picture(
        &mut self,
        record_number: usize,
        picture: Node,
        block: &Block,
    ) {
        let picture = self.stretch_picture(picture, block);

        self.push_element(record_number, picture);
    }

    /// Returns the area of the device that the destination of `block` covers.
    /// The transform has to be axis-aligned. One that is not finite covers no
    /// area, and gets one that is valid in an SVG.
    fn block_area(&self, block: &Block) -> Area {
        self.context
            .transform_rect(block.destination())
            .moved_by(block.offset())
    }

    /// Returns the element that outlines the destination of `block`.
    fn block_node(&self, block: &Block) -> Node {
        if self.context.xform.is_axis_aligned() {
            return Self::place(Node::new("rect"), &self.block_area(block));
        }

        let (x, y) = block.offset();
        let corners =
            self.context.transform_corners(block.destination()).map(|corner| {
                PointL {
                    x: corner.x.saturating_add(x),
                    y: corner.y.saturating_add(y),
                }
            });

        Self::polygon_node(&corners)
    }

    /// Stretches `picture`, which is an `image` or a part of one in an `svg`
    /// element and shows the source of `block`, over the destination.
    fn stretch_picture(&self, picture: Node, block: &Block) -> Node {
        // The bitmap runs from the first corner of the destination to the
        // opposite one, which mirrors it for a negative size, and then
        // through the transform.
        let destination = block.oriented_destination();
        let origin = XForm {
            m11: if destination.right < destination.left { -1.0 } else { 1.0 },
            m22: if destination.bottom < destination.top { -1.0 } else { 1.0 },
            dx: destination.left as f32,
            dy: destination.top as f32,
            ..XForm::default()
        };
        let xform = origin.then(&self.context.xform);

        // The area has integer coordinates, whatever the transform is.
        if xform.is_upright() || !xform.is_finite() {
            Self::place(picture, &self.block_area(block))
        } else {
            let XForm { m11, m12, m21, m22, dx, dy } = xform;
            let (offset_x, offset_y) = block.offset();
            let (dx, dy) = (dx + offset_x as f32, dy + offset_y as f32);
            let area = Area::from(&destination);

            let picture = picture
                .set("width", area.width().to_string())
                .set("height", area.height().to_string());
            // SVG 1.1 has no transform attribute for a nested svg element.
            let picture = if picture.is_element("svg") {
                Node::new("g").add(picture)
            } else {
                picture
            };

            picture.set(
                "transform",
                format!("matrix({m11} {m12} {m21} {m22} {dx} {dy})"),
            )
        }
    }

    /// Transfers a block of pixels to the rectangle at `position`.
    ///
    /// SVG can only blend colors, not combine their bits. The result is the
    /// same as long as one of the two colors is black or white, like in the
    /// masks that files draw to imitate transparency.
    fn transfer_block(
        &mut self,
        record_number: usize,
        operation: wmf_core::parser::TernaryRasterOperation,
        (position, size): ((i32, i32), (i32, i32)),
        source: bitmap::Source,
    ) {
        use wmf_core::parser::TernaryRasterOperation;

        if size.0 == 0 || size.1 == 0 {
            info!(?size, "a block transfer to an empty area is skipped");
            return;
        }

        let destination = Self::rect_of_size(position, size);
        let (is_inverted, blend_mode) = match operation {
            TernaryRasterOperation::BLACKNESS => {
                self.fill_block(record_number, &destination, "#000000");
                return;
            }
            TernaryRasterOperation::WHITENESS => {
                self.fill_block(record_number, &destination, "#FFFFFF");
                return;
            }
            TernaryRasterOperation::PATCOPY => {
                // The binary raster operation applies only to shapes.
                let rop2 = core::mem::replace(
                    &mut self.context.graphics_environment.drawing.rop2,
                    wmf_core::parser::BinaryRasterOperation::R2_COPYPEN,
                );
                let fill = self.current_fill();
                self.context.graphics_environment.drawing.rop2 = rop2;
                self.fill_block(record_number, &destination, &fill);
                return;
            }
            TernaryRasterOperation::PATINVERT => {
                self.track_inversion();
                return;
            }
            TernaryRasterOperation::SRCCOPY => (false, None),
            TernaryRasterOperation::NOTSRCCOPY => (true, None),
            TernaryRasterOperation::SRCAND => (false, Some("multiply")),
            TernaryRasterOperation::SRCPAINT => (false, Some("screen")),
            TernaryRasterOperation::SRCINVERT => (false, Some("difference")),
            TernaryRasterOperation::MERGEPAINT => (true, Some("screen")),
            _ => {
                info!(?operation, "the raster operation is not implemented");
                return;
            }
        };

        let source_size = source.size;
        let Some((mut dib, block)) = source.stretch_over(
            destination,
            operation == TernaryRasterOperation::SRCCOPY,
            &self.context,
        ) else {
            info!(?operation, "a block transfer lacks its source bitmap");
            return;
        };
        let area = block.source();

        if Self::has_no_pixel(source_size, &area) {
            info!(?operation, "a block transfer without a pixel is skipped");
            return;
        }

        // What is black when an inversion is reverted takes on its color.
        let mask_color = self
            .inversion
            .as_ref()
            .filter(|_| {
                operation == TernaryRasterOperation::SRCAND
                    && bitmap::is_black_and_white(&dib)
            })
            .map(color_from_color_ref);

        if mask_color.is_some() {
            dib.colors = bitmap::dark_color_mask(&dib);
        }

        let picture =
            self.stretch_picture(bitmap::picture(dib, &area, false), &block);

        if let Some(color) = mask_color {
            let mask = self.document.define(
                Node::new("mask")
                    .add(picture.set("style", bitmap::CRISP_RENDERING)),
            );
            let rect = self
                .block_node(&block)
                .set("fill", color)
                .set("stroke", "none")
                .set("mask", url_string(&format!("#{mask}")));

            self.push_element(record_number, rect);

            return;
        }

        let picture = if is_inverted {
            let filter = self.document.define(Self::inversion_filter());

            Node::new("g")
                .set("filter", url_string(&format!("#{filter}")))
                .add(picture)
        } else {
            picture
        };

        if let Some(mode) = blend_mode {
            // Multiplying with white paper is the same as without any.
            if operation != TernaryRasterOperation::SRCAND {
                self.lay_paper(self.block_node(&block));
            }

            self.push_blended_element(
                record_number,
                picture.set("style", bitmap::CRISP_RENDERING),
                mode,
            );
        } else {
            self.push_element(record_number, picture);
        }
    }

    /// Fills `destination` without an outline.
    fn fill_block(
        &mut self,
        record_number: usize,
        destination: &RectL,
        fill: &str,
    ) {
        let rect = self
            .rectangle_node(destination)
            .set("fill", fill)
            .set("stroke", "none");

        self.push_element(record_number, rect);
    }

    /// Returns the outline of the region of a record, whose rectangles are
    /// in logical coordinates, or `None` when it covers nothing.
    fn region_outline(&self, region: &[RegionData]) -> Option<Data> {
        let outline = region
            .iter()
            .flat_map(|region| &region.data)
            .filter(|rect| rect.left != rect.right && rect.top != rect.bottom)
            .fold(Data::new(), |data, rect| {
                data.append(&Self::polygon_outline(
                    &self.context.transform_corners(rect),
                ))
            });

        (!outline.is_empty()).then_some(outline)
    }

    /// Fills the region of a record with `fill`.
    fn fill_region(
        &mut self,
        record_number: usize,
        region: &[RegionData],
        fill: &str,
    ) {
        let Some(outline) = self.region_outline(region) else {
            return;
        };

        self.push_element(
            record_number,
            Node::new("path")
                .set("d", outline.to_string())
                .set("fill", fill)
                .set("stroke", "none"),
        );
    }

    /// Fills the border inside of the region of a record with `fill`. It is
    /// `width` wide at the left and right edges of the region, and `height`
    /// high at the top and bottom edges, in logical units.
    ///
    /// Like in GDI, the border is what the region loses when it is
    /// intersected with copies of itself that are moved in each direction.
    /// The rectangles of a region touch each other, so their own outlines
    /// do not tell where its edges are.
    fn frame_region(
        &mut self,
        record_number: usize,
        region: &[RegionData],
        (width, height): (i32, i32),
        fill: &str,
    ) {
        let Some(outline) = self.region_outline(region) else {
            return;
        };
        let (horizontal, vertical) = (
            self.device_distance(width.unsigned_abs().into(), 0.0),
            self.device_distance(0.0, height.unsigned_abs().into()),
        );

        if (horizontal, vertical) == ((0.0, 0.0), (0.0, 0.0)) {
            return;
        }

        let region = self.document.define(
            Node::new("clipPath")
                .add(Node::new("path").set("d", outline.to_string())),
        );
        let clip = url_string(&format!("#{region}"));
        let page = Self::place(Node::new("rect"), &everything(&self.window));
        // Adding zero turns a negative zero into a positive one.
        let translate =
            |(x, y): (f64, f64)| format!("translate({} {})", x + 0.0, y + 0.0);
        // Each group is moved relative to the one around it.
        let steps = [
            horizontal,
            (-2.0 * horizontal.0, -2.0 * horizontal.1),
            (horizontal.0 + vertical.0, horizontal.1 + vertical.1),
            (-2.0 * vertical.0, -2.0 * vertical.1),
        ];
        let inside = steps.into_iter().rev().fold(
            // Moved back by the sum of the steps, or it would not cover the
            // page when the border is higher than the page.
            page.clone()
                .set("fill", "#000000")
                .set("transform", translate(vertical)),
            |inner, step| {
                Node::new("g")
                    .set("clip-path", &clip)
                    .set("transform", translate(step))
                    .add(inner)
            },
        );
        let mask = self.document.define(
            Self::place(Node::new("mask"), &everything(&self.window))
                .set("maskUnits", "userSpaceOnUse")
                .add(page.clone().set("fill", "#FFFFFF"))
                .add(inside),
        );

        self.push_element(
            record_number,
            Node::new("g").set("clip-path", clip).add(
                page.set("fill", fill)
                    .set("mask", url_string(&format!("#{mask}"))),
            ),
        );
    }

    /// Returns a distance in logical units as one in device units. Like the
    /// width of a pen, it does not get shorter than one unit.
    fn device_distance(&self, x: f64, y: f64) -> (f64, f64) {
        let origin = self.context.transform(0.0, 0.0);
        let (x, y) = self.context.transform(x, y);
        let (x, y) = (x - origin.0, y - origin.1);
        let longest = x.abs().max(y.abs());

        // SVG has no notation for the values that a broken transform gives.
        // `max` ignores NaN, so it does not tell about both of them.
        if longest == 0.0 || !x.is_finite() || !y.is_finite() {
            return (0.0, 0.0);
        }

        let scale = (1.0 / longest).max(1.0);

        (x * scale, y * scale)
    }

    /// Returns the `fill` attribute value of the brush at `index` of the
    /// object table, which can also stand for a stock object. Without a
    /// brush there, GDI draws nothing.
    fn fill_at(&mut self, index: u32) -> Option<String> {
        if let Some(GraphicsObject::Brush(brush)) = self.graphics_object(index)
        {
            return Some(self.fill_with(&brush));
        }

        info!(index, "the brush is not found");

        None
    }

    /// Returns the object at `index` of the object table, which can also
    /// stand for a stock object.
    fn graphics_object(&self, index: u32) -> Option<GraphicsObject> {
        match self.emf_object_table.get(index as usize) {
            GraphicsObject::Null => {
                StockObject::from_repr(index).map(|stock_object| {
                    GraphicsObject::from(
                        &self.selected_emf_object,
                        stock_object,
                    )
                })
            }
            object => Some(object.clone()),
        }
    }

    /// Keeps track of an inversion of the drawing with the selected brush.
    ///
    /// The inversion itself is not drawn. `pattern_fill` and `transfer_block`
    /// need the color for the masks that are drawn before the inversion is
    /// reverted.
    fn track_inversion(&mut self) {
        self.inversion =
            match (self.inversion.take(), &self.selected_emf_object.brush) {
                (None, Brush::LogBrushEx(LogBrushEx::Solid { color })) => {
                    Some(color.clone())
                }
                _ => None,
            };
    }

    /// Returns a filter that inverts the colors.
    fn inversion_filter() -> Node {
        let channels = ["feFuncR", "feFuncG", "feFuncB"].into_iter().fold(
            Node::new("feComponentTransfer"),
            |transfer, name| {
                transfer.add(
                    Node::new(name)
                        .set("type", "table")
                        .set("tableValues", "1 0"),
                )
            },
        );

        // Filters use linear light by default, but GDI inverts the values.
        Node::new("filter")
            .set("color-interpolation-filters", "sRGB")
            .add(channels)
    }

    /// Returns the rectangle at (`x`, `y`) that a record gives by its size.
    /// A negative size extends to the left or upwards.
    fn rect_of_size((x, y): (i32, i32), (width, height): (i32, i32)) -> RectL {
        RectL {
            left: x,
            top: y,
            right: x.saturating_add(width),
            bottom: y.saturating_add(height),
        }
    }

    /// Whether `area` has no pixel although the record gives the source a
    /// size: a transform can scale it to nothing, and the coordinates end
    /// at the limits of `i32`. Such an area must not be drawn, as an empty
    /// one stands for the whole bitmap.
    fn has_no_pixel((cx_src, cy_src): (i32, i32), area: &Area) -> bool {
        (cx_src != 0 && area.width() == 0)
            || (cy_src != 0 && area.height() == 0)
    }

    /// The extent of the window and the viewport until a record sets them.
    /// The bounds can be wider than i32, but a mapping reads an extent past
    /// that as a negative one.
    fn initial_extent(&self) -> SizeL {
        let SizeL { cx, cy } = self.window.extent;
        let max = i32::MAX.cast_unsigned();

        SizeL { cx: cx.min(max), cy: cy.min(max) }
    }

    /// Whether the mapping mode allows records to change the extents of
    /// the window and the viewport. They are fixed in every other mode.
    fn has_variable_extents(&self) -> bool {
        matches!(
            self.context.graphics_environment.drawing.mapping_mode,
            MapMode::MM_ISOTROPIC | MapMode::MM_ANISOTROPIC,
        )
    }

    /// Scales `extent` by `x_num / x_denom` and `y_num / y_denom`. Like in
    /// GDI, an extent of zero becomes one.
    ///
    /// The denominators must not be zero; the record parsers reject such
    /// records.
    fn scale_extent(
        extent: &SizeL,
        (x_num, x_denom): (i32, i32),
        (y_num, y_denom): (i32, i32),
    ) -> SizeL {
        let scale = |value: u32, num: i32, denom: i32| {
            // `SizeL` stores negative extents as their u32 bit pattern.
            match mul_div(value.cast_signed(), num, denom) {
                0 => 1,
                scaled => scaled.cast_unsigned(),
            }
        };

        SizeL {
            cx: scale(extent.cx, x_num, x_denom),
            cy: scale(extent.cy, y_num, y_denom),
        }
    }
}

impl crate::converter::Player for SVGPlayer {
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip_all,
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn generate(self) -> Result<Vec<u8>, PlayError> {
        let Self { document, window, .. } = self;
        let view_box = format!(
            "{} {} {} {}",
            window.origin.x,
            window.origin.y,
            window.extent.cx,
            window.extent.cy,
        );

        Ok(document.render(&view_box).into_bytes())
    }

    /// The EMF records of a metafile that is EMF+ Only belong to the drawing
    /// just behind an EmfPlusGetDC record.
    fn skips_emf_records(&self) -> bool {
        self.emf_plus.is_emf_plus_only()
            && !self.emf_plus_dispatcher.is_emf_announced()
    }

    // .
    // .
    // Functions to handle Bitmap Record
    // .
    // .
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn alpha_blend(
        mut self,
        record_number: usize,
        record: EMR_ALPHABLEND,
    ) -> Result<Self, PlayError> {
        const AC_SRC_ALPHA: u8 = 0x01;

        // GDI does not mirror the bitmap for a negative size but fails.
        if record.cx_dest <= 0
            || record.cy_dest <= 0
            || record.cx_src <= 0
            || record.cy_src <= 0
        {
            info!(
                cx_dest = %record.cx_dest,
                cy_dest = %record.cy_dest,
                cx_src = %record.cx_src,
                cy_src = %record.cy_src,
                "EMR_ALPHABLEND is skipped because of its size.",
            );
            return Ok(self);
        }

        let BlendFunction { src_constant_alpha, alpha_format, .. } =
            record.blend_function;
        let Some(dib) = bitmap::parse_dib(
            &record.bmi_src,
            record.bits_src,
            record.usage_src,
        ) else {
            return Ok(self);
        };
        let has_alpha = alpha_format == AC_SRC_ALPHA;

        if has_alpha && !bitmap::is_bgra(&dib) {
            info!(
                "EMR_ALPHABLEND is skipped because its bitmap has no alpha \
                 channel.",
            );
            return Ok(self);
        }

        let source = bitmap::transform_blended_source(
            &record.x_form_src,
            &Self::rect_of_size(
                (record.x_src, record.y_src),
                (record.cx_src, record.cy_src),
            ),
        );

        // GDI fails also for a source that a transform mirrors.
        if !bitmap::contains(&dib, &source) {
            info!(
                ?source,
                "EMR_ALPHABLEND is skipped because its source does not lie \
                 within the bitmap.",
            );
            return Ok(self);
        }

        let block = Block::blended(
            source,
            Self::rect_of_size(
                (record.x_dest, record.y_dest),
                (record.cx_dest, record.cy_dest),
            ),
            &self.context,
        );
        let picture = bitmap::picture(dib, &block.source(), has_alpha);
        let picture = if src_constant_alpha == u8::MAX {
            picture
        } else {
            let opacity = f32::from(src_constant_alpha) / f32::from(u8::MAX);

            picture.set("opacity", format!("{opacity:.3}"))
        };

        self.draw_picture(record_number, picture, &block);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn bit_blt(
        mut self,
        record_number: usize,
        record: EMR_BITBLT,
    ) -> Result<Self, PlayError> {
        let size = (record.cx_dest, record.cy_dest);

        self.transfer_block(
            record_number,
            record.bit_blt_raster_operation,
            ((record.x_dest, record.y_dest), size),
            bitmap::Source {
                bmi_src: record.bmi_src,
                bits_src: record.bits_src,
                usage_src: record.usage_src,
                x_form_src: Some(record.x_form_src),
                rect: Self::rect_of_size((record.x_src, record.y_src), size),
                size,
            },
        );

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn mask_blt(
        self,
        record_number: usize,
        record: EMR_MASKBLT,
    ) -> Result<Self, PlayError> {
        info!("EMR_MASKBLT: not implemented");
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn plg_blt(
        self,
        record_number: usize,
        record: EMR_PLGBLT,
    ) -> Result<Self, PlayError> {
        info!("EMR_PLGBLT: not implemented");
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_dibits_to_device(
        mut self,
        record_number: usize,
        record: EMR_SETDIBITSTODEVICE,
    ) -> Result<Self, PlayError> {
        // A negative size does not mirror the bitmap: GDI takes the size of
        // this record as unsigned.
        if record.cx_src <= 0 || record.cy_src <= 0 {
            info!(
                cx_src = %record.cx_src,
                cy_src = %record.cy_src,
                "EMR_SETDIBITSTODEVICE is skipped because its area is empty.",
            );
            return Ok(self);
        }

        let Some(dib) = bitmap::parse_dib(
            &record.bmi_src,
            record.bits_src,
            record.usage_src,
        ) else {
            return Ok(self);
        };
        let size = (record.cx_src, record.cy_src);
        let picture = bitmap::scans_picture(
            dib,
            &Self::rect_of_size((record.x_src, record.y_src), size),
            record.i_start_scan,
            record.c_scans,
        );

        if let Some(picture) = picture {
            // Only the position is subject to the transform. A pixel of the
            // bitmap always covers a pixel of the device.
            let PointL { x, y } = self.context.transform_point_l(&PointL {
                x: record.x_dest,
                y: record.y_dest,
            });
            let area = Area::from(&Self::rect_of_size((x, y), size));

            self.push_element(record_number, Self::place(picture, &area));
        }

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn stretch_blt(
        mut self,
        record_number: usize,
        record: EMR_STRETCHBLT,
    ) -> Result<Self, PlayError> {
        let size = (record.cx_src, record.cy_src);

        self.transfer_block(
            record_number,
            record.bit_bt_raster_operation,
            ((record.x_dest, record.y_dest), (record.cx_dest, record.cy_dest)),
            bitmap::Source {
                bmi_src: record.bmi_src,
                bits_src: record.bits_src,
                usage_src: record.usage_src,
                x_form_src: Some(record.x_form_src),
                rect: Self::rect_of_size((record.x_src, record.y_src), size),
                size,
            },
        );

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn stretch_dibits(
        mut self,
        record_number: usize,
        record: EMR_STRETCHDIBITS,
    ) -> Result<Self, PlayError> {
        let size = (record.cx_src, record.cy_src);

        self.transfer_block(
            record_number,
            record.bit_bt_raster_operation,
            ((record.x_dest, record.y_dest), (record.cx_dest, record.cy_dest)),
            bitmap::Source {
                bmi_src: record.bmi_src,
                bits_src: record.bits_src,
                usage_src: record.usage_src,
                x_form_src: None,
                rect: Self::rect_of_size((record.x_src, record.y_src), size),
                size,
            },
        );

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn transparent_blt(
        mut self,
        record_number: usize,
        record: EMR_TRANSPARENTBLT,
    ) -> Result<Self, PlayError> {
        let size = (record.cx_src, record.cy_src);

        // GDI does not mirror the bitmap for a negative size but fails.
        if record.cx_dest <= 0
            || record.cy_dest <= 0
            || size.0 < 0
            || size.1 < 0
        {
            info!(
                cx_dest = %record.cx_dest,
                cy_dest = %record.cy_dest,
                cx_src = %record.cx_src,
                cy_src = %record.cy_src,
                "EMR_TRANSPARENTBLT is skipped because of its size.",
            );
            return Ok(self);
        }

        let Some(dib) = bitmap::parse_dib(
            &record.bmi_src,
            record.bits_src,
            record.usage_src,
        ) else {
            return Ok(self);
        };
        let rect = Self::rect_of_size((record.x_src, record.y_src), size);
        let block = Block::stretched(
            bitmap::transform_source(&record.x_form_src, &rect),
            Self::rect_of_size(
                (record.x_dest, record.y_dest),
                (record.cx_dest, record.cy_dest),
            ),
            &self.context,
        );
        let source = block.source();

        if Self::has_no_pixel(size, &source) {
            info!("EMR_TRANSPARENTBLT is skipped because it has no pixel.");
            return Ok(self);
        }

        let mask = bitmap::transparency_mask(&dib, &record.transparent_color);
        let picture = if let Some(mask) = mask {
            let mask = self.document.define(mask);

            bitmap::masked_picture(dib, &source, &mask)
        } else {
            info!("the transparent color of a bitmap is ignored");

            bitmap::picture(dib, &source, false)
        };

        self.draw_picture(record_number, picture, &block);

        Ok(self)
    }

    // .
    // .
    // Functions to handle Clipping Record
    // .
    // .
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn exclude_clip_rect(
        mut self,
        record_number: usize,
        record: EMR_EXCLUDECLIPRECT,
    ) -> Result<Self, PlayError> {
        let shape = self.clip_rectangle(&record.clip);
        self.combine_clip(shape, RegionMode::RGN_DIFF);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn ext_select_clip_rgn(
        mut self,
        record_number: usize,
        record: EMR_EXTSELECTCLIPRGN,
    ) -> Result<Self, PlayError> {
        if let Some(region) = record.rgn_data.first() {
            self.combine_clip(
                Shape::from_rects(&region.data),
                record.region_mode,
            );
        } else if record.region_mode == RegionMode::RGN_COPY {
            self.clip.reset();
        }

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn intersect_clip_rect(
        mut self,
        record_number: usize,
        record: EMR_INTERSECTCLIPRECT,
    ) -> Result<Self, PlayError> {
        let shape = self.clip_rectangle(&record.clip);
        self.combine_clip(shape, RegionMode::RGN_AND);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn offset_clip_rgn(
        mut self,
        record_number: usize,
        record: EMR_OFFSETCLIPRGN,
    ) -> Result<Self, PlayError> {
        // The offset is a distance, so the translation does not apply.
        let origin = self.context.transform_point_l(&PointL { x: 0, y: 0 });
        let moved = self.context.transform_point_l(&record.offset);

        self.clip.offset(
            (
                moved.x.saturating_sub(origin.x),
                moved.y.saturating_sub(origin.y),
            ),
            &self.window,
            &mut self.document,
        );

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn select_clip_path(
        mut self,
        record_number: usize,
        record: EMR_SELECTCLIPPATH,
    ) -> Result<Self, PlayError> {
        if self.context.graphics_environment.drawing.path_bracket {
            info!("EMR_SELECTCLIPPATH is skipped in a path bracket.");
            return Ok(self);
        }

        let is_incomplete = self.path.is_incomplete();
        let path = self.take_path();

        if is_incomplete {
            info!(?record.region_mode, "the outlines of the path are unknown");

            // The former clip would hide what these outlines add to it.
            if !matches!(
                record.region_mode,
                RegionMode::RGN_AND | RegionMode::RGN_DIFF
            ) {
                self.clip.reset();
            }

            return Ok(self);
        }

        // GDI fails without a path, and the clip stays.
        let Some(path) = path else {
            info!("EMR_SELECTCLIPPATH is skipped because the path is empty.");
            return Ok(self);
        };

        let (data, texts) = path.into_parts();
        let shape = Shape::Path {
            data,
            fill_rule: polygon_fill_rule(
                self.context.graphics_environment.drawing.polyfill_mode,
            ),
            texts,
        };
        self.combine_clip(shape, record.region_mode);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_meta_rgn(
        mut self,
        record_number: usize,
        record: EMR_SETMETARGN,
    ) -> Result<Self, PlayError> {
        self.clip.set_meta_region(&self.window, &mut self.document);

        Ok(self)
    }

    // .
    // .
    // Functions to handle Comment Record
    // .
    // .
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn comment(
        mut self,
        record_number: usize,
        record: EMR_COMMENT,
    ) -> Result<Self, PlayError> {
        // Only EMR_COMMENT_EMFPLUS payloads carry records this player
        // renders; any other comment private data is ignored.
        if !is_emf_plus_comment(&record.private_data) {
            return Ok(self);
        }

        // `play_comment` moves the player by value, so the dispatcher
        // cannot stay borrowed from `self` during the call. Take it out,
        // run it, and restore it onto the returned player; the object
        // assembler must survive across comment records.
        let mut dispatcher = core::mem::take(&mut self.emf_plus_dispatcher);
        let mut player = dispatcher.play_comment(
            self,
            record_number,
            &record.private_data,
        )?;
        player.emf_plus_dispatcher = dispatcher;

        Ok(player)
    }

    // .
    // .
    // Functions to handle Control Record
    // .
    // .
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn eof(
        self,
        record_number: usize,
        record: EMR_EOF,
    ) -> Result<Self, PlayError> {
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn header(
        mut self,
        record_number: usize,
        record: EMR_HEADER,
    ) -> Result<Self, PlayError> {
        self.emf_object_table =
            EmfObjectTable::new(record.emf_header.handles as usize);

        // Picture-frame rectangle in device units. Used for the SVG
        // viewBox so the recorded drawing maps directly to that area.
        // The width of a valid rectangle always fits u32, but not i32.
        let bounds = &record.emf_header.bounds;
        let viewbox_extent = SizeL {
            cx: bounds.right.wrapping_sub(bounds.left) as u32,
            cy: bounds.bottom.wrapping_sub(bounds.top) as u32,
        };
        let viewbox_origin = PointL { x: bounds.left, y: bounds.top };

        let color = if let Some(record_buffer) = record.emf_header_record_buffer
        {
            let pixel_format = match record_buffer {
                EmfHeaderRecordBuffer::EmfMetafileHeader { .. } => None,
                EmfHeaderRecordBuffer::EmfMetafileHeaderExtension1 {
                    emf_pixel_format,
                    ..
                }
                | EmfHeaderRecordBuffer::EmfMetafileHeaderExtension2 {
                    emf_pixel_format,
                    ..
                } => emf_pixel_format,
            };

            PlaybackStateColors { pixel_format, ..Default::default() }
        } else {
            PlaybackStateColors::default()
        };

        self.reference_device = Some(ReferenceDevice {
            pixels: record.emf_header.device,
            millimeters: record.emf_header.millimeters,
        });
        self.window = Window { extent: viewbox_extent, origin: viewbox_origin };
        let extent = self.initial_extent();
        // The window-to-viewport mapping starts as identity (Windows
        // GDI defaults: MM_TEXT, viewport/window origin (0, 0), extent
        // (1, 1)). Seeding viewport/window origin from the bounds
        // top-left would cause subsequent SETWINDOWEXTEX /
        // SETVIEWPORTEXTEX records to translate every drawing by that
        // offset, pushing the output past the viewBox. Use (0, 0) and
        // let SETVIEWPORTORGEX / SETWINDOWORGEX update it explicitly.
        self.context.graphics_environment = GraphicsEnvironment {
            regions: PlaybackStateRegions {
                // clipping: None,
                // meta_clipping: None,
                viewport: Viewport {
                    extent: extent.clone(),
                    origin: PointL { x: 0, y: 0 },
                },
                window: Window { extent, origin: PointL { x: 0, y: 0 } },
            },
            color,
            text: PlaybackStateText::default(),
            drawing: PlaybackStateDrawing::default(),
        };

        Ok(self)
    }

    // .
    // .
    // Functions to handle Drawing Record
    // .
    // .
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn angle_arc(
        mut self,
        record_number: usize,
        record: EMR_ANGLEARC,
    ) -> Result<Self, PlayError> {
        const FULL_TURN: f32 = 360.0;

        let EMR_ANGLEARC { center, radius, start_angle, sweep_angle, .. } =
            record;

        if !start_angle.is_finite() || !sweep_angle.is_finite() {
            info!(
                %start_angle,
                %sweep_angle,
                "EMR_ANGLEARC is skipped because its angles are not finite.",
            );

            return Ok(self);
        }

        // Every turn after the first one covers it again.
        let sweep = if sweep_angle.abs() > FULL_TURN {
            sweep_angle % FULL_TURN + FULL_TURN.copysign(sweep_angle)
        } else {
            sweep_angle
        };
        // These angles run counterclockwise.
        let start = -f64::from(start_angle % FULL_TURN).to_radians();
        let sweep = -f64::from(sweep).to_radians();
        let radius = f64::from(radius);
        let ellipse = Ellipse {
            center: (center.x.into(), center.y.into()),
            radii: (radius, radius),
        };

        self.draw_arc_to(record_number, &ellipse, start, sweep);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn arc(
        mut self,
        record_number: usize,
        record: EMR_ARC,
    ) -> Result<Self, PlayError> {
        let Some((ellipse, start, sweep)) = self
            .arc_between(&record.bx, &record.start, &record.end)
            .filter(|_| !self.is_too_flat_to_draw(&record.bx))
        else {
            info!("EMR_ARC is skipped because it has no extent.");

            return Ok(self);
        };
        let data =
            Data::new().move_to(self.path_position(ellipse.point(start)));
        let figures = self.append_arc(data, &ellipse, start, sweep);

        // The current position is neither used nor updated.
        self.draw_separate_figures(record_number, &figures);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn arc_to(
        mut self,
        record_number: usize,
        record: EMR_ARCTO,
    ) -> Result<Self, PlayError> {
        let Some((ellipse, start, sweep)) =
            self.arc_between(&record.bx, &record.start, &record.end)
        else {
            info!("EMR_ARCTO is skipped because it has no extent.");

            return Ok(self);
        };

        self.draw_arc_to(record_number, &ellipse, start, sweep);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn chord(
        mut self,
        record_number: usize,
        record: EMR_CHORD,
    ) -> Result<Self, PlayError> {
        let Some((ellipse, start, sweep)) = self
            .arc_between(&record.bx, &record.start, &record.end)
            .filter(|_| !self.is_too_flat_to_draw(&record.bx))
        else {
            info!("EMR_CHORD is skipped because it has no extent.");

            return Ok(self);
        };
        let data =
            Data::new().move_to(self.path_position(ellipse.point(start)));
        let outline = self.append_arc(data, &ellipse, start, sweep).close();

        self.draw_closed_figure(record_number, &outline);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn ellipse(
        mut self,
        record_number: usize,
        record: EMR_ELLIPSE,
    ) -> Result<Self, PlayError> {
        // The radii are vectors, so transforming them as points would
        // apply the translation twice. Derive them from the transformed
        // bounding box instead.
        let is_axis_aligned = self.context.xform.is_axis_aligned();
        let bounds = if is_axis_aligned {
            let Area { left, top, right, bottom } =
                self.context.transform_rect(&record.bx);

            RectL { left, top, right, bottom }
        } else {
            // The outline is transformed as a whole.
            record.bx.clone()
        };
        let Some(Ellipse { center: (cx, cy), radii: (rx, ry) }) =
            Ellipse::within(&bounds)
                .filter(|_| !self.is_too_flat_to_draw(&record.bx))
        else {
            info!("EMR_ELLIPSE is skipped because it is flat.");

            return Ok(self);
        };

        let drawing = &self.context.graphics_environment.drawing;

        if drawing.path_bracket {
            let outline =
                self.ellipse_outline(&record.bx, drawing.arc_direction);

            self.extend_path(&outline);

            return Ok(self);
        }

        let ellipse = if is_axis_aligned {
            Node::new("ellipse")
                .set("cx", cx.to_string())
                .set("cy", cy.to_string())
                .set("rx", rx.to_string())
                .set("ry", ry.to_string())
        } else {
            let outline =
                self.ellipse_outline(&record.bx, ArcDirection::AD_CLOCKWISE);

            Node::new("path").set("d", outline.to_string())
        };

        let stroke = self.current_stroke();
        let fill = self.current_fill();
        let fill_rule = polygon_fill_rule(
            self.context.graphics_environment.drawing.polyfill_mode,
        );

        let ellipse = ellipse
            .set("fill", fill.as_str())
            .set("fill-rule", fill_rule.as_str());
        let ellipse = stroke.set_props(&self.context, ellipse);

        self.push_element(record_number, ellipse);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn ext_flood_fill(
        self,
        record_number: usize,
        record: EMR_EXTFLOODFILL,
    ) -> Result<Self, PlayError> {
        info!("EMR_EXTFLOODFILL: not implemented");
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn ext_text_out_a(
        mut self,
        record_number: usize,
        record: EMR_EXTTEXTOUTA,
    ) -> Result<Self, PlayError> {
        self.draw_texts(record_number, record.i_graphics_mode, &[
            record.a_emr_text
        ]);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn ext_text_out_w(
        mut self,
        record_number: usize,
        record: EMR_EXTTEXTOUTW,
    ) -> Result<Self, PlayError> {
        self.draw_texts(record_number, record.i_graphics_mode, &[
            record.w_emr_text
        ]);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn fill_path(
        mut self,
        record_number: usize,
        record: EMR_FILLPATH,
    ) -> Result<Self, PlayError> {
        let Some(path) = self.take_path() else {
            return Ok(self);
        };

        self.fill_outlines(record_number, path);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn fill_rgn(
        mut self,
        record_number: usize,
        record: EMR_FILLRGN,
    ) -> Result<Self, PlayError> {
        if let Some(fill) = self.fill_at(record.ih_brush) {
            self.fill_region(record_number, &record.rgn_data, &fill);
        }

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn frame_rgn(
        mut self,
        record_number: usize,
        record: EMR_FRAMERGN,
    ) -> Result<Self, PlayError> {
        if let Some(fill) = self.fill_at(record.ih_brush) {
            self.frame_region(
                record_number,
                &record.rgn_data,
                (record.width, record.height),
                &fill,
            );
        }

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn gradient_fill(
        self,
        record_number: usize,
        record: EMR_GRADIENTFILL,
    ) -> Result<Self, PlayError> {
        info!("EMR_GRADIENTFILL: not implemented");
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn line_to(
        mut self,
        record_number: usize,
        record: EMR_LINETO,
    ) -> Result<Self, PlayError> {
        let to = self.context.transform_point_l(&record.point);
        let figures = self
            .figure_from_current_position()
            .line_to(format!("{} {}", to.x, to.y));

        // EMR_LINETO updates the current position to the specified
        // point after drawing (MS-EMF 2.3.5.13).
        self.context.graphics_environment.drawing.current_position =
            record.point;
        self.draw_figures(record_number, &figures);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn paint_rgn(
        mut self,
        record_number: usize,
        record: EMR_PAINTRGN,
    ) -> Result<Self, PlayError> {
        let fill = self.current_fill();
        self.fill_region(record_number, &record.rgn_data, &fill);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn pie(
        mut self,
        record_number: usize,
        record: EMR_PIE,
    ) -> Result<Self, PlayError> {
        let Some((ellipse, start, sweep)) = self
            .arc_between(&record.bx, &record.start, &record.end)
            .filter(|_| !self.is_too_flat_to_draw(&record.bx))
        else {
            info!("EMR_PIE is skipped because it has no extent.");

            return Ok(self);
        };
        let data =
            Data::new().move_to(self.path_position(ellipse.point(start)));
        let outline = self
            .append_arc(data, &ellipse, start, sweep)
            .line_to(self.path_position(ellipse.center))
            .close();

        self.draw_closed_figure(record_number, &outline);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn poly_bezier(
        mut self,
        record_number: usize,
        record: EMR_POLYBEZIER,
    ) -> Result<Self, PlayError> {
        if record.count == 0 {
            info!(%record.count, "poly_bezier has no points");
            return Ok(self);
        }

        // MS-EMF 2.3.5.16: aPoints[0] is the starting point of the
        // first Bezier curve. Emit a SVG moveto so the path data
        // begins with M (an SVG path that starts with a curveto is
        // invalid).
        let Some(point) = record.a_points.first() else {
            return Err(PlayError::invalid_record("aPoints[0] is not defined"));
        };
        let point = self.context.transform_point_l(point);
        let mut figures =
            Data::new().move_to(format!("{} {}", point.x, point.y));

        let mut c = vec![];

        for i in 1..record.count {
            let Some(point) = record.a_points.get(i as usize) else {
                return Err(PlayError::invalid_record(format!(
                    "aPoints[{i}] is not defined"
                )));
            };

            let point = self.context.transform_point_l(point);
            c.extend([point.x, point.y]);

            if c.len() % 3 == 0 {
                figures = figures.curve_to(
                    c.iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(" "),
                );

                // reset for next curve.
                c = vec![];
            }
        }

        self.draw_separate_figures(record_number, &figures);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn poly_bezier_16(
        mut self,
        record_number: usize,
        record: EMR_POLYBEZIER16,
    ) -> Result<Self, PlayError> {
        if record.count == 0 {
            info!(%record.count, "poly_bezier has no points");
            return Ok(self);
        }

        // MS-EMF 2.3.5.17: aPoints[0] is the starting point of the
        // first Bezier curve. Emit a SVG moveto so the path data
        // begins with M (an SVG path that starts with a curveto is
        // invalid).
        let Some(point) = record.a_points.first() else {
            return Err(PlayError::invalid_record("aPoints[0] is not defined"));
        };
        let point = self.context.transform_point_s(point);
        let mut figures =
            Data::new().move_to(format!("{} {}", point.x, point.y));

        let mut c = vec![];

        for i in 1..record.count {
            let Some(point) = record.a_points.get(i as usize) else {
                return Err(PlayError::invalid_record(format!(
                    "aPoints[{i}] is not defined"
                )));
            };

            let point = self.context.transform_point_s(point);
            c.extend([point.x, point.y]);

            if c.len() % 3 == 0 {
                figures = figures.curve_to(
                    c.iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(" "),
                );
                c = vec![];
            }
        }

        self.draw_separate_figures(record_number, &figures);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn poly_bezier_to(
        mut self,
        record_number: usize,
        record: EMR_POLYBEZIERTO,
    ) -> Result<Self, PlayError> {
        if record.count == 0 {
            info!(%record.count, "poly_bezier has no points");
            return Ok(self);
        }

        // MS-EMF 2.3.5.18: the curve starts from the current position.
        let mut figures = self.figure_from_current_position();

        let mut c = vec![];

        for i in 0..record.count {
            let Some(point) = record.a_points.get(i as usize) else {
                return Err(PlayError::invalid_record(format!(
                    "aPoints[{i}] is not defined"
                )));
            };

            self.context.graphics_environment.drawing.current_position =
                point.clone();

            let point = self.context.transform_point_l(point);
            c.extend([point.x, point.y]);

            if c.len() % 3 == 0 {
                figures = figures.curve_to(
                    c.iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(" "),
                );
                c = vec![];
            }
        }

        self.draw_figures(record_number, &figures);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn poly_bezier_to_16(
        mut self,
        record_number: usize,
        record: EMR_POLYBEZIERTO16,
    ) -> Result<Self, PlayError> {
        if record.count == 0 {
            info!(%record.count, "poly_bezier has no points");
            return Ok(self);
        }

        // MS-EMF 2.3.5.19: the curve starts from the current position.
        let mut figures = self.figure_from_current_position();

        let mut c = vec![];

        for i in 0..record.count {
            let Some(point) = record.a_points.get(i as usize) else {
                return Err(PlayError::invalid_record(format!(
                    "aPoints[{i}] is not defined"
                )));
            };

            self.context.graphics_environment.drawing.current_position =
                point_s_to_point_l(point);

            let point = self.context.transform_point_s(point);
            c.extend([point.x, point.y]);

            if c.len() % 3 == 0 {
                figures = figures.curve_to(
                    c.iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(" "),
                );
                c = vec![];
            }
        }

        self.draw_figures(record_number, &figures);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn poly_draw(
        mut self,
        record_number: usize,
        record: EMR_POLYDRAW,
    ) -> Result<Self, PlayError> {
        let points = record
            .a_points
            .into_iter()
            .map(|point| {
                let transformed = self.context.transform_point_l(&point);

                (point, transformed)
            })
            .collect::<Vec<_>>();

        self.draw_typed_points(record_number, &points, &record.ab_types);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn poly_draw_16(
        mut self,
        record_number: usize,
        record: EMR_POLYDRAW16,
    ) -> Result<Self, PlayError> {
        let points = record
            .a_points
            .iter()
            .map(|point| {
                (
                    point_s_to_point_l(point),
                    self.context.transform_point_s(point),
                )
            })
            .collect::<Vec<_>>();

        self.draw_typed_points(record_number, &points, &record.ab_types);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn poly_polygon(
        mut self,
        record_number: usize,
        record: EMR_POLYPOLYGON,
    ) -> Result<Self, PlayError> {
        let corners = record
            .a_points
            .iter()
            .map(|point| self.context.transform_point_l(point))
            .collect();
        let polygons = Self::split_polygons(
            record.number_of_polygons,
            &record.polygon_point_count,
            corners,
        )?;

        self.draw_polygons(record_number, &polygons);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn poly_polygon_16(
        mut self,
        record_number: usize,
        record: EMR_POLYPOLYGON16,
    ) -> Result<Self, PlayError> {
        if record.number_of_polygons == 0 || record.count == 0 {
            info!(%record.number_of_polygons, %record.count, "polygon has no points");
            return Ok(self);
        }

        let corners = record
            .a_points
            .iter()
            .map(|point| self.context.transform_point_s(point))
            .collect();
        let polygons = Self::split_polygons(
            record.number_of_polygons,
            &record.polygon_point_count,
            corners,
        )?;

        self.draw_polygons(record_number, &polygons);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn poly_polyline(
        mut self,
        record_number: usize,
        record: EMR_POLYPOLYLINE,
    ) -> Result<Self, PlayError> {
        if record.count == 0 {
            info!(%record.count, "poly_polyline has no points");
            return Ok(self);
        }

        let mut point_index: usize = 0;

        for polyline_i in 0..record.number_of_polylines {
            let point_count = record
                .a_polyline_point_count
                .get(polyline_i as usize)
                .copied()
                .unwrap_or(0);

            if point_count < Self::MIN_POLYLINE_POINTS {
                point_index += point_count as usize;
                continue;
            }

            let mut figures = Data::new();

            let Some(first_point) = record.a_points.get(point_index) else {
                return Err(PlayError::invalid_record(format!(
                    "aPoints[{point_index}] is not defined"
                )));
            };

            let first_point = self.context.transform_point_l(first_point);
            figures =
                figures.move_to(format!("{} {}", first_point.x, first_point.y));

            for j in 1..point_count {
                let idx = point_index + j as usize;
                let Some(point) = record.a_points.get(idx) else {
                    return Err(PlayError::invalid_record(format!(
                        "aPoints[{idx}] is not defined"
                    )));
                };

                let point = self.context.transform_point_l(point);
                figures = figures.line_to(format!("{} {}", point.x, point.y));
            }

            point_index += point_count as usize;
            self.draw_separate_figures(record_number, &figures);
        }

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn poly_polyline_16(
        mut self,
        record_number: usize,
        record: EMR_POLYPOLYLINE16,
    ) -> Result<Self, PlayError> {
        if record.count == 0 {
            info!(%record.count, "poly_polyline has no points");
            return Ok(self);
        }

        let mut point_index: usize = 0;

        for polyline_i in 0..record.number_of_polylines {
            let point_count = record
                .polyline_point_count
                .get(polyline_i as usize)
                .copied()
                .unwrap_or(0);

            if point_count < Self::MIN_POLYLINE_POINTS {
                point_index += point_count as usize;
                continue;
            }

            let mut figures = Data::new();

            let Some(first_point) = record.a_points.get(point_index) else {
                return Err(PlayError::invalid_record(format!(
                    "aPoints[{point_index}] is not defined"
                )));
            };

            let first_point = self.context.transform_point_s(first_point);
            figures =
                figures.move_to(format!("{} {}", first_point.x, first_point.y));

            for j in 1..point_count {
                let idx = point_index + j as usize;
                let Some(point) = record.a_points.get(idx) else {
                    return Err(PlayError::invalid_record(format!(
                        "aPoints[{idx}] is not defined"
                    )));
                };

                let point = self.context.transform_point_s(point);
                figures = figures.line_to(format!("{} {}", point.x, point.y));
            }

            point_index += point_count as usize;
            self.draw_separate_figures(record_number, &figures);
        }

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn poly_text_out_a(
        mut self,
        record_number: usize,
        record: EMR_POLYTEXTOUTA,
    ) -> Result<Self, PlayError> {
        self.draw_texts(
            record_number,
            record.i_graphics_mode,
            &record.a_emr_text,
        );

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn poly_text_out_w(
        mut self,
        record_number: usize,
        record: EMR_POLYTEXTOUTW,
    ) -> Result<Self, PlayError> {
        self.draw_texts(
            record_number,
            record.i_graphics_mode,
            &record.w_emr_text,
        );

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn polygon(
        mut self,
        record_number: usize,
        record: EMR_POLYGON,
    ) -> Result<Self, PlayError> {
        if record.count == 0 {
            info!(%record.count, "polygon has no points");
            return Ok(self);
        }

        let mut corners = vec![];

        for i in 0..record.count {
            let Some(point) = record.a_points.get(i as usize) else {
                return Err(PlayError::invalid_record(format!(
                    "aPoints[{i}] is not defined"
                )));
            };

            let point = self.context.transform_point_l(point);
            corners.push(point);
        }

        self.draw_polygons(record_number, &[corners]);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn polygon_16(
        mut self,
        record_number: usize,
        record: EMR_POLYGON16,
    ) -> Result<Self, PlayError> {
        if record.count == 0 {
            info!(%record.count, "polygon has no points");
            return Ok(self);
        }

        let mut corners = vec![];

        for i in 0..record.count {
            let Some(point) = record.a_points.get(i as usize) else {
                return Err(PlayError::invalid_record(format!(
                    "aPoints[{i}] is not defined"
                )));
            };

            let point = self.context.transform_point_s(point);
            corners.push(point);
        }

        self.draw_polygons(record_number, &[corners]);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn polyline(
        mut self,
        record_number: usize,
        record: EMR_POLYLINE,
    ) -> Result<Self, PlayError> {
        if record.count == 0 {
            info!(%record.count, "polyline has no points");
            return Ok(self);
        }

        let Some(point) = record.a_points.first() else {
            return Err(PlayError::invalid_record("aPoints[0] is not defined"));
        };

        let point = self.context.transform_point_l(point);
        let mut figures =
            Data::new().move_to(format!("{} {}", point.x, point.y));

        for i in 1..record.count {
            let Some(point) = record.a_points.get(i as usize) else {
                return Err(PlayError::invalid_record(format!(
                    "aPoints[{i}] is not defined"
                )));
            };

            let point = self.context.transform_point_l(point);
            figures = figures.line_to(format!("{} {}", point.x, point.y));
        }

        self.draw_separate_figures(record_number, &figures);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn polyline_16(
        mut self,
        record_number: usize,
        record: EMR_POLYLINE16,
    ) -> Result<Self, PlayError> {
        if record.count == 0 {
            info!(%record.count, "polyline has no points");
            return Ok(self);
        }

        let mut figures = Data::new();

        figures = {
            let Some(point) = record.a_points.first() else {
                return Err(PlayError::invalid_record(
                    "aPoints[0] is not defined",
                ));
            };

            let point = self.context.transform_point_s(point);

            figures.move_to(format!("{} {}", point.x, point.y))
        };

        for i in 1..record.count {
            let Some(point) = record.a_points.get(i as usize) else {
                return Err(PlayError::invalid_record(format!(
                    "aPoints[{i}] is not defined"
                )));
            };

            let point = self.context.transform_point_s(point);
            figures = figures.line_to(format!("{} {}", point.x, point.y));
        }

        self.draw_separate_figures(record_number, &figures);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn polyline_to(
        mut self,
        record_number: usize,
        record: EMR_POLYLINETO,
    ) -> Result<Self, PlayError> {
        if record.count == 0 {
            info!(%record.count, "polyline has no points");
            return Ok(self);
        }

        let mut figures = self.figure_from_current_position();

        for i in 0..record.count {
            let Some(point) = record.a_points.get(i as usize) else {
                return Err(PlayError::invalid_record(format!(
                    "aPoints[{i}] is not defined"
                )));
            };

            self.context.graphics_environment.drawing.current_position =
                point.clone();

            let point = self.context.transform_point_l(point);
            figures = figures.line_to(format!("{} {}", point.x, point.y));
        }

        self.draw_figures(record_number, &figures);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn polyline_to_16(
        mut self,
        record_number: usize,
        record: EMR_POLYLINETO16,
    ) -> Result<Self, PlayError> {
        if record.count == 0 {
            info!(%record.count, "polyline has no points");
            return Ok(self);
        }

        let mut figures = self.figure_from_current_position();

        for i in 0..record.count {
            let Some(point) = record.a_points.get(i as usize) else {
                return Err(PlayError::invalid_record(format!(
                    "aPoints[{i}] is not defined"
                )));
            };

            self.context.graphics_environment.drawing.current_position =
                point_s_to_point_l(point);

            let point = self.context.transform_point_s(point);
            figures = figures.line_to(format!("{} {}", point.x, point.y));
        }

        self.draw_figures(record_number, &figures);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn rectangle(
        mut self,
        record_number: usize,
        record: EMR_RECTANGLE,
    ) -> Result<Self, PlayError> {
        if self.context.graphics_environment.drawing.path_bracket {
            let outline = self.rectangle_outline(&record.bx);

            self.extend_path(&outline);

            return Ok(self);
        }

        let stroke = self.current_stroke();
        let fill = self.current_fill();
        let fill_rule = polygon_fill_rule(
            self.context.graphics_environment.drawing.polyfill_mode,
        );

        let rect = self
            .rectangle_node(&record.bx)
            .set("fill", fill.as_str())
            .set("fill-rule", fill_rule.as_str());
        let rect = stroke.set_props(&self.context, rect);

        self.push_element(record_number, rect);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn round_rect(
        mut self,
        record_number: usize,
        record: EMR_ROUNDRECT,
    ) -> Result<Self, PlayError> {
        if self.is_too_flat_to_draw(&record.bx) {
            info!("EMR_ROUNDRECT is skipped because it is flat.");

            return Ok(self);
        }

        let outline = self.round_rectangle_outline(&record.bx, &record.corner);

        self.draw_closed_figure(record_number, &outline);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_pixel_v(
        mut self,
        record_number: usize,
        record: EMR_SETPIXELV,
    ) -> Result<Self, PlayError> {
        // A pixel is one unit of the device, whatever the transform.
        let PointL { x, y } = self.context.transform_point_l(&record.pixel);
        let pixel = Node::new("rect")
            .set("x", x)
            .set("y", y)
            .set("width", 1)
            .set("height", 1)
            .set("fill", color_from_color_ref(&record.color));

        self.push_element(record_number, pixel);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn small_text_out(
        mut self,
        record_number: usize,
        record: EMR_SMALLTEXTOUT,
    ) -> Result<Self, PlayError> {
        self.draw_text(record_number, record.i_graphics_mode, &TextLine {
            string: &record.text_string,
            places: &[],
            reference: &PointL { x: record.x, y: record.y },
            rectangle: record.bounds.as_ref(),
            options: record.fu_options,
        });

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn stroke_and_fill_path(
        mut self,
        record_number: usize,
        record: EMR_STROKEANDFILLPATH,
    ) -> Result<Self, PlayError> {
        let Some(path) = self.take_path() else {
            return Ok(self);
        };

        let path = path.close_open_figures();

        // Each string is an element of its own. Its fill must not cover the
        // outlines of the other parts of the path.
        if path.has_texts() {
            self.fill_outlines(record_number, path.clone());

            for node in path.into_nodes() {
                self.stroke_shape(record_number, node);
            }
        } else {
            for node in path.into_nodes() {
                self.draw_shape(record_number, node);
            }
        }

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn stroke_path(
        mut self,
        record_number: usize,
        record: EMR_STROKEPATH,
    ) -> Result<Self, PlayError> {
        let Some(path) = self.take_path() else {
            return Ok(self);
        };

        for node in path.into_nodes() {
            self.stroke_shape(record_number, node);
        }

        Ok(self)
    }

    // .
    // .
    // Functions to handle Escape Record
    // .
    // .
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn draw_escape(
        self,
        record_number: usize,
        record: EMR_DRAWESCAPE,
    ) -> Result<Self, PlayError> {
        info!("EMR_DRAWESCAPE: not implemented");
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn ext_escape(
        self,
        record_number: usize,
        record: EMR_EXTESCAPE,
    ) -> Result<Self, PlayError> {
        info!("EMR_EXTESCAPE: not implemented");
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn named_escape(
        self,
        record_number: usize,
        record: EMR_NAMEDESCAPE,
    ) -> Result<Self, PlayError> {
        info!("EMR_NAMEDESCAPE: not implemented");
        Ok(self)
    }

    // .
    // .
    // Functions to handle Object Creation Record
    // .
    // .
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn create_brush_indirect(
        mut self,
        record_number: usize,
        record: EMR_CREATEBRUSHINDIRECT,
    ) -> Result<Self, PlayError> {
        self.emf_object_table.set(
            record.ih_brush as usize,
            GraphicsObject::Brush(Brush::LogBrushEx(record.log_brush)),
        );

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn create_color_space(
        mut self,
        record_number: usize,
        record: EMR_CREATECOLORSPACE,
    ) -> Result<Self, PlayError> {
        info!("EMR_CREATECOLORSPACE: not implemented");
        // It still takes the place of the object with its index.
        self.emf_object_table.delete(record.ih_cs as usize);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn create_color_space_w(
        mut self,
        record_number: usize,
        record: EMR_CREATECOLORSPACEW,
    ) -> Result<Self, PlayError> {
        info!("EMR_CREATECOLORSPACEW: not implemented");
        // It still takes the place of the object with its index.
        self.emf_object_table.delete(record.ih_cs as usize);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn create_dib_pattern_brush_pt(
        mut self,
        record_number: usize,
        record: EMR_CREATEDIBPATTERNBRUSHPT,
    ) -> Result<Self, PlayError> {
        // Without colors of its own, a bitmap of two colors is a monochrome
        // one.
        let is_monochrome = record.usage == DIBColors::DIB_PAL_INDICES;
        self.create_pattern_brush(
            record.ih_brush,
            record.into(),
            is_monochrome,
        );

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn create_mono_brush(
        mut self,
        record_number: usize,
        record: EMR_CREATEMONOBRUSH,
    ) -> Result<Self, PlayError> {
        self.create_pattern_brush(record.ih_brush, record.into(), true);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn create_palette(
        mut self,
        record_number: usize,
        record: EMR_CREATEPALETTE,
    ) -> Result<Self, PlayError> {
        info!("EMR_CREATEPALETTE: not implemented");
        // It still takes the place of the object with its index.
        self.emf_object_table.delete(record.ih_pal as usize);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn create_pen(
        mut self,
        record_number: usize,
        record: EMR_CREATEPEN,
    ) -> Result<Self, PlayError> {
        self.emf_object_table.set(
            record.ih_pen as usize,
            GraphicsObject::LogPenEx(Arc::new(record.log_pen.into())),
        );

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn ext_create_font_indirect_w(
        mut self,
        record_number: usize,
        record: EMR_EXTCREATEFONTINDIRECTW,
    ) -> Result<Self, PlayError> {
        let font = match record.elw {
            crate::parser::ELW::LogFontExDv(v) => {
                let Some(font) = v.into_iter().next() else {
                    return Err(PlayError::invalid_record(
                        "EMR_EXTCREATEFONTINDIRECTW holds no font.",
                    ));
                };

                font.log_font_ex.log_font
            }
            crate::parser::ELW::LogFontPanose(v) => v.log_font,
        };

        self.emf_object_table.set(
            record.ih_fonts as usize,
            GraphicsObject::LogFont(Arc::new(font)),
        );

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn ext_create_pen(
        mut self,
        record_number: usize,
        record: EMR_EXTCREATEPEN,
    ) -> Result<Self, PlayError> {
        self.emf_object_table.set(
            record.ih_pen as usize,
            GraphicsObject::LogPenEx(Arc::new(record.elp)),
        );

        Ok(self)
    }

    // .
    // .
    // Functions to handle Object Manipulation Record
    // .
    // .
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn color_correct_palette(
        self,
        record_number: usize,
        record: EMR_COLORCORRECTPALETTE,
    ) -> Result<Self, PlayError> {
        info!("EMR_COLORCORRECTPALETTE: not implemented");
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn delete_color_space(
        self,
        record_number: usize,
        record: EMR_DELETECOLORSPACE,
    ) -> Result<Self, PlayError> {
        info!("EMR_DELETECOLORSPACE: not implemented");
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn delete_object(
        mut self,
        record_number: usize,
        record: EMR_DELETEOBJECT,
    ) -> Result<Self, PlayError> {
        self.emf_object_table.delete(record.in_object as usize);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn resize_palette(
        self,
        record_number: usize,
        record: EMR_RESIZEPALETTE,
    ) -> Result<Self, PlayError> {
        info!("EMR_RESIZEPALETTE: not implemented");
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn select_object(
        mut self,
        record_number: usize,
        record: EMR_SELECTOBJECT,
    ) -> Result<Self, PlayError> {
        match self.graphics_object(record.in_object) {
            Some(GraphicsObject::Brush(v)) => {
                self.selected_emf_object.brush = v;
            }
            // GraphicsObject::LogColorSpace(v) => {
            //     self.selected_emf_object.color_space = v.into();
            // }
            // GraphicsObject::LogColorSpaceW(v) => {
            //     self.selected_emf_object.color_space_w = v.into();
            // }
            Some(GraphicsObject::LogFont(v)) => {
                self.selected_emf_object.font = v;
            }
            Some(GraphicsObject::LogPalette(v)) => {
                self.selected_emf_object.palette = v.into();
            }
            Some(GraphicsObject::LogPenEx(v)) => {
                self.selected_emf_object.pen = v;
            }
            // GDI leaves the selected objects as they are then.
            emf_object => {
                info!(
                    in_object = %record.in_object,
                    ?emf_object,
                    "EMR_SELECTOBJECT is skipped because there is no object \
                     to select.",
                );
            }
        }

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn select_palette(
        self,
        record_number: usize,
        record: EMR_SELECTPALETTE,
    ) -> Result<Self, PlayError> {
        info!("EMR_SELECTPALETTE: not implemented");
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_color_space(
        self,
        record_number: usize,
        record: EMR_SETCOLORSPACE,
    ) -> Result<Self, PlayError> {
        info!("EMR_SETCOLORSPACE: not implemented");
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_palette_entries(
        self,
        record_number: usize,
        record: EMR_SETPALETTEENTRIES,
    ) -> Result<Self, PlayError> {
        info!("EMR_SETPALETTEENTRIES: not implemented");
        Ok(self)
    }

    // .
    // .
    // Functions to handle OpenGL Record
    // .
    // .
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn gls_bounded_record(
        self,
        record_number: usize,
        record: EMR_GLSBOUNDEDRECORD,
    ) -> Result<Self, PlayError> {
        info!("EMR_GLSBOUNDEDRECORD: not implemented");
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn gls_record(
        self,
        record_number: usize,
        record: EMR_GLSRECORD,
    ) -> Result<Self, PlayError> {
        info!("EMR_GLSRECORD: not implemented");
        Ok(self)
    }

    // .
    // .
    // Functions to handle Path Bracket Record
    // .
    // .
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn abort_path(
        mut self,
        record_number: usize,
        record: EMR_ABORTPATH,
    ) -> Result<Self, PlayError> {
        self.path = Path::default();
        self.context.graphics_environment.drawing.path_bracket = false;

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn begin_path(
        mut self,
        record_number: usize,
        record: EMR_BEGINPATH,
    ) -> Result<Self, PlayError> {
        // A path that has not been ended is discarded like any other one.
        self.context.graphics_environment.drawing.path_bracket = true;
        self.path = Path::default();
        self.move_path();

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn close_figure(
        mut self,
        record_number: usize,
        record: EMR_CLOSEFIGURE,
    ) -> Result<Self, PlayError> {
        // MS-EMF 2.3.10.3: CLOSEFIGURE only closes the current subpath
        // and does not end the path bracket; the bracket continues
        // until EndPath or AbortPath. Subsequent MoveToEx/LineTo
        // records must keep accumulating into the same path.
        if !self.context.graphics_environment.drawing.path_bracket {
            info!("EMR_CLOSEFIGURE is skipped outside of a path bracket.");
            return Ok(self);
        }

        self.path.close_figure();

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn end_path(
        mut self,
        record_number: usize,
        record: EMR_ENDPATH,
    ) -> Result<Self, PlayError> {
        self.context.graphics_environment.drawing.path_bracket = false;
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn flatten_path(
        self,
        record_number: usize,
        record: EMR_FLATTENPATH,
    ) -> Result<Self, PlayError> {
        // MS-EMF 2.3.10: flattening turns the curves of the path into
        // lines and draws nothing. SVG renders curves natively, so the
        // path is left as it is for the record that strokes or fills it.
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn widen_path(
        self,
        record_number: usize,
        record: EMR_WIDENPATH,
    ) -> Result<Self, PlayError> {
        info!("EMR_WIDENPATH: not implemented");
        Ok(self)
    }

    // .
    // .
    // Functions to handle State Record
    // .
    // .
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn color_match_to_target_w(
        self,
        record_number: usize,
        record: EMR_COLORMATCHTOTARGETW,
    ) -> Result<Self, PlayError> {
        info!("EMR_COLORMATCHTOTARGETW: not implemented");
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn force_ufi_mapping(
        mut self,
        record_number: usize,
        record: EMR_FORCEUFIMAPPING,
    ) -> Result<Self, PlayError> {
        self.context.graphics_environment.text.force_ufi_mapping =
            record.ufi.into();

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn invert_rgn(
        mut self,
        record_number: usize,
        record: EMR_INVERTRGN,
    ) -> Result<Self, PlayError> {
        let Some(outline) = self.region_outline(&record.rgn_data) else {
            return Ok(self);
        };
        let region = Node::new("path").set("d", outline.to_string());

        self.lay_paper(region.clone());
        // The difference to white is the inverted color.
        self.push_blended_element(
            record_number,
            region.set("fill", "#FFFFFF").set("stroke", "none"),
            "difference",
        );

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn move_to_ex(
        mut self,
        record_number: usize,
        record: EMR_MOVETOEX,
    ) -> Result<Self, PlayError> {
        self.move_to(record.offset);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn pixel_format(
        mut self,
        record_number: usize,
        record: EMR_PIXELFORMAT,
    ) -> Result<Self, PlayError> {
        self.context.graphics_environment.color.pixel_format =
            record.pfd.into();

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn realize_palette(
        self,
        record_number: usize,
        record: EMR_REALIZEPALETTE,
    ) -> Result<Self, PlayError> {
        info!("EMR_REALIZEPALETTE: not implemented");
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn restore_dc(
        mut self,
        record_number: usize,
        record: EMR_RESTOREDC,
    ) -> Result<Self, PlayError> {
        // The parser rejects the values that are not negative.
        let count = record.saved_dc.unsigned_abs() as usize;
        let Some(index) = self.context_stack.len().checked_sub(count) else {
            // GDI restores nothing then.
            info!(
                saved_dc = %record.saved_dc,
                "EMR_RESTOREDC is skipped because no such context is saved.",
            );
            return Ok(self);
        };

        // Restoring a context discards the ones that were saved after it.
        if let Some(saved) = self.context_stack.drain(index..).next() {
            self.clip = saved.clip;
            self.context = saved.context;
            self.path = saved.path;
            self.selected_emf_object = saved.selected_emf_object;
        }

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn save_dc(
        mut self,
        record_number: usize,
        record: EMR_SAVEDC,
    ) -> Result<Self, PlayError> {
        if self.context_stack.len() >= Self::MAX_SAVED_CONTEXTS {
            return Err(PlayError::invalid_record(format!(
                "more than {} device contexts are saved",
                Self::MAX_SAVED_CONTEXTS,
            )));
        }

        let copied_bytes =
            self.saved_path_bytes.saturating_add(self.path.len());
        let path = if copied_bytes <= Self::MAX_SAVED_PATH_BYTES {
            self.saved_path_bytes = copied_bytes;
            self.path.clone()
        } else {
            info!("EMR_SAVEDC leaves out the path because of its size.");
            self.path.without_content()
        };

        self.context_stack.push(SavedContext {
            clip: self.clip.clone(),
            context: self.context.clone(),
            path,
            selected_emf_object: self.selected_emf_object.clone(),
        });

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn scale_viewport_ext_ex(
        mut self,
        record_number: usize,
        record: EMR_SCALEVIEWPORTEXTEX,
    ) -> Result<Self, PlayError> {
        if self.has_variable_extents() {
            let extent =
                &mut self.context.graphics_environment.regions.viewport.extent;

            *extent = Self::scale_extent(
                extent,
                (record.x_num, record.x_denom),
                (record.y_num, record.y_denom),
            );

            self.context.apply_transformation();
        }

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn scale_window_ext_ex(
        mut self,
        record_number: usize,
        record: EMR_SCALEWINDOWEXTEX,
    ) -> Result<Self, PlayError> {
        if self.has_variable_extents() {
            let extent =
                &mut self.context.graphics_environment.regions.window.extent;

            *extent = Self::scale_extent(
                extent,
                (record.x_num, record.x_denom),
                (record.y_num, record.y_denom),
            );

            self.context.apply_transformation();
        }

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_arc_direction(
        mut self,
        record_number: usize,
        record: EMR_SETARCDIRECTION,
    ) -> Result<Self, PlayError> {
        self.context.graphics_environment.drawing.arc_direction =
            record.arc_direction;

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_bk_color(
        mut self,
        record_number: usize,
        record: EMR_SETBKCOLOR,
    ) -> Result<Self, PlayError> {
        self.context.graphics_environment.drawing.background_color =
            record.color;

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_bk_mode(
        mut self,
        record_number: usize,
        record: EMR_SETBKMODE,
    ) -> Result<Self, PlayError> {
        self.context.graphics_environment.drawing.background_mode =
            record.background_mode;

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_brush_org_ex(
        mut self,
        record_number: usize,
        record: EMR_SETBRUSHORGEX,
    ) -> Result<Self, PlayError> {
        self.context.graphics_environment.drawing.brush_origin = record.origin;
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_color_adjustment(
        mut self,
        record_number: usize,
        record: EMR_SETCOLORADJUSTMENT,
    ) -> Result<Self, PlayError> {
        self.context.graphics_environment.color.color_adjustment =
            record.color_adjustment;

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_icm_mode(
        mut self,
        record_number: usize,
        record: EMR_SETICMMODE,
    ) -> Result<Self, PlayError> {
        self.context.graphics_environment.color.icm_mode = record.icm_mode;
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_icm_profile_a(
        self,
        record_number: usize,
        record: EMR_SETICMPROFILEA,
    ) -> Result<Self, PlayError> {
        info!("EMR_SETICMPROFILEA: not implemented");
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_icm_profile_w(
        self,
        record_number: usize,
        record: EMR_SETICMPROFILEW,
    ) -> Result<Self, PlayError> {
        info!("EMR_SETICMPROFILEW: not implemented");
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_layout(
        mut self,
        record_number: usize,
        record: EMR_SETLAYOUT,
    ) -> Result<Self, PlayError> {
        self.context.graphics_environment.drawing.layout_mode =
            record.layout_mode;

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_linked_ufis(
        self,
        record_number: usize,
        record: EMR_SETLINKEDUFIS,
    ) -> Result<Self, PlayError> {
        info!("EMR_SETLINKEDUFIS: not implemented");
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_map_mode(
        mut self,
        record_number: usize,
        record: EMR_SETMAPMODE,
    ) -> Result<Self, PlayError> {
        self.context.graphics_environment.drawing.mapping_mode =
            record.map_mode;

        // MM_TEXT maps a unit to a pixel, whatever extents a previous mode
        // has left behind.
        if record.map_mode == MapMode::MM_TEXT {
            let extent = self.initial_extent();
            let regions = &mut self.context.graphics_environment.regions;

            regions.viewport.extent = extent.clone();
            regions.window.extent = extent;
            self.context.apply_transformation();
        } else if let Some((window, viewport)) = self
            .reference_device
            .as_ref()
            .and_then(|device| device.fixed_extents(record.map_mode))
        {
            let regions = &mut self.context.graphics_environment.regions;

            regions.viewport.extent = viewport;
            regions.window.extent = window;
            self.context.apply_transformation();
        }

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_mapper_flags(
        mut self,
        record_number: usize,
        record: EMR_SETMAPPERFLAGS,
    ) -> Result<Self, PlayError> {
        self.context.graphics_environment.text.font_mapper_flags = record.flags;
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_miter_limit(
        mut self,
        record_number: usize,
        record: EMR_SETMITERLIMIT,
    ) -> Result<Self, PlayError> {
        // GDI rejects a limit below one, and keeps the former one. An SVG
        // must not have such a limit either.
        if record.miter_limit > 0 {
            self.context.graphics_environment.drawing.miter_limit =
                record.miter_limit;
        }

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_polyfill_mode(
        mut self,
        record_number: usize,
        record: EMR_SETPOLYFILLMODE,
    ) -> Result<Self, PlayError> {
        self.context.graphics_environment.drawing.polyfill_mode =
            record.polygon_fill_mode;

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_rop2(
        mut self,
        record_number: usize,
        record: EMR_SETROP2,
    ) -> Result<Self, PlayError> {
        self.context.graphics_environment.drawing.rop2 = record.rop2_mode;

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_stretch_blt_mode(
        mut self,
        record_number: usize,
        record: EMR_SETSTRETCHBLTMODE,
    ) -> Result<Self, PlayError> {
        self.context.graphics_environment.drawing.stretch_blt_mode =
            record.stretch_mode;

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_text_align(
        mut self,
        record_number: usize,
        record: EMR_SETTEXTALIGN,
    ) -> Result<Self, PlayError> {
        self.context.graphics_environment.text.text_alignment =
            record.text_alignment_mode;

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_text_color(
        mut self,
        record_number: usize,
        record: EMR_SETTEXTCOLOR,
    ) -> Result<Self, PlayError> {
        self.context.graphics_environment.drawing.text_color = record.color;
        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_text_justification(
        mut self,
        record_number: usize,
        record: EMR_SETTEXTJUSTIFICATION,
    ) -> Result<Self, PlayError> {
        self.context.graphics_environment.text.text_justification =
            (record.n_break_extra, record.n_break_count);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_viewport_ext_ex(
        mut self,
        record_number: usize,
        record: EMR_SETVIEWPORTEXTEX,
    ) -> Result<Self, PlayError> {
        // MS-EMF 2.3.11.28: The viewport extent is only updated when
        // the mapping mode is MM_ISOTROPIC or MM_ANISOTROPIC. In every
        // other mapping mode the extent is fixed and this record is
        // ignored.
        if self.has_variable_extents() {
            self.context.graphics_environment.regions.viewport.extent =
                record.extent;

            self.context.apply_transformation();
        }

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_viewport_org_ex(
        mut self,
        record_number: usize,
        record: EMR_SETVIEWPORTORGEX,
    ) -> Result<Self, PlayError> {
        // The viewport origin always feeds into the transformation,
        // regardless of mapping mode. MS-EMF 2.3.11.29 places no
        // mapping-mode restriction on this record.
        self.context.graphics_environment.regions.viewport.origin =
            record.origin;
        self.context.apply_transformation();

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_window_ext_ex(
        mut self,
        record_number: usize,
        record: EMR_SETWINDOWEXTEX,
    ) -> Result<Self, PlayError> {
        // MS-EMF 2.3.11.30: The window extent is only updated when the
        // mapping mode is MM_ISOTROPIC or MM_ANISOTROPIC. In every
        // other mapping mode the extent is fixed and this record is
        // ignored.
        if self.has_variable_extents() {
            self.context.graphics_environment.regions.window.extent =
                record.extent;

            self.context.apply_transformation();
        }

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_window_org_ex(
        mut self,
        record_number: usize,
        record: EMR_SETWINDOWORGEX,
    ) -> Result<Self, PlayError> {
        // The window origin always feeds into the transformation,
        // regardless of mapping mode. MS-EMF 2.3.11.31 places no
        // mapping-mode restriction on this record.
        self.context.graphics_environment.regions.window.origin = record.origin;
        self.context.apply_transformation();

        Ok(self)
    }

    // .
    // .
    // Functions to handle Transform Record
    // .
    // .
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn modify_world_transform(
        mut self,
        record_number: usize,
        record: EMR_MODIFYWORLDTRANSFORM,
    ) -> Result<Self, PlayError> {
        let world = &self.context.world_transform;

        self.context.world_transform = match record.modify_world_transform_mode
        {
            ModifyWorldTransformMode::MWT_IDENTITY => XForm::default(),
            ModifyWorldTransformMode::MWT_LEFTMULTIPLY => {
                record.x_form.then(world)
            }
            ModifyWorldTransformMode::MWT_RIGHTMULTIPLY => {
                world.then(&record.x_form)
            }
            ModifyWorldTransformMode::MWT_SET => record.x_form,
        };
        self.context.apply_transformation();

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn set_world_transform(
        mut self,
        record_number: usize,
        record: EMR_SETWORLDTRANSFORM,
    ) -> Result<Self, PlayError> {
        self.context.world_transform = record.x_form;
        self.context.apply_transformation();

        Ok(self)
    }
}

impl EmfPlusPlayer for SVGPlayer {
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn emf_plus_header(
        mut self,
        record_number: usize,
        record: EmfPlusHeader,
    ) -> Result<Self, PlayError> {
        // The header has to follow the one of the EMF file. A later one
        // belongs to a metafile that was played into this one.
        self.emf_plus.set_header(record.dual, record_number == 1);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self, object),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn emf_plus_object(
        mut self,
        record_number: usize,
        object_id: u8,
        object: EmfPlusObjectData,
    ) -> Result<Self, PlayError> {
        self.emf_plus.store_object(object_id, object);

        Ok(self)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip(self),
        err(level = tracing::Level::ERROR, Display),
    ))]
    fn emf_plus_draw_image(
        mut self,
        record_number: usize,
        record: EmfPlusDrawImage,
    ) -> Result<Self, PlayError> {
        let Some(draw) =
            self.emf_plus.resolve_draw_image(&record, &mut self.document)
        else {
            return Ok(self);
        };

        let mirror = draw.mirror();
        let viewport = Node::new("svg")
            .set("x", draw.destination.x)
            .set("y", draw.destination.y)
            .set("width", draw.destination.width)
            .set("height", draw.destination.height)
            .set(
                "viewBox",
                format!(
                    "{} {} {} {}",
                    draw.source.x,
                    draw.source.y,
                    draw.source.width,
                    draw.source.height,
                ),
            )
            .set("preserveAspectRatio", "none")
            .add(draw.image);
        // SVG 1.1 has no transform attribute for a nested svg element.
        let picture = match mirror {
            Some(transform) => {
                Node::new("g").set("transform", transform).add(viewport)
            }
            None => viewport,
        };

        // The clipping region of EMF records does not apply to EMF+ records.
        self.document.clip_to(None);
        self.document.push_element(record_number, picture);

        Ok(self)
    }
}

/// A string, and what its record tells about how to draw it.
struct TextLine<'a> {
    string: &'a str,
    /// What [`EmrText::places`] returns.
    places: &'a [(f64, f64)],
    /// The meaning depends on the text alignment, which can also replace it
    /// with the current position.
    reference: &'a PointL,
    rectangle: Option<&'a RectL>,
    options: ExtTextOutOptionsFlags,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path of a line and the text behind it.
    fn line_and_text() -> Path {
        let mut path = Path::default();
        path.add_figures(&Data::new().move_to("0 0").line_to("9 9"));
        path.add_text(&Node::new("text").add(Node::new_text("Hi")));
        path
    }

    fn save_dc(player: SVGPlayer) -> SVGPlayer {
        crate::converter::Player::save_dc(player, 1, EMR_SAVEDC {
            record_type: RecordType::EMR_SAVEDC,
            size: crate::parser::Size::from(8),
        })
        .expect("the context must be saved")
    }

    fn restore_dc(player: SVGPlayer) -> SVGPlayer {
        crate::converter::Player::restore_dc(player, 1, EMR_RESTOREDC {
            record_type: RecordType::EMR_RESTOREDC,
            size: crate::parser::Size::from(12),
            saved_dc: -1,
        })
        .expect("the context must be restored")
    }

    #[test]
    fn the_paths_that_are_saved_have_a_limit() {
        let len = "M 0 0 L 9 9<text>Hi</text>".len();

        // (bytes that are left, whether the path is saved)
        for (left, is_saved) in [(len, true), (len - 1, false)] {
            let mut player = SVGPlayer::new();
            player.path = line_and_text();
            player.saved_path_bytes = SVGPlayer::MAX_SAVED_PATH_BYTES - left;
            let player = save_dc(player);
            let saved = &player.context_stack[0].path;

            assert_eq!(player.context_stack.len(), 1, "{left}");
            assert_eq!(saved.len(), if is_saved { len } else { 0 }, "{left}");
            assert_eq!(saved.is_incomplete(), !is_saved, "{left}");
            // A line after the context is restored has to start somewhere.
            assert_eq!(saved.start(), Data::new().move_to("9 9"), "{left}");
            // Each copy counts towards the limit.
            assert_eq!(
                SVGPlayer::MAX_SAVED_PATH_BYTES - player.saved_path_bytes,
                if is_saved { 0 } else { left },
                "{left}",
            );
            // The path that is under construction stays as it is.
            assert_eq!(player.path.len(), len, "{left}");
            assert!(!player.path.is_incomplete(), "{left}");
        }
    }

    #[test]
    fn a_path_that_was_not_saved_removes_the_clip_that_it_replaces() {
        // (mode, how often the lost path is saved, whether the clip stays)
        let cases = [
            (RegionMode::RGN_COPY, 1, false),
            (RegionMode::RGN_COPY, 2, false),
            (RegionMode::RGN_OR, 1, false),
            (RegionMode::RGN_XOR, 1, false),
            (RegionMode::RGN_AND, 1, true),
            (RegionMode::RGN_DIFF, 1, true),
        ];
        let select = |player: SVGPlayer, region_mode| {
            crate::converter::Player::select_clip_path(
                player,
                1,
                EMR_SELECTCLIPPATH {
                    record_type: RecordType::EMR_SELECTCLIPPATH,
                    size: crate::parser::Size::from(12),
                    region_mode,
                },
            )
            .expect("the path must be selected")
        };
        let clip = |player: &mut SVGPlayer| {
            let area = Area { left: 1, top: 2, right: 3, bottom: 4 };
            player.combine_clip(Shape::Area(area), RegionMode::RGN_COPY);
        };
        let is_clipped = |player: &mut SVGPlayer| {
            player
                .clip
                .reference(&player.window, &mut player.document)
                .is_some()
        };

        for (mode, count, stays) in cases {
            let mut player = SVGPlayer::new();
            clip(&mut player);
            player.path = line_and_text();
            player.saved_path_bytes = SVGPlayer::MAX_SAVED_PATH_BYTES;

            for _ in 0..count {
                player = restore_dc(save_dc(player));
            }

            let mut player = select(player, mode);
            assert_eq!(is_clipped(&mut player), stays, "{mode:?}, {count}");

            // The record has used up the path.
            clip(&mut player);
            let mut player = select(player, mode);
            assert!(is_clipped(&mut player), "{mode:?}, {count}, again");
        }
    }

    #[test]
    fn a_string_that_lacks_spacing_is_drawn_as_a_whole() {
        // (values of OutputDx, positions of the text along the x-axis)
        let cases = [
            (vec![5], "7"),
            (vec![5, 6], "7"),
            (vec![5, 6, 7], "7 12 18"),
            // Nothing takes the last value.
            (vec![5, 6, 7, 8], "7 12 18"),
        ];

        for ansi_string in [vec![], b"Hi!".to_vec()] {
            for (dx_buffer, x) in &cases {
                let record = EMR_EXTTEXTOUTW {
                    record_type: RecordType::EMR_EXTTEXTOUTW,
                    size: crate::parser::Size::from(0),
                    bounds: RectL { left: 0, top: 0, right: 0, bottom: 0 },
                    i_graphics_mode: GraphicsMode::GM_COMPATIBLE,
                    ex_scale: 1.0,
                    ey_scale: 1.0,
                    w_emr_text: EmrText {
                        reference: PointL { x: 7, y: 9 },
                        chars: 3,
                        off_string: 0,
                        options: ExtTextOutOptionsFlags::from_raw(0),
                        rectangle: None,
                        off_dx: 0,
                        string_buffer: "Hi!".to_owned(),
                        ansi_string: ansi_string.clone(),
                        dx_buffer: dx_buffer.clone(),
                    },
                };
                let player = crate::converter::Player::ext_text_out_w(
                    SVGPlayer::new(),
                    1,
                    record,
                )
                .expect("the text must be drawn");
                let svg = player.document.render("0 0 1 1");

                assert!(svg.contains(&format!(" x=\"{x}\"")), "{svg}");
                assert!(svg.contains(">Hi!</text>"), "{svg}");
            }
        }
    }

    #[test]
    fn scale_extent_keeps_extreme_factors_in_range() {
        // (extent, num, denom, expected)
        let cases = [
            (100_i32, 2, 1, 200),
            (100, 1, 3, 33),
            // A negative extent flips the axis, so the sign is kept.
            (100, -1, 2, -50),
            (-100, 2, 1, -200),
            (-100, -2, 1, 200),
            // Halves are rounded away from zero.
            (100, 1, 6, 17),
            (5, 1, 2, 3),
            (-5, 1, 2, -3),
            (5, 1, -2, -3),
            (7, 1, 5, 1),
            // An extent cannot be zero.
            (0, i32::MAX, 1, 1),
            (1, 1, 3, 1),
            (-1, 1, 3, 1),
            (1, i32::MIN, -1, i32::MAX),
            (1, 1, i32::MIN, 1),
            // The product exceeds i32 but the result does not.
            (100_000, 100_000, 100_000, 100_000),
            (1, i32::MAX, 1, i32::MAX),
            (2, i32::MAX, 1, i32::MAX),
            (-2, i32::MAX, 1, i32::MIN),
            (i32::MIN, i32::MIN, 1, i32::MAX),
        ];

        for (extent, num, denom, expected) in cases {
            let scaled = SVGPlayer::scale_extent(
                &SizeL { cx: extent.cast_unsigned(), cy: 1 },
                (num, denom),
                (1, 1),
            );

            assert_eq!(
                (scaled.cx.cast_signed(), scaled.cy),
                (expected, 1),
                "{extent} * {num} / {denom}",
            );
        }
    }

    #[test]
    fn scale_extent_scales_each_axis_by_its_own_factor() {
        let scaled = SVGPlayer::scale_extent(
            &SizeL { cx: 100, cy: 200 },
            (3, 2),
            (1, 4),
        );

        assert_eq!((scaled.cx, scaled.cy), (150, 50));
    }
}
