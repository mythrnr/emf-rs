use crate::{
    converter::{
        emf_plus::bitmap::DecodedBitmap,
        svg::{document::Document, node::Node},
    },
    imports::*,
    parser::emf_plus::{
        EmfPlusDrawImage, UnitType,
        objects::{EmfPlusObjectData, EmfPlusRectF},
    },
};

/// Which records describe the graphics of the metafile.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Content {
    /// There are no EMF+ records.
    #[default]
    Emf,
    /// The same graphics are described by EMF records, which the EMF
    /// playback path renders; drawing the EMF+ records too would
    /// double-draw, so EMF+ drawing is suppressed and the EMF path is
    /// trusted.
    EmfPlusDual,
    /// There is no EMF fallback, so the EMF+ records must be rendered.
    EmfPlusOnly,
    /// An EMF+ Only metafile was played into an EMF one, so the records of
    /// both kinds must be rendered.
    Mixed,
}

/// The data needed to place an image for one DrawImage record.
#[derive(Clone, Debug)]
pub(crate) struct DrawImage {
    /// The image, or a `use` element that refers to it when the document
    /// already contains it. The caller has to insert it: later draws of
    /// the same bitmap refer to it.
    pub image: Node,
    /// The part of the image to draw. Its size is not negative.
    pub source: EmfPlusRectF,
    /// The area that the part covers. Its size is not negative.
    pub destination: EmfPlusRectF,
    /// Whether the part is mirrored from left to right, and upside down.
    is_mirrored: (bool, bool),
}

impl DrawImage {
    /// Returns the transform that mirrors the destination at its center, or
    /// `None` if it is not mirrored.
    pub fn mirror(&self) -> Option<String> {
        if self.is_mirrored == (false, false) {
            return None;
        }

        // The sum of two large numbers can exceed the range of f32.
        let axis = |is_mirrored: bool, start: f32, length: f32| {
            if is_mirrored {
                (-1, 2.0 * f64::from(start) + f64::from(length))
            } else {
                (1, 0.0)
            }
        };
        let EmfPlusRectF { x, y, width, height } = self.destination;
        let (m11, dx) = axis(self.is_mirrored.0, x, width);
        let (m22, dy) = axis(self.is_mirrored.1, y, height);

        Some(format!("matrix({m11} 0 0 {m22} {dx} {dy})"))
    }
}

/// The EMF+ bitmaps the SVG player has tracked so far.
///
/// The object table and Dual flag persist across the EMR_COMMENT records
/// of a metafile: an image object created in one comment can be drawn by
/// a DrawImage record in a later comment. Framing and record parsing are
/// handled by [`EmfPlusDispatcher`](crate::converter::EmfPlusDispatcher)
/// and bitmap decoding by [`DecodedBitmap`]; this layer only turns the
/// decoded bitmaps and draws into the nodes an SVG document needs.
#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    images: BTreeMap<u8, StoredBitmap>,
    content: Content,
}

impl State {
    /// Whether the EMF+ records alone describe the graphics.
    pub fn is_emf_plus_only(&self) -> bool {
        self.content == Content::EmfPlusOnly
    }

    /// Resolves a DrawImage record against the tracked objects, or `None`
    /// when the image is unknown, its unit is unsupported, its source or
    /// destination is not finite, or EMF+ drawing is suppressed for a Dual
    /// metafile.
    pub fn resolve_draw_image(
        &mut self,
        record: &EmfPlusDrawImage,
        document: &mut Document,
    ) -> Option<DrawImage> {
        if self.content == Content::EmfPlusDual {
            return None;
        }

        let bitmap = self.images.get_mut(&record.object_id)?;

        if record.src_unit != UnitType::UnitTypePixel {
            info!(
                src_unit = ?record.src_unit,
                "EMF+ DrawImage source unit is not supported",
            );

            return None;
        }

        // A negative size mirrors the image, which the other rectangle can
        // revert.
        let (from, to) = (record.src_rect, record.rect_data.as_rect_f());
        let is_mirrored = (
            (from.width < 0.0) != (to.width < 0.0),
            (from.height < 0.0) != (to.height < 0.0),
        );
        let (source, destination) = (from.normalized(), to.normalized());

        if !source.is_finite() || !destination.is_finite() {
            info!(
                ?source,
                ?destination,
                "EMF+ DrawImage with an area that is not finite is skipped",
            );

            return None;
        }

        Some(DrawImage {
            image: bitmap.draw(document),
            source,
            destination,
            is_mirrored,
        })
    }

