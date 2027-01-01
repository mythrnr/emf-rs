//! The clipping region of a device context as SVG clip paths.

use wmf_core::parser::RectL;

use crate::{
    converter::{
        playback_device_context::{Area, Window},
        svg::{
            document::Document,
            node::{Data, Node},
            util::url_string,
        },
    },
    imports::*,
    parser::RegionMode,
};

/// How many clip paths can refer to each other in a row. Renderers follow
/// the references recursively, so a file must not decide how deep they go.
const MAX_DEPTH: usize = 128;

/// The clipping region and the metaregion, which limit the drawing to the
/// area that they have in common. `None` stands for no limit.
#[derive(Clone, Debug, Default)]
pub(crate) struct Clip {
    region: Option<Region>,
    meta_region: Option<Region>,
}

/// A region in device coordinates.
#[derive(Clone, Debug)]
enum Region {
    /// Kept apart from other shapes, because intersecting two of them needs
    /// no further clip path.
    Area(Area),
    /// A `clipPath` element of the document.
    Defined { id: String, depth: usize },
}

/// A shape to combine with the clipping region, in device coordinates.
#[derive(Clone, Debug)]
pub(crate) enum Shape {
    Area(Area),
    Path {
        data: Data,
        fill_rule: String,
        /// The `text` elements whose characters belong to the shape as well.
        texts: String,
    },
}

impl Shape {
    /// Unites `rects`, which must not overlap.
    pub fn from_rects(rects: &[RectL]) -> Self {
        match rects {
            [] => {
                return Self::Area(Area {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                });
            }
            [rect] => return Self::Area(Area::from(rect)),
            _ => {}
        }

        Self::Path {
            data: rects.iter().fold(Data::new(), |data, rect| {
                data.append(&outline(&Area::from(rect)))
            }),
            fill_rule: "nonzero".to_owned(),
            texts: String::new(),
        }
    }

    /// Adds the shape to `clip_path`, which shows what lies within any of
    /// its elements.
    fn add_to(self, clip_path: Node) -> Node {
        match self {
            Self::Area(area) => clip_path.add(area_node(&area)),
            Self::Path { data, fill_rule, texts } => {
                let clip_path = if data.has_segments() {
                    clip_path.add(
                        Node::new("path")
                            .set("clip-rule", fill_rule)
                            .set("d", data.to_string()),
                    )
                } else {
                    clip_path
                };

                if texts.is_empty() {
                    clip_path
                } else {
                    clip_path.add(Node::new_raw(texts))
                }
            }
        }
    }
}

fn area_node(area: &Area) -> Node {
    Node::new("rect")
        .set("x", area.left)
        .set("y", area.top)
        .set("width", area.width())
        .set("height", area.height())
}

fn outline(area: &Area) -> Data {
    let Area { left, top, right, bottom } = area;

    Data::new()
        .move_to(format!("{left} {top}"))
        .line_to(format!("{right} {top}"))
        .line_to(format!("{right} {bottom}"))
        .line_to(format!("{left} {bottom}"))
        .close()
}

/// Returns an area that contains everything a renderer can show of
/// `window`. It is three times as wide and high, because a renderer also
/// shows what is beside the view box when the proportions differ.
pub(crate) fn everything(window: &Window) -> Area {
    let range = |origin: i32, extent: u32| {
        let origin = i64::from(origin);
        let extent = i64::from(extent);
        let clamp = |v: i64| v.clamp(i32::MIN.into(), i32::MAX.into()) as i32;

        (clamp(origin - extent), clamp(origin + 2 * extent))
    };
    let (left, right) = range(window.origin.x, window.extent.cx);
    let (top, bottom) = range(window.origin.y, window.extent.cy);

    Area { left, top, right, bottom }
}

fn intersection(a: &Area, b: &Area) -> Area {
    let left = a.left.max(b.left);
    let top = a.top.max(b.top);

    Area {
        left,
        top,
        // Areas that have nothing in common leave an empty one.
        right: a.right.min(b.right).max(left),
        bottom: a.bottom.min(b.bottom).max(top),
    }
}

impl Region {
    fn new(shape: Shape, document: &mut Document) -> Self {
        match shape {
            Shape::Area(area) => Self::Area(area),
            shape @ Shape::Path { .. } => {
                Self::define(shape.add_to(Node::new("clipPath")), 1, document)
            }
        }
    }

    fn define(node: Node, depth: usize, document: &mut Document) -> Self {
        Self::Defined { id: document.define(node), depth }
    }

    /// Returns the value of a `clip-path` attribute and the number of clip
    /// paths behind it.
    fn reference(&self, document: &mut Document) -> (String, usize) {
        match self {
            Self::Area(area) => {
                let id =
                    document.define(Node::new("clipPath").add(area_node(area)));

                (url_string(&format!("#{id}")), 1)
            }
            Self::Defined { id, depth } => {
                (url_string(&format!("#{id}")), *depth)
            }
        }
    }

    fn intersect(self, shape: Shape, document: &mut Document) -> Self {
        if let (Self::Area(a), Shape::Area(b)) = (&self, &shape) {
            return Self::Area(intersection(a, b));
        }

        let (reference, depth) = self.reference(document);

        Self::define(
            shape.add_to(Node::new("clipPath").set("clip-path", reference)),
            depth + 1,
            document,
        )
    }

