//! Playback of the EMF+ records embedded in EMR_COMMENT records.
//!
//! [`EmfPlusPlayer`] is the EMF+ counterpart of the EMF [`Player`] trait:
//! one method per MS-EMFPLUS record, every method a no-op by default so
//! that a player overrides only the records it renders. It is a separate
//! trait, so an EMF-only player is unaffected and opts in with an empty
//! `impl EmfPlusPlayer for MyPlayer {}`.
//!
//! [`EmfPlusDispatcher`] drives the trait: it reads the record header,
//! parses each record, reassembles continued object records, and calls
//! the matching player method. The dispatcher is purely mechanical — the
//! EMF+ Dual/Only rendering policy lives in the player, which learns the
//! Dual flag from the [`EmfPlusHeader`] record delivered to
//! [`EmfPlusPlayer::emf_plus_header`].
//!
//! [`Player`]: crate::converter::Player

use crate::{
    converter::PlayError,
    parser::{
        ParseError, Size,
        emf_plus::{objects::EmfPlusObjectData, *},
    },
};

/// Processes the EMF+ records embedded in a metafile.
///
/// Mirrors the EMF [`Player`](crate::converter::Player) trait: methods
/// take `self` by value and return `Self`, so a player folds its state
/// through the record stream. Every method defaults to a no-op; a player
/// implements only the records it renders.
///
/// Object records are delivered pre-assembled: continued object records
/// are recombined by the dispatcher, so [`emf_plus_object`] receives the
/// object table index and the typed [`EmfPlusObjectData`], never a raw
/// fragment.
///
/// [`emf_plus_object`]: EmfPlusPlayer::emf_plus_object
pub trait EmfPlusPlayer: Sized {
    /// Handles a completed object definition (MS-EMFPLUS 2.3.5.1),
    /// identified by its object table index. Continued objects are
    /// reassembled before this is called.
    fn emf_plus_object(
        self,
        record_number: usize,
        object_id: u8,
        object: EmfPlusObjectData,
    ) -> Result<Self, PlayError> {
        let _ = (record_number, object_id, object);

        Ok(self)
    }

    crate::converter::player::default_record_handlers! {
        // Control records (2.3.3).
        emf_plus_header: EmfPlusHeader,
        emf_plus_end_of_file: EmfPlusEndOfFile,
        emf_plus_get_dc: EmfPlusGetDC,
        // Comment records (2.3.2).
        emf_plus_comment: EmfPlusComment,
        // Object records (2.3.5).
        emf_plus_serializable_object: EmfPlusSerializableObject,
        // Drawing records (2.3.4).
        emf_plus_clear: EmfPlusClear,
        emf_plus_draw_arc: EmfPlusDrawArc,
        emf_plus_draw_beziers: EmfPlusDrawBeziers,
        emf_plus_draw_closed_curve: EmfPlusDrawClosedCurve,
        emf_plus_draw_curve: EmfPlusDrawCurve,
        emf_plus_draw_driver_string: EmfPlusDrawDriverString,
        emf_plus_draw_ellipse: EmfPlusDrawEllipse,
        emf_plus_draw_image: EmfPlusDrawImage,
        emf_plus_draw_image_points: EmfPlusDrawImagePoints,
        emf_plus_draw_lines: EmfPlusDrawLines,
        emf_plus_draw_path: EmfPlusDrawPath,
        emf_plus_draw_pie: EmfPlusDrawPie,
        emf_plus_draw_rects: EmfPlusDrawRects,
        emf_plus_draw_string: EmfPlusDrawString,
        emf_plus_fill_closed_curve: EmfPlusFillClosedCurve,
        emf_plus_fill_ellipse: EmfPlusFillEllipse,
        emf_plus_fill_path: EmfPlusFillPath,
        emf_plus_fill_pie: EmfPlusFillPie,
        emf_plus_fill_polygon: EmfPlusFillPolygon,
        emf_plus_fill_rects: EmfPlusFillRects,
        emf_plus_fill_region: EmfPlusFillRegion,
        // Property records (2.3.6).
        emf_plus_set_anti_alias_mode: EmfPlusSetAntiAliasMode,
        emf_plus_set_compositing_mode: EmfPlusSetCompositingMode,
        emf_plus_set_compositing_quality: EmfPlusSetCompositingQuality,
        emf_plus_set_interpolation_mode: EmfPlusSetInterpolationMode,
        emf_plus_set_pixel_offset_mode: EmfPlusSetPixelOffsetMode,
        emf_plus_set_rendering_origin: EmfPlusSetRenderingOrigin,
        emf_plus_set_text_contrast: EmfPlusSetTextContrast,
        emf_plus_set_text_rendering_hint: EmfPlusSetTextRenderingHint,
        // State records (2.3.7).
        emf_plus_begin_container: EmfPlusBeginContainer,
        emf_plus_begin_container_no_params: EmfPlusBeginContainerNoParams,
        emf_plus_end_container: EmfPlusEndContainer,
        emf_plus_restore: EmfPlusRestore,
        emf_plus_save: EmfPlusSave,
        // Clipping records (2.3.1).
        emf_plus_offset_clip: EmfPlusOffsetClip,
        emf_plus_reset_clip: EmfPlusResetClip,
        emf_plus_set_clip_path: EmfPlusSetClipPath,
        emf_plus_set_clip_rect: EmfPlusSetClipRect,
        emf_plus_set_clip_region: EmfPlusSetClipRegion,
        // Terminal server records (2.3.8).
        emf_plus_set_ts_clip: EmfPlusSetTSClip,
        emf_plus_set_ts_graphics: EmfPlusSetTSGraphics,
        // Transform records (2.3.9).
        emf_plus_multiply_world_transform: EmfPlusMultiplyWorldTransform,
        emf_plus_reset_world_transform: EmfPlusResetWorldTransform,
        emf_plus_rotate_world_transform: EmfPlusRotateWorldTransform,
        emf_plus_scale_world_transform: EmfPlusScaleWorldTransform,
        emf_plus_set_page_transform: EmfPlusSetPageTransform,
        emf_plus_set_world_transform: EmfPlusSetWorldTransform,
        emf_plus_translate_world_transform: EmfPlusTranslateWorldTransform,
    }
}