    /// Records what the metafile contains, from the EmfPlusHeader: whether
    /// it is EMF+ Dual, and whether the header is where the one of the
    /// whole file has to be.
    pub fn set_header(&mut self, dual: bool, is_of_file: bool) {
        self.content = match (dual, is_of_file) {
            (true, _) => Content::EmfPlusDual,
            (false, true) => Content::EmfPlusOnly,
            (false, false) => Content::Mixed,
        };
    }

    /// Stores an EMF+ object for later drawing, keeping only the image
    /// objects this layer can render.
    ///
    /// The EMF+ object table is shared by every object type, so an id
    /// reused by an object this layer cannot render must evict the
    /// image stored under it; otherwise a later DrawImage would render
    /// the replaced bitmap. An object that GDI+ cannot create replaces
    /// none. For a Dual metafile nothing is stored at
    /// all: [`State::resolve_draw_image`] discards every draw there, so
    /// encoding the bitmaps would only waste time and memory.
    pub fn store_object(&mut self, object_id: u8, object: EmfPlusObjectData) {
        if self.content == Content::EmfPlusDual {
            return;
        }

        match DecodedBitmap::from_object(object) {
            Ok(Some(decoded)) => {
                self.images.insert(object_id, StoredBitmap {
                    width: decoded.width,
                    height: decoded.height,
                    image: StoredImage::Pending {
                        href: decoded.bmp.as_data_url(),
                    },
                });
            }
            Ok(None) => {
                self.images.remove(&object_id);
            }
            Err(err) => {
                info!(%object_id, %err, "an invalid EMF+ bitmap is ignored");
            }
        }
    }
}

/// A stored bitmap that DrawImage records can refer to.
#[derive(Clone, Debug)]
struct StoredBitmap {
    width: i32,
    height: i32,
    image: StoredImage,
}

impl StoredBitmap {
    /// Returns the node that draws the bitmap in `document`.
    ///
    /// The first draw contains the image itself instead of a reference
    /// into `defs`: sanitizers such as DOMPurify drop `use` elements by
    /// default, and most metafiles draw a bitmap only once.
    fn draw(&mut self, document: &mut Document) -> Node {
        let id = match &mut self.image {
            StoredImage::Drawn { id } => id.clone(),
            StoredImage::Pending { href } => {
                let (id, image) = document.identify(
                    Node::new("image")
                        .set("x", "0")
                        .set("y", "0")
                        .set("width", self.width)
                        .set("height", self.height)
                        .set("href", core::mem::take(href)),
                );
                self.image = StoredImage::Drawn { id: id.clone() };

                if let Some(image) = image {
                    return image;
                }

                id
            }
        };

        Node::new("use").set("href", format!("#{id}"))
    }
}