    fn unite(
        self,
        shape: Shape,
        window: &Window,
        document: &mut Document,
    ) -> Self {
        let (reference, depth) = self.reference(document);

        let region = area_node(&everything(window)).set("clip-path", reference);

        Self::define(
            shape.add_to(Node::new("clipPath").add(region)),
            depth + 1,
            document,
        )
    }

    fn is_too_deep(&self) -> bool {
        matches!(self, Self::Defined { depth, .. } if *depth >= MAX_DEPTH)
    }
}

/// Returns what is left of the whole drawing without `shape`. The characters
/// of text stay, as a clip path cannot leave them out.
fn complement(shape: Shape, window: &Window) -> Shape {
    let data = match shape {
        Shape::Area(area) => outline(&area),
        Shape::Path { data, texts, .. } => {
            if !texts.is_empty() {
                info!("text is not removed from the clipping region");
            }

            data
        }
    };

    // The outline around everything turns the inside of the shape into the
    // outside.
    Shape::Path {
        data: outline(&everything(window)).append(&data),
        fill_rule: "evenodd".to_owned(),
        texts: String::new(),
    }
}

impl Clip {
    /// Removes the clipping region. The metaregion stays.
    pub fn reset(&mut self) {
        self.region = None;
    }

    /// Combines the clipping region with `shape`.
    pub fn combine(
        &mut self,
        shape: Shape,
        mode: RegionMode,
        window: &Window,
        document: &mut Document,
    ) {
        if mode != RegionMode::RGN_COPY
            && self.region.as_ref().is_some_and(Region::is_too_deep)
        {
            info!(?mode, "the clipping region is too complex to change");
            return;
        }

        let region = self.region.take();

        self.region = match (mode, region) {
            (RegionMode::RGN_COPY, _) | (RegionMode::RGN_AND, None) => {
                Some(Region::new(shape, document))
            }
            (RegionMode::RGN_AND, Some(region)) => {
                Some(region.intersect(shape, document))
            }
            // Nothing can be added to a region without a limit.
            (RegionMode::RGN_OR, None) => None,
            (RegionMode::RGN_OR, Some(region)) => {
                Some(region.unite(shape, window, document))
            }
            (RegionMode::RGN_DIFF | RegionMode::RGN_XOR, None) => {
                Some(Region::new(complement(shape, window), document))
            }
            (RegionMode::RGN_DIFF, Some(region)) => {
                Some(region.intersect(complement(shape, window), document))
            }
            (RegionMode::RGN_XOR, Some(region)) => {
                // A clip path cannot leave out what two shapes have in
                // common when one of them is another clip path.
                info!("RGN_XOR is approximated by the union of the regions");

                Some(region.unite(shape, window, document))
            }
        };
    }

    /// Moves the clipping region by a distance in device units.
    pub fn offset(
        &mut self,
        (dx, dy): (i32, i32),
        window: &Window,
        document: &mut Document,
    ) {
        self.region = match self.region.take() {
            Some(Region::Area(area)) => {
                Some(Region::Area(area.moved_by((dx, dy))))
            }
            Some(region) if !region.is_too_deep() => {
                let (reference, depth) = region.reference(document);

                Some(Region::define(
                    Node::new("clipPath").add(
                        area_node(&everything(window))
                            .set("clip-path", reference)
                            .set("transform", format!("translate({dx} {dy})")),
                    ),
                    depth + 1,
                    document,
                ))
            }
            region => region,
        };
    }

    /// Intersects the metaregion with the clipping region, which is removed.
    pub fn set_meta_region(
        &mut self,
        window: &Window,
        document: &mut Document,
    ) {
        if [&self.region, &self.meta_region]
            .into_iter()
            .flatten()
            .any(Region::is_too_deep)
        {
            info!("the clipping region is too complex to change");
            return;
        }

        let combined = self.combined(window, document);

        *self = Self { region: None, meta_region: combined };
    }

    /// Returns the value of the `clip-path` attribute for what is drawn
    /// next, or `None` when nothing limits it.
    pub fn reference(
        &self,
        window: &Window,
        document: &mut Document,
    ) -> Option<String> {
        let (reference, _) =
            self.combined(window, document)?.reference(document);

        Some(reference)
    }

    fn combined(
        &self,
        window: &Window,
        document: &mut Document,
    ) -> Option<Region> {
        match (&self.meta_region, &self.region) {
            (None, None) => None,
            (Some(region), None) | (None, Some(region)) => Some(region.clone()),
            (Some(region), Some(Region::Area(area)))
            | (Some(Region::Area(area)), Some(region)) => Some(
                region.clone().intersect(Shape::Area(area.clone()), document),
            ),
            (Some(meta_region), Some(region)) => {
                let (reference, depth) = region.reference(document);
                let (meta_reference, meta_depth) =
                    meta_region.reference(document);

                Some(Region::define(
                    Node::new("clipPath").set("clip-path", meta_reference).add(
                        area_node(&everything(window))
                            .set("clip-path", reference),
                    ),
                    depth.max(meta_depth) + 1,
                    document,
                ))
            }
        }
    }
}