/// Drives an [`EmfPlusPlayer`] over the EMF+ records of a metafile.
///
/// One dispatcher processes every EMR_COMMENT_EMFPLUS payload of a
/// metafile in order; it persists across those payloads because a
/// continued object can span several comment records and an object
/// created in one comment can be referenced by a later one.
#[derive(Clone, Debug, Default)]
pub struct EmfPlusDispatcher {
    assembler: EmfPlusObjectAssembler,
    // How many EmfPlusHeader records wait for their EmfPlusEndOfFile. A
    // metafile that was played into another one brings along its own pair.
    depth: usize,
    has_ended: bool,
    // Whether the last EMF+ record was EmfPlusGetDC.
    is_emf_announced: bool,
}

impl EmfPlusDispatcher {
    pub fn new() -> Self {
        Self::default()
    }

    /// Advances a byte cursor by `len` and returns the bytes that it passes,
    /// failing when the record claims more bytes than the comment payload
    /// holds.
    fn advance<'a>(
        buf: &mut &'a [u8],
        len: usize,
    ) -> Result<&'a [u8], PlayError> {
        let (passed, rest) = buf.split_at_checked(len).ok_or_else(|| {
            PlayError::invalid_record("truncated EMF+ record")
        })?;
        *buf = rest;

        Ok(passed)
    }

    /// Updates the state for a record of the type `record_type`, and
    /// returns whether to play the record: it has to lie between
    /// EmfPlusHeader and EmfPlusEndOfFile. Those of a nested metafile are
    /// not played, as they describe neither the start nor the end of the
    /// data as a whole.
    fn enter_record(&mut self, record_type: Option<RecordType>) -> bool {
        if self.has_ended {
            return false;
        }

        if record_type != Some(RecordType::EmfPlusObject) {
            self.assembler.discard_pending();
        }

        self.is_emf_announced =
            self.depth > 0 && record_type == Some(RecordType::EmfPlusGetDC);

        match record_type {
            Some(RecordType::EmfPlusHeader) => {
                self.depth += 1;

                self.depth == 1
            }
            Some(RecordType::EmfPlusEndOfFile) => {
                self.has_ended = self.depth == 1;
                self.depth = self.depth.saturating_sub(1);

                self.has_ended
            }
            _ => self.depth > 0,
        }
    }

    /// Whether a record failed because it lacks some of its data. A length or
    /// a count that exceeds the data fails before the data is read.
    fn is_data_missing(err: &ParseError) -> bool {
        use wmf_core::parser::ParseError as Cause;

        matches!(
            err,
            ParseError::FailedReadBuffer { .. }
                | ParseError::FieldOutOfRange { .. }
                | ParseError::WMFParseError {
                    cause: Cause::FailedReadBuffer { .. },
                }
        )
    }

    /// Whether the EMF records from here on belong to the drawing of a
    /// metafile that is EMF+ Only: an EmfPlusGetDC record announces them,
    /// and the next EMF+ record ends them.
    pub fn is_emf_announced(&self) -> bool {
        self.is_emf_announced
    }

    /// Parses the EMF+ records of one EMR_COMMENT payload and folds the
    /// player through the matching [`EmfPlusPlayer`] methods. `data` is
    /// the raw comment payload including the leading `"EMF+"` identifier;
    /// a payload that does not carry that identifier leaves the player
    /// unchanged.
    ///
    /// Only the records between the first EmfPlusHeader and its
    /// EmfPlusEndOfFile are played. The header and the end of a metafile
    /// nested in between are skipped. Records whose DataSize is too small for
    /// their fields are skipped as well, except for EmfPlusHeader, which
    /// fails. Bytes at the end that are too few for a record are ignored.
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip_all,
        err(level = tracing::Level::ERROR, Display),
    ))]
    pub fn play_comment<P: EmfPlusPlayer>(
        &mut self,
        mut player: P,
        record_number: usize,
        data: &[u8],
    ) -> Result<P, PlayError> {
        if !is_emf_plus_comment(data) {
            return Ok(player);
        }

        let mut buf: &[u8] = &data[4..];

        while buf.len() >= EmfPlusRecordHeader::BYTE_SIZE {
            let (header, _) = EmfPlusRecordHeader::parse(&mut buf)?;
            let data_size = Size::from(header.data_size);
            let flags = header.flags;

            let record_type = RecordType::from_repr(header.record_type);
            let is_played = self.enter_record(record_type);

            let Some(record_type) = record_type else {
                // Unknown record type: skip its data and padding so a
                // single unknown record does not derail the stream.
                Self::skip_record(&mut buf, &header)?;

                continue;
            };

            if record_type.is_reserved() || !is_played {
                info!(?record_type, "EMF+ record is skipped");
                Self::skip_record(&mut buf, &header)?;

                continue;
            }

            // Missing fields would otherwise come from the record behind.
            let mut record_data =
                Self::advance(&mut buf, header.data_size as usize)?;
            Self::advance(&mut buf, header.padding_bytes())?;

            // Parses the matched record, logs it the way the EMF
            // converter logs each record, and folds the player through
            // the matching method. Defined here so it can reach the
            // per-iteration locals (`record_data`, `header`, ...).
            macro_rules! deliver {
                ($record:ty, $method:ident) => {{
                    let record = <$record>::parse(
                        &mut record_data,
                        record_type,
                        flags,
                        header.size,
                        data_size,
                    );
                    let Some(record) =
                        Self::skip_incomplete(record_type, record)?
                    else {
                        continue;
                    };

                    debug!(%record_number, ?record);
                    player = player.$method(record_number, record)?;
                }};
            }

            match record_type {
                // Object records are delivered pre-assembled.
                RecordType::EmfPlusObject => {
                    let object = EmfPlusObject::parse(
                        &mut record_data,
                        record_type,
                        flags,
                        header.size,
                        data_size,
                    )
                    .and_then(|record| self.assembler.push(&record));

                    if let Some(Some((object_id, object))) =
                        Self::skip_incomplete(record_type, object)?
                    {
                        debug!(%record_number, %object_id, ?object);
                        player = player.emf_plus_object(
                            record_number,
                            object_id,
                            object,
                        )?;
                    }
                }
                RecordType::EmfPlusEndOfFile => {
                    deliver!(EmfPlusEndOfFile, emf_plus_end_of_file);
                }
                RecordType::EmfPlusHeader => {
                    deliver!(EmfPlusHeader, emf_plus_header);
                }
                RecordType::EmfPlusGetDC => {
                    deliver!(EmfPlusGetDC, emf_plus_get_dc);
                }
                RecordType::EmfPlusComment => {
                    deliver!(EmfPlusComment, emf_plus_comment);
                }
                RecordType::EmfPlusSerializableObject => {
                    deliver!(
                        EmfPlusSerializableObject,
                        emf_plus_serializable_object
                    );
                }
                RecordType::EmfPlusClear => {
                    deliver!(EmfPlusClear, emf_plus_clear);
                }
                RecordType::EmfPlusDrawArc => {
                    deliver!(EmfPlusDrawArc, emf_plus_draw_arc);
                }
                RecordType::EmfPlusDrawBeziers => {
                    deliver!(EmfPlusDrawBeziers, emf_plus_draw_beziers);
                }
                RecordType::EmfPlusDrawClosedCurve => {
                    deliver!(
                        EmfPlusDrawClosedCurve,
                        emf_plus_draw_closed_curve
                    );
                }
                RecordType::EmfPlusDrawCurve => {
                    deliver!(EmfPlusDrawCurve, emf_plus_draw_curve);
                }
                RecordType::EmfPlusDrawDriverString => {
                    deliver!(
                        EmfPlusDrawDriverString,
                        emf_plus_draw_driver_string
                    );
                }
                RecordType::EmfPlusDrawEllipse => {
                    deliver!(EmfPlusDrawEllipse, emf_plus_draw_ellipse);
                }
                RecordType::EmfPlusDrawImage => {
                    deliver!(EmfPlusDrawImage, emf_plus_draw_image);
                }
                RecordType::EmfPlusDrawImagePoints => {
                    deliver!(
                        EmfPlusDrawImagePoints,
                        emf_plus_draw_image_points
                    );
                }
                RecordType::EmfPlusDrawLines => {
                    deliver!(EmfPlusDrawLines, emf_plus_draw_lines);
                }
                RecordType::EmfPlusDrawPath => {
                    deliver!(EmfPlusDrawPath, emf_plus_draw_path);
                }
                RecordType::EmfPlusDrawPie => {
                    deliver!(EmfPlusDrawPie, emf_plus_draw_pie);
                }
                RecordType::EmfPlusDrawRects => {
                    deliver!(EmfPlusDrawRects, emf_plus_draw_rects);
                }
                RecordType::EmfPlusDrawString => {
                    deliver!(EmfPlusDrawString, emf_plus_draw_string);
                }
                RecordType::EmfPlusFillClosedCurve => {
                    deliver!(
                        EmfPlusFillClosedCurve,
                        emf_plus_fill_closed_curve
                    );
                }
                RecordType::EmfPlusFillEllipse => {
                    deliver!(EmfPlusFillEllipse, emf_plus_fill_ellipse);
                }
                RecordType::EmfPlusFillPath => {
                    deliver!(EmfPlusFillPath, emf_plus_fill_path);
                }
                RecordType::EmfPlusFillPie => {
                    deliver!(EmfPlusFillPie, emf_plus_fill_pie);
                }
                RecordType::EmfPlusFillPolygon => {
                    deliver!(EmfPlusFillPolygon, emf_plus_fill_polygon);
                }
                RecordType::EmfPlusFillRects => {
                    deliver!(EmfPlusFillRects, emf_plus_fill_rects);
                }
                RecordType::EmfPlusFillRegion => {
                    deliver!(EmfPlusFillRegion, emf_plus_fill_region);
                }
                RecordType::EmfPlusSetAntiAliasMode => {
                    deliver!(
                        EmfPlusSetAntiAliasMode,
                        emf_plus_set_anti_alias_mode
                    );
                }
                RecordType::EmfPlusSetCompositingMode => {
                    deliver!(
                        EmfPlusSetCompositingMode,
                        emf_plus_set_compositing_mode
                    );
                }
                RecordType::EmfPlusSetCompositingQuality => {
                    deliver!(
                        EmfPlusSetCompositingQuality,
                        emf_plus_set_compositing_quality
                    );
                }
                RecordType::EmfPlusSetInterpolationMode => {
                    deliver!(
                        EmfPlusSetInterpolationMode,
                        emf_plus_set_interpolation_mode
                    );
                }
                RecordType::EmfPlusSetPixelOffsetMode => {
                    deliver!(
                        EmfPlusSetPixelOffsetMode,
                        emf_plus_set_pixel_offset_mode
                    );
                }
                RecordType::EmfPlusSetRenderingOrigin => {
                    deliver!(
                        EmfPlusSetRenderingOrigin,
                        emf_plus_set_rendering_origin
                    );
                }
                RecordType::EmfPlusSetTextContrast => {
                    deliver!(
                        EmfPlusSetTextContrast,
                        emf_plus_set_text_contrast
                    );
                }
                RecordType::EmfPlusSetTextRenderingHint => {
                    deliver!(
                        EmfPlusSetTextRenderingHint,
                        emf_plus_set_text_rendering_hint
                    );
                }
                RecordType::EmfPlusBeginContainer => {
                    deliver!(EmfPlusBeginContainer, emf_plus_begin_container);
                }
                RecordType::EmfPlusBeginContainerNoParams => {
                    deliver!(
                        EmfPlusBeginContainerNoParams,
                        emf_plus_begin_container_no_params
                    );
                }
                RecordType::EmfPlusEndContainer => {
                    deliver!(EmfPlusEndContainer, emf_plus_end_container);
                }
                RecordType::EmfPlusRestore => {
                    deliver!(EmfPlusRestore, emf_plus_restore);
                }
                RecordType::EmfPlusSave => {
                    deliver!(EmfPlusSave, emf_plus_save);
                }
                RecordType::EmfPlusOffsetClip => {
                    deliver!(EmfPlusOffsetClip, emf_plus_offset_clip);
                }
                RecordType::EmfPlusResetClip => {
                    deliver!(EmfPlusResetClip, emf_plus_reset_clip);
                }
                RecordType::EmfPlusSetClipPath => {
                    deliver!(EmfPlusSetClipPath, emf_plus_set_clip_path);
                }
                RecordType::EmfPlusSetClipRect => {
                    deliver!(EmfPlusSetClipRect, emf_plus_set_clip_rect);
                }
                RecordType::EmfPlusSetClipRegion => {
                    deliver!(EmfPlusSetClipRegion, emf_plus_set_clip_region);
                }
                RecordType::EmfPlusSetTSClip => {
                    deliver!(EmfPlusSetTSClip, emf_plus_set_ts_clip);
                }
                RecordType::EmfPlusSetTSGraphics => {
                    deliver!(EmfPlusSetTSGraphics, emf_plus_set_ts_graphics);
                }
                RecordType::EmfPlusMultiplyWorldTransform => {
                    deliver!(
                        EmfPlusMultiplyWorldTransform,
                        emf_plus_multiply_world_transform
                    );
                }
                RecordType::EmfPlusResetWorldTransform => {
                    deliver!(
                        EmfPlusResetWorldTransform,
                        emf_plus_reset_world_transform
                    );
                }
                RecordType::EmfPlusRotateWorldTransform => {
                    deliver!(
                        EmfPlusRotateWorldTransform,
                        emf_plus_rotate_world_transform
                    );
                }
                RecordType::EmfPlusScaleWorldTransform => {
                    deliver!(
                        EmfPlusScaleWorldTransform,
                        emf_plus_scale_world_transform
                    );
                }
                RecordType::EmfPlusSetPageTransform => {
                    deliver!(
                        EmfPlusSetPageTransform,
                        emf_plus_set_page_transform
                    );
                }
                RecordType::EmfPlusSetWorldTransform => {
                    deliver!(
                        EmfPlusSetWorldTransform,
                        emf_plus_set_world_transform
                    );
                }
                RecordType::EmfPlusTranslateWorldTransform => {
                    deliver!(
                        EmfPlusTranslateWorldTransform,
                        emf_plus_translate_world_transform
                    );
                }
                // Reserved record types are skipped above via
                // `is_reserved()`. Reaching here means that guard and this
                // arm have drifted apart; fail the record rather than
                // panicking on input a caller cannot control.
                RecordType::EmfPlusMultiFormatStart
                | RecordType::EmfPlusMultiFormatSection
                | RecordType::EmfPlusMultiFormatEnd
                | RecordType::EmfPlusStrokeFillPath => {
                    return Err(PlayError::invalid_record(alloc::format!(
                        "reserved EMF+ record type reached dispatch: {:#06X}",
                        header.record_type,
                    )));
                }
            }

            if self.has_ended {
                break;
            }
        }

        Ok(player)
    }

    /// Returns what was parsed of a record, or `None` for a record to skip.
    ///
    /// GDI+ ignores a record that lacks some of its data and continues with
    /// the next one. An object that lacks some leaves the former one in its
    /// place. The header has to tell what kind of metafile this is.
    fn skip_incomplete<T>(
        record_type: RecordType,
        parsed: Result<T, ParseError>,
    ) -> Result<Option<T>, PlayError> {
        match parsed {
            Err(err)
                if record_type != RecordType::EmfPlusHeader
                    && Self::is_data_missing(&err) =>
            {
                info!(
                    ?record_type,
                    %err,
                    "EMF+ record without all of its data is skipped",
                );

                Ok(None)
            }
            parsed => Ok(Some(parsed?)),
        }
    }

    /// Skips a record that is not played, consuming its data and alignment
    /// padding in one step.
    fn skip_record(
        buf: &mut &[u8],
        header: &EmfPlusRecordHeader,
    ) -> Result<(), PlayError> {
        Self::advance(
            buf,
            header.size as usize - EmfPlusRecordHeader::BYTE_SIZE,
        )?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use alloc::{string::String, vec, vec::Vec};

    use super::*;

    /// A player that records the tag of each EMF+ record it receives, to
    /// assert the dispatcher routes and orders records correctly.
    #[derive(Default)]
    struct Recorder {
        events: Vec<String>,
    }

    impl EmfPlusPlayer for Recorder {
        fn emf_plus_header(
            mut self,
            _record_number: usize,
            record: EmfPlusHeader,
        ) -> Result<Self, PlayError> {
            self.events.push(alloc::format!("header:dual={}", record.dual));

            Ok(self)
        }

        fn emf_plus_object(
            mut self,
            _record_number: usize,
            object_id: u8,
            _object: EmfPlusObjectData,
        ) -> Result<Self, PlayError> {
            self.events.push(alloc::format!("object:{object_id}"));

            Ok(self)
        }

        fn emf_plus_clear(
            mut self,
            _record_number: usize,
            _record: EmfPlusClear,
        ) -> Result<Self, PlayError> {
            self.events.push("clear".into());

            Ok(self)
        }

        fn emf_plus_end_of_file(
            mut self,
            _record_number: usize,
            _record: EmfPlusEndOfFile,
        ) -> Result<Self, PlayError> {
            self.events.push("end_of_file".into());

            Ok(self)
        }
    }

    fn record(record_type: u16, flags: u16, data: &[u8]) -> Vec<u8> {
        let data_size = u32::try_from(data.len()).unwrap();
        // Records are 32-bit aligned; DataSize covers the payload while
        // Size includes the trailing alignment padding.
        let mut payload = data.to_vec();
        while payload.len() % 4 != 0 {
            payload.push(0);
        }

        let size = u32::try_from(12 + payload.len()).unwrap();
        let mut out = vec![];
        out.extend(record_type.to_le_bytes());
        out.extend(flags.to_le_bytes());
        out.extend(size.to_le_bytes());
        out.extend(data_size.to_le_bytes());
        out.extend(payload);
        out
    }

    fn header_data() -> Vec<u8> {
        let mut data = vec![];
        data.extend(0xDBC0_1002_u32.to_le_bytes());
        data.extend(0_u32.to_le_bytes());
        data.extend(96_u32.to_le_bytes());
        data.extend(96_u32.to_le_bytes());
        data
    }

    /// A minimal EmfPlusImage carrying compressed (raw passthrough)
    /// content, easy to split into continued-object fragments.
    fn image_object(payload: &[u8]) -> Vec<u8> {
        let mut data = vec![];
        data.extend(0xDBC0_1002_u32.to_le_bytes());
        data.extend(1_u32.to_le_bytes()); // ImageDataTypeBitmap
        data.extend(0_i32.to_le_bytes()); // Width
        data.extend(0_i32.to_le_bytes()); // Height
        data.extend(0_i32.to_le_bytes()); // Stride
        data.extend(0_u32.to_le_bytes()); // PixelFormat
        data.extend(1_u32.to_le_bytes()); // BitmapDataTypeCompressed
        data.extend(payload);
        data
    }

    #[test]
    fn routes_records_and_stops_at_end_of_file() {
        let mut data = b"EMF+".to_vec();
        data.extend(record(0x4001, 0, &header_data()));
        data.extend(record(0x4009, 0, &0_u32.to_le_bytes())); // Clear
        data.extend(record(0x4002, 0, &[])); // EndOfFile
        // A record after EndOfFile must not be dispatched.
        data.extend(record(0x4009, 0, &0_u32.to_le_bytes()));

        let mut dispatcher = EmfPlusDispatcher::new();
        let player =
            dispatcher.play_comment(Recorder::default(), 7, &data).unwrap();

        assert_eq!(player.events, [
            "header:dual=false",
            "clear",
            "end_of_file",
        ]);
    }

    #[test]
    fn skips_unknown_record_types() {
        let mut data = b"EMF+".to_vec();
        data.extend(record(0x4001, 0, &header_data()));
        data.extend(record(0x40FF, 0x1234, &[0_u8; 4])); // unknown
        data.extend(record(0x4009, 0, &0_u32.to_le_bytes())); // Clear

        let mut dispatcher = EmfPlusDispatcher::new();
        let player =
            dispatcher.play_comment(Recorder::default(), 1, &data).unwrap();

        assert_eq!(player.events, ["header:dual=false", "clear"]);
    }

    #[test]
    fn delivers_continued_objects_once_assembled() {
        let whole = image_object(b"0123456789");
        let total = u32::try_from(whole.len()).unwrap();

        // The second half could be taken for an object of its own, but not
        // the 10 bytes behind the fields.
        for split in [whole.len() / 2, 28] {
            let (first, second) = whole.split_at(split);

            let mut fragment_1 = total.to_le_bytes().to_vec();
            fragment_1.extend_from_slice(first);
            let mut fragment_2 = total.to_le_bytes().to_vec();
            fragment_2.extend_from_slice(second);

            let mut data = b"EMF+".to_vec();
            data.extend(record(0x4001, 0, &header_data()));
            // ObjectType image (5) in bits 8-14, ObjectId 4 in the low byte;
            // the C flag (0x8000) marks the non-final fragment.
            data.extend(record(0x4008, 0x8000 | (5 << 8) | 4, &fragment_1));
            data.extend(record(0x4008, (5 << 8) | 4, &fragment_2));

            let mut dispatcher = EmfPlusDispatcher::new();
            let player = dispatcher
                .play_comment(Recorder::default(), 1, &data)
                .unwrap_or_else(|err| panic!("split at {split}: {err}"));

            assert_eq!(
                player.events,
                ["header:dual=false", "object:4"],
                "split at {split}",
            );
        }
    }

    #[test]
    fn plays_only_what_lies_between_header_and_end_of_file() {
        let header = || record(0x4001, 0, &header_data());
        let dual_header = || record(0x4001, 1, &header_data());
        let clear = || record(0x4009, 0, &0_u32.to_le_bytes());
        let end = || record(0x4002, 0, &[]);

        // (description, records of each comment, expected events)
        let cases = [
            ("No header", vec![vec![clear(), end(), clear()]], &[][..]),
            (
                "Records before the header",
                vec![vec![clear(), header(), clear()]],
                &["header:dual=false", "clear"],
            ),
            (
                "Records in the comments after the end",
                vec![vec![header(), end()], vec![clear()], vec![
                    dual_header(),
                    clear(),
                ]],
                &["header:dual=false", "end_of_file"],
            ),
            (
                "Bytes after the end that are too few for a record",
                vec![vec![header(), end(), vec![0; 4]]],
                &["header:dual=false", "end_of_file"],
            ),
            (
                "A nested metafile",
                vec![vec![header(), clear(), dual_header()], vec![
                    clear(),
                    end(),
                    clear(),
                    end(),
                    clear(),
                ]],
                &[
                    "header:dual=false",
                    "clear",
                    "clear",
                    "clear",
                    "end_of_file",
                ],
            ),
        ];

        for (desc, comments, expected) in cases {
            let mut dispatcher = EmfPlusDispatcher::new();
            let mut player = Recorder::default();

            for records in comments {
                let data = [b"EMF+".to_vec(), records.concat()].concat();
                player = dispatcher.play_comment(player, 1, &data).unwrap();
            }

            assert_eq!(player.events, expected, "{desc}");
        }
    }

    #[test]
    fn records_that_are_cut_off_are_rejected() {
        let header = || record(0x4001, 0, &header_data());
        let clear = || record(0x4009, 0, &0_u32.to_le_bytes());
        let unknown = || record(0x40FF, 0, &[0; 4]);
        let padded = || record(0x4009, 0, &[0; 5]);
        let short = || record(0x4009, 0, &[0; 3]);

        // (description, records, number of bytes missing at the end)
        let cases = [
            ("An unknown record", [header(), unknown()].concat(), 4),
            ("A record before the header", clear(), 4),
            ("The padding of a record", [header(), padded()].concat(), 3),
            // It would be skipped if it were not cut off.
            (
                "The padding of a record that lacks data",
                [header(), short()].concat(),
                1,
            ),
        ];

        for (desc, records, missing) in cases {
            let play = |records: &[u8]| {
                EmfPlusDispatcher::new().play_comment(
                    Recorder::default(),
                    1,
                    &[b"EMF+", records].concat(),
                )
            };

            assert!(play(&records).is_ok(), "{desc}");
            assert!(
                play(&records[..records.len() - missing]).is_err(),
                "{desc}, cut off",
            );
        }
    }

    #[test]
    fn records_that_lack_data_are_skipped() {
        const TOO_MANY: u32 = 16 * 1024 * 1024 + 1;

        let of_words = |record_type, words: &[u32]| {
            let data: Vec<_> =
                words.iter().flat_map(|v| v.to_le_bytes()).collect();
            record(record_type, 0, &data)
        };
        let effect = |guid: [u32; 4], buffer_size, buffer| {
            of_words(0x4038, &[&guid[..], &[buffer_size, buffer]].concat())
        };
        let blur = [0x633C_80A4, 0x482B_1843, 0x28BE_F29E, 0xD4FD_C534];
        let red_eye = [0x74D2_9D05, 0x4266_69A4, 0xC53C_4995, 0x32B6_3628];
        // ObjectType in bits 8-14, and the C flag of a continued object.
        let object = |flags: u16, words: &[u32]| {
            let data: Vec<_> =
                words.iter().flat_map(|v| v.to_le_bytes()).collect();
            record(0x4008, flags, &data)
        };
        let version = 0xDBC0_1002;

        // (description, record)
        let cases = [
            ("An object without data", object(5 << 8, &[])),
            // The transform that the flags of the brush announce.
            ("A brush that is cut short", object(1 << 8, &[version, 2, 2])),
            // The image of a metafile, which claims to hold 5 bytes.
            (
                "An image beyond the object",
                object(5 << 8, &[version, 2, 3, 5, 0]),
            ),
            (
                "A part of an object without its size",
                record(0x4008, 0x8000 | (5 << 8), &[0; 3]),
            ),
            (
                "An object beyond the limit",
                object(0x8000 | (5 << 8), &[u32::MAX, version]),
            ),
            (
                "An object without one of its parts",
                [
                    object(0x8000 | (5 << 8), &[12, version]),
                    object(5 << 8, &[12, 0]),
                ]
                .concat(),
            ),
            (
                "A continued object whose declared size is too small",
                object(0x8000 | (5 << 8), &[4, version]),
            ),
            // The next record could pass for its rectangle.
            ("EmfPlusSetClipRect", record(0x4032, 0, &[])),
            ("EmfPlusSetPageTransform", record(0x4030, 1, &[])),
            ("EmfPlusClear", record(0x4009, 0, &[0; 3])),
            // The length or the count in the others exceeds the data.
            ("EmfPlusDrawLines", record(0x400D, 0, &[2, 0, 0, 0, 1, 0])),
            ("Points beyond the limit", of_words(0x400D, &[TOO_MANY])),
            ("Rectangles beyond the limit", of_words(0x400A, &[0, TOO_MANY])),
            ("EmfPlusDrawString", of_words(0x401C, &[0, 0, 5, 0, 0, 0, 0, 0])),
            ("EmfPlusDrawDriverString", of_words(0x4036, &[0, 0, 0, 2, 0])),
            (
                "Glyphs beyond the limit",
                of_words(0x4036, &[0, 0, 0, TOO_MANY, 0]),
            ),
            ("EmfPlusSerializableObject", effect(blur, 8, 0)),
            ("An effect without its areas", effect(red_eye, 4, 1)),
        ];

        for (desc, short) in cases {
            let data = [
                b"EMF+".to_vec(),
                record(0x4001, 0, &header_data()),
                short,
                record(0x4009, 0, &0_u32.to_le_bytes()),
            ]
            .concat();
            let player = EmfPlusDispatcher::new()
                .play_comment(Recorder::default(), 1, &data)
                .unwrap_or_else(|err| panic!("{desc}: {err}"));

            assert_eq!(player.events, ["header:dual=false", "clear"], "{desc}");
        }
    }

    #[test]
    fn bytes_that_are_too_few_for_a_record_are_ignored() {
        let header = record(0x4001, 0, &header_data());
        let clear = record(0x4009, 0, &0_u32.to_le_bytes());

        for len in [1, 4, 11] {
            // The start of a record, which the next comment does not continue.
            let rest = &clear[..len];
            let mut dispatcher = EmfPlusDispatcher::new();
            let mut player = Recorder::default();

            for records in [&[&header, rest].concat(), &clear] {
                player = dispatcher
                    .play_comment(player, 1, &[b"EMF+", &records[..]].concat())
                    .unwrap_or_else(|err| panic!("{len} bytes: {err}"));
            }

            assert_eq!(
                player.events,
                ["header:dual=false", "clear"],
                "{len} bytes",
            );
        }
    }

    #[test]
    fn broken_records_are_rejected() {
        let header = || record(0x4001, 0, &header_data());
        // The highest contrast is 12.
        let mut graphics = [0; 36];
        graphics[8] = 13;

        // (description, records)
        let cases = [
            (
                "A header that lacks data",
                record(0x4001, 0, &header_data()[..12]),
            ),
            (
                "An unknown unit of the page",
                [header(), record(0x4030, 0xFF, &1.0_f32.to_le_bytes())]
                    .concat(),
            ),
            (
                "A contrast out of range",
                [header(), record(0x4039, 0, &graphics)].concat(),
            ),
            (
                "An object beyond the table",
                [header(), record(0x4008, (5 << 8) | 64, &image_object(b""))]
                    .concat(),
            ),
            (
                "An object of no type",
                [header(), record(0x4008, 0, &image_object(b""))].concat(),
            ),
            (
                "A size of a record that is too small",
                [header(), vec![0; 12]].concat(),
            ),
        ];

        for (desc, records) in cases {
            let data = [b"EMF+".to_vec(), records].concat();
            let result = EmfPlusDispatcher::new().play_comment(
                Recorder::default(),
                1,
                &data,
            );

            assert!(result.is_err(), "{desc}");
        }
    }

    #[test]
    fn the_highest_contrast_and_object_id_are_accepted() {
        let mut graphics = [0; 36];
        graphics[8] = 12;
        let data = [
            b"EMF+".to_vec(),
            record(0x4001, 0, &header_data()),
            record(0x4039, 0, &graphics),
            record(0x4008, (5 << 8) | 63, &image_object(b"")),
        ]
        .concat();

        let player = EmfPlusDispatcher::new()
            .play_comment(Recorder::default(), 1, &data)
            .unwrap();

        assert_eq!(player.events, ["header:dual=false", "object:63"]);
    }

    #[test]
    fn drops_a_continued_object_that_other_records_interrupt() {
        let whole = image_object(b"0123456789");
        let total = u32::try_from(whole.len()).unwrap().to_le_bytes();
        let first = [&total[..], &whole[..20]].concat();
        // Complete on its own. As the end of the interrupted object, it
        // would be rejected.
        let last = record(0x4008, (5 << 8) | 4, &whole);
        let rest =
            record(0x4008, (5 << 8) | 4, &[&total[..], &whole[20..]].concat());
        let clear = record(0x4009, 0, &0_u32.to_le_bytes());
        let interruptions = [
            ("a known record", clear.clone()),
            ("an unknown record", record(0x40FF, 0, &[])),
            ("the rest behind another record", [clear, rest].concat()),
        ];

        for (desc, interruption) in interruptions {
            let data = [
                b"EMF+".to_vec(),
                record(0x4001, 0, &header_data()),
                record(0x4008, 0x8000 | (5 << 8) | 4, &first),
                interruption,
                last.clone(),
            ]
            .concat();
            let player = EmfPlusDispatcher::new()
                .play_comment(Recorder::default(), 1, &data)
                .unwrap_or_else(|err| panic!("{desc}: {err}"));

            assert_eq!(
                player.events.last().map(String::as_str),
                Some("object:4"),
                "{desc}",
            );
            assert_eq!(
                player.events.iter().filter(|v| *v == "object:4").count(),
                1,
                "{desc}",
            );
        }
    }

    #[test]
    fn announces_emf_records_until_the_next_emf_plus_record() {
        let get_dc = || record(0x4004, 0, &[]);
        let clear = || record(0x4009, 0, &0_u32.to_le_bytes());
        let header = || record(0x4001, 0, &header_data());
        let cases = [
            ("Nothing", vec![], false),
            ("Without a header", vec![get_dc()], false),
            ("After the header", vec![header()], false),
            ("After EmfPlusGetDC", vec![header(), get_dc()], true),
            ("After a later record", vec![header(), get_dc(), clear()], false),
        ];

        for (desc, records, expected) in cases {
            let mut dispatcher = EmfPlusDispatcher::new();
            let data = [b"EMF+".to_vec(), records.concat()].concat();
            dispatcher.play_comment(Recorder::default(), 1, &data).unwrap();

            assert_eq!(dispatcher.is_emf_announced(), expected, "{desc}");
        }
    }

    #[test]
    fn ignores_non_emf_plus_comments() {
        let mut dispatcher = EmfPlusDispatcher::new();
        let player = dispatcher
            .play_comment(Recorder::default(), 1, b"GDIC\x00\x00\x00\x00")
            .unwrap();

        assert!(player.events.is_empty());
    }
}