/// A small DrawImage record can draw a large bitmap any number of times,
/// so the document contains the image once and every draw refers to it.
#[derive(Clone, Debug)]
enum StoredImage {
    /// Contained in the document under this id.
    Drawn { id: String },
    /// Not drawn yet: the data URL an SVG image element consumes.
    Pending { href: String },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        converter::emf_plus::bitmap::test_support::{
            bitmap_object, bitmap_object_with,
        },
        parser::emf_plus::{
            PixelFormat, RecordType,
            objects::{EmfPlusImage, EmfPlusRectData},
        },
    };

    fn draw_image_record(
        object_id: u8,
        src_unit: UnitType,
    ) -> EmfPlusDrawImage {
        EmfPlusDrawImage {
            record_type: RecordType::EmfPlusDrawImage,
            flags: u16::from(object_id),
            object_id,
            size: 0x34,
            data_size: crate::parser::Size::from(0x28_u32),
            image_attributes_id: 0,
            src_unit,
            src_rect: EmfPlusRectF { x: 1.0, y: 2.0, width: 3.0, height: 4.0 },
            rect_data: EmfPlusRectData::Float(EmfPlusRectF {
                x: 5.0,
                y: 6.0,
                width: 7.0,
                height: 8.0,
            }),
        }
    }

    #[test]
    fn stores_the_bitmap_dimensions_and_href() {
        let mut state = State::default();
        state.store_object(3, bitmap_object(PixelFormat::PixelFormat32bppARGB));

        let bitmap = state.images.get(&3).unwrap();

        assert_eq!((bitmap.width, bitmap.height), (2, 1));
        assert!(matches!(
            &bitmap.image,
            StoredImage::Pending { href }
                if href.starts_with("data:image/bmp;base64,"),
        ));
    }

    #[test]
    fn skips_storing_for_dual_metafiles() {
        let mut state = State::default();
        state.set_header(true, true);
        state.store_object(3, bitmap_object(PixelFormat::PixelFormat32bppARGB));

        assert!(state.images.is_empty());
    }

    #[test]
    fn only_an_object_that_gdi_plus_creates_evicts_the_stale_image() {
        let bitmap = |format, width, stride, len| {
            bitmap_object_with(format, width, 1, stride, &vec![0; len])
        };
        let rgb = PixelFormat::PixelFormat24bppRGB;
        let argb = PixelFormat::PixelFormat32bppARGB;
        // Type and the fields behind it in an EmfPlusImage object
        let image = |fields: &[u32]| {
            let data = [&[0xDBC0_1002], fields]
                .concat()
                .into_iter()
                .flat_map(u32::to_le_bytes)
                .collect::<Vec<_>>();
            let (image, _) =
                EmfPlusImage::parse(&mut &data[..], data.len()).unwrap();

            EmfPlusObjectData::Image(image)
        };

        // (description, object that is not rendered, whether the image stays)
        let cases = [
            ("a format without support", bitmap(rgb, 2, 8, 8), false),
            ("the same with rows that overlap", bitmap(rgb, 5, 12, 12), false),
            ("rows that overlap", bitmap(argb, 2, 4, 4), false),
            ("missing pixels", bitmap(argb, 2, 8, 4), true),
            ("no width", bitmap(argb, 0, 8, 8), true),
            ("the first with missing pixels", bitmap(rgb, 2, 8, 4), true),
            ("the first with no width", bitmap(rgb, 0, 8, 8), true),
            ("an unknown type", image(&[0]), true),
            ("a metafile", image(&[2, 3, 4, 0]), false),
            ("a compressed bitmap", image(&[1, 0, 0, 0, 0, 1, 0]), false),
        ];

        for (desc, object, stays) in cases {
            let mut state = State::default();
            state.store_object(3, bitmap_object(argb));
            state.store_object(3, object);

            assert_eq!(state.images.contains_key(&3), stays, "{desc}");
        }
    }

    #[test]
    fn resolves_a_draw_image_against_a_stored_object() {
        let mut state = State::default();
        state.store_object(3, bitmap_object(PixelFormat::PixelFormat32bppARGB));

        let draw = state
            .resolve_draw_image(
                &draw_image_record(3, UnitType::UnitTypePixel),
                &mut Document::default(),
            )
            .unwrap();

        let image = draw.image.to_string();
        assert!(
            image.starts_with(
                r#"<image height="1" href="data:image/bmp;base64,Qk"#
            ),
            "{image}",
        );
        assert!(
            image.ends_with(r#" width="2" x="0" y="0"></image>"#),
            "{image}"
        );
        assert_eq!(draw.source, EmfPlusRectF {
            x: 1.0,
            y: 2.0,
            width: 3.0,
            height: 4.0,
        });
        assert_eq!(draw.destination, EmfPlusRectF {
            x: 5.0,
            y: 6.0,
            width: 7.0,
            height: 8.0,
        });
    }

    #[test]
    fn contains_each_distinct_bitmap_once() {
        let mut state = State::default();
        let mut document = Document::default();
        let mut draw = |pixels: Option<&[u8; 8]>| {
            if let Some(pixels) = pixels {
                let object = bitmap_object_with(
                    PixelFormat::PixelFormat32bppARGB,
                    2,
                    1,
                    8,
                    pixels,
                );
                state.store_object(3, object);
            }

            state
                .resolve_draw_image(
                    &draw_image_record(3, UnitType::UnitTypePixel),
                    &mut document,
                )
                .unwrap()
                .image
                .to_string()
        };

        let first = draw(Some(&[1; 8]));
        assert!(first.starts_with("<image "), "{first}");

        let repeated = draw(None);
        let id = repeated
            .strip_prefix(r##"<use href="#"##)
            .and_then(|rest| rest.strip_suffix(r#""></use>"#))
            .expect("the second draw must refer to the first one");
        assert!(first.contains(&format!(r#"id="{id}""#)), "{first}");

        assert_eq!(draw(Some(&[1; 8])), repeated, "replaced by an equal one");

        let other = draw(Some(&[2; 8]));
        assert!(other.starts_with("<image "), "{other}");
        assert!(!other.contains(id), "replaced by another one: {other}");
    }

    #[test]
    fn a_skipped_draw_does_not_count_as_the_first_one() {
        let mut state = State::default();
        let mut document = Document::default();
        let supported = draw_image_record(3, UnitType::UnitTypePixel);
        let unsupported = draw_image_record(3, UnitType::UnitTypeWorld);
        state.store_object(3, bitmap_object(PixelFormat::PixelFormat32bppARGB));

        assert!(
            state.resolve_draw_image(&unsupported, &mut document).is_none()
        );
        state.set_header(true, true);
        assert!(state.resolve_draw_image(&supported, &mut document).is_none());
        state.set_header(false, true);

        // A reference would point to an image that was never inserted.
        let draw = state.resolve_draw_image(&supported, &mut document).unwrap();
        let image = draw.image.to_string();
        assert!(image.starts_with("<image "), "{image}");
    }

    #[test]
    fn the_header_decides_which_records_are_drawn() {
        // (whether the metafile is dual, whether the header is the one of
        // the whole file, whether there are only EMF+ records, whether they
        // are drawn)
        let cases = [
            (true, true, false, false),
            (true, false, false, false),
            (false, true, true, true),
            (false, false, false, true),
        ];

        for (dual, is_of_file, is_emf_plus_only, is_drawn) in cases {
            let mut state = State::default();
            state.store_object(
                3,
                bitmap_object(PixelFormat::PixelFormat32bppARGB),
            );
            state.set_header(dual, is_of_file);
            let desc = format!("dual: {dual}, of the file: {is_of_file}");

            assert_eq!(state.is_emf_plus_only(), is_emf_plus_only, "{desc}");
            assert_eq!(
                state
                    .resolve_draw_image(
                        &draw_image_record(3, UnitType::UnitTypePixel),
                        &mut Document::default(),
                    )
                    .is_some(),
                is_drawn,
                "{desc}",
            );
        }
    }

    #[test]
    fn a_negative_size_mirrors_the_image() {
        let rect = |[x, y, width, height]: [f32; 4]| EmfPlusRectF {
            x,
            y,
            width,
            height,
        };
        let from = [1.0, 2.0, 3.0, 4.0];
        let to = [5.0, 6.0, 7.0, 8.0];
        // The same areas from their other corners
        let from_right = [4.0, 2.0, -3.0, 4.0];
        let from_bottom = [1.0, 6.0, 3.0, -4.0];
        let to_right = [12.0, 6.0, -7.0, 8.0];
        let to_bottom = [5.0, 14.0, 7.0, -8.0];
        let to_both = [12.0, 14.0, -7.0, -8.0];

        // (source, destination, transform)
        let cases = [
            (from, to, None),
            (from, to_right, Some("matrix(-1 0 0 1 17 0)")),
            (from, to_bottom, Some("matrix(1 0 0 -1 0 20)")),
            (from, to_both, Some("matrix(-1 0 0 -1 17 20)")),
            (from_right, to, Some("matrix(-1 0 0 1 17 0)")),
            (from_right, to_right, None),
            (from_right, to_both, Some("matrix(1 0 0 -1 0 20)")),
            (from_bottom, to, Some("matrix(1 0 0 -1 0 20)")),
            (from_bottom, to_bottom, None),
        ];

        for (source, destination, mirror) in cases {
            let mut state = State::default();
            state.store_object(
                3,
                bitmap_object(PixelFormat::PixelFormat32bppARGB),
            );
            let record = EmfPlusDrawImage {
                src_rect: rect(source),
                rect_data: EmfPlusRectData::Float(rect(destination)),
                ..draw_image_record(3, UnitType::UnitTypePixel)
            };
            let draw = state
                .resolve_draw_image(&record, &mut Document::default())
                .unwrap();
            let desc = format!("{source:?} to {destination:?}");

            assert_eq!(draw.source, rect(from), "{desc}");
            assert_eq!(draw.destination, rect(to), "{desc}");
            assert_eq!(draw.mirror().as_deref(), mirror, "{desc}");
        }
    }

    #[test]
    fn an_image_far_away_is_mirrored_at_a_finite_position() {
        let mut state = State::default();
        state.store_object(3, bitmap_object(PixelFormat::PixelFormat32bppARGB));
        let far =
            EmfPlusRectF { x: f32::MAX, y: 0.0, width: -1.0e38, height: 1.0 };
        let record = EmfPlusDrawImage {
            rect_data: EmfPlusRectData::Float(far),
            ..draw_image_record(3, UnitType::UnitTypePixel)
        };
        let draw = state
            .resolve_draw_image(&record, &mut Document::default())
            .unwrap();
        let mirror = draw.mirror().unwrap();

        assert!(!mirror.contains("inf"), "{mirror}");
    }

    #[test]
    fn skips_draws_of_areas_that_are_not_finite() {
        let mut state = State::default();
        let mut document = Document::default();
        let record = draw_image_record(3, UnitType::UnitTypePixel);
        state.store_object(3, bitmap_object(PixelFormat::PixelFormat32bppARGB));

        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let rect = EmfPlusRectF { x: 1.0, y: 2.0, width: 3.0, height: 4.0 };
            let rects = [
                EmfPlusRectF { x: value, ..rect },
                EmfPlusRectF { y: value, ..rect },
                EmfPlusRectF { width: value, ..rect },
                EmfPlusRectF { height: value, ..rect },
                // The left border is out of range.
                EmfPlusRectF { x: f32::MIN, width: f32::MIN, ..rect },
            ];

            for rect in rects {
                let source =
                    EmfPlusDrawImage { src_rect: rect, ..record.clone() };
                let destination = EmfPlusDrawImage {
                    rect_data: EmfPlusRectData::Float(rect),
                    ..record.clone()
                };

                for record in [source, destination] {
                    let draw = state.resolve_draw_image(&record, &mut document);

                    assert!(draw.is_none(), "{draw:?}");
                }
            }
        }

        // A reference would point to an image that was never inserted.
        let draw = state.resolve_draw_image(&record, &mut document).unwrap();
        let image = draw.image.to_string();
        assert!(image.starts_with("<image "), "{image}");
    }

    #[test]
    fn skips_draws_for_unknown_object_ids() {
        let mut state = State::default();

        assert!(
            state
                .resolve_draw_image(
                    &draw_image_record(3, UnitType::UnitTypePixel),
                    &mut Document::default(),
                )
                .is_none()
        );
    }

    #[test]
    fn skips_draws_with_unsupported_source_units() {
        let mut state = State::default();
        state.store_object(3, bitmap_object(PixelFormat::PixelFormat32bppARGB));

        assert!(
            state
                .resolve_draw_image(
                    &draw_image_record(3, UnitType::UnitTypeWorld),
                    &mut Document::default(),
                )
                .is_none()
        );
    }
}
