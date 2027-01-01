mod emf_plus;
mod playback_device_context;
mod player;

pub use self::{emf_plus::*, player::*};
use crate::{imports::*, parser::*};

#[cfg(feature = "svg")]
mod svg;

#[cfg(feature = "svg")]
pub use self::svg::*;

#[derive(Clone, Debug, snafu::prelude::Snafu)]
pub enum ConvertError {
    #[snafu(display("parse error: {source}"))]
    ParseError { source: ParseError },
    #[snafu(display("play error: {source}"))]
    PlayError { source: crate::converter::PlayError },
    #[snafu(display("WMF convert error: {source}"))]
    WMFConvertError { source: wmf_core::converter::ConvertError },
    #[snafu(display("I/O error: {cause}"))]
    IoError { cause: String },
}

impl From<ParseError> for ConvertError {
    fn from(source: ParseError) -> Self {
        Self::ParseError { source }
    }
}

impl From<crate::converter::PlayError> for ConvertError {
    fn from(source: crate::converter::PlayError) -> Self {
        Self::PlayError { source }
    }
}

/// Parses the EMF records in `buffer` and renders them with `player`,
/// returning the bytes produced by [`Player::generate`].
///
/// This is the primary entry point of the crate. A conversion consumes
/// the buffer and both players, so there is no state worth holding
/// between calls; this function replaces the
/// [`EMFConverter::new`] + [`EMFConverter::run`] two-step dance for the
/// common one-shot case.
///
/// `wmf_player` is only invoked when the input turns out to be a WMF
/// file rather than EMF.
///
/// When the `svg` feature is enabled, [`convert_to_svg`] is a shorthand
/// that renders with the SVG players built into this crate and
/// [`wmf_core`].
pub fn convert<B, P, WP>(
    buffer: B,
    player: P,
    wmf_player: WP,
) -> Result<Vec<u8>, ConvertError>
where
    B: crate::Read,
    P: crate::converter::Player,
    WP: wmf_core::converter::Player,
{
    EMFConverter::new(buffer, player, wmf_player).run()
}

pub struct EMFConverter<B, P, WP> {
    buffer: B,
    player: P,
    wmf_player: WP,
}

impl<B, P, WP> EMFConverter<B, P, WP> {
    pub fn new(buffer: B, player: P, wmf_player: WP) -> Self {
        Self { buffer, player, wmf_player }
    }
}

impl<B, P, WP> EMFConverter<B, P, WP>
where
    B: crate::Read,
    P: crate::converter::Player,
    WP: wmf_core::converter::Player,
{
    /// Whether a record of the type `record_type` creates an object, whose
    /// index is the first of its fields.
    const fn creates_object(record_type: RecordType) -> bool {
        matches!(
            record_type,
            RecordType::EMR_CREATEBRUSHINDIRECT
                | RecordType::EMR_CREATECOLORSPACE
                | RecordType::EMR_CREATECOLORSPACEW
                | RecordType::EMR_CREATEDIBPATTERNBRUSHPT
                | RecordType::EMR_CREATEMONOBRUSH
                | RecordType::EMR_CREATEPALETTE
                | RecordType::EMR_CREATEPEN
                | RecordType::EMR_EXTCREATEFONTINDIRECTW
                | RecordType::EMR_EXTCREATEPEN
        )
    }

    /// Empties the entry of the object table for the object that `record`
    /// would create, whose fields start with its index. GDI does the same
    /// when it fails to create the object.
    fn delete_uncreated(
        player: P,
        record_number: usize,
        record: &[u8],
        size: Size,
    ) -> Result<P, ConvertError> {
        let in_object =
            crate::parser::records::read_field(&mut &record[..], &mut 0_usize)?;
        let record = EMR_DELETEOBJECT {
            record_type: RecordType::EMR_DELETEOBJECT,
            size,
            in_object,
        };

        Ok(player.delete_object(record_number, record)?)
    }

    /// Whether a player receives the records of the type `record_type` even
    /// while it skips the EMF records.
    ///
    /// The object table has to stay complete, as an object is not bound to the
    /// part of the metafile that creates it: selecting an object that is
    /// missing would leave the former one in its place.
    const fn is_always_played(record_type: RecordType) -> bool {
        Self::creates_object(record_type)
            || matches!(
                record_type,
                RecordType::EMR_COMMENT
                    | RecordType::EMR_EOF
                    | RecordType::EMR_COLORCORRECTPALETTE
                    | RecordType::EMR_DELETECOLORSPACE
                    | RecordType::EMR_DELETEOBJECT
                    | RecordType::EMR_RESIZEPALETTE
                    | RecordType::EMR_SETPALETTEENTRIES
            )
    }

    /// Whether GDI ignores a record of the type `record_type` that fails with
    /// `err`, or fails to create its object. It does so for a value that it
    /// does not know or accept, and plays the next record. A record that lacks
    /// some of its data is broken instead.
    fn is_ignored(record_type: RecordType, err: &ParseError) -> bool {
        use wmf_core::parser::ParseError as Cause;

        match err {
            ParseError::FieldOutOfInclusiveRange { .. }
            | ParseError::ForbiddenField { .. }
            | ParseError::NotSupported { .. }
            | ParseError::UnexpectedEnumValue { .. } => true,
            ParseError::WMFParseError { cause } => {
                matches!(
                    cause,
                    Cause::MismatchedField { .. }
                        | Cause::UnexpectedEnumValue { .. }
                )
                // The name of a file is no valid text.
                || matches!(
                    (record_type, cause),
                    (
                        RecordType::EMR_CREATECOLORSPACEW,
                        Cause::UnexpectedPattern { .. }
                    )
                )
                // The header of a DIB is invalid or cut short.
                || matches!(
                    record_type,
                    RecordType::EMR_CREATEDIBPATTERNBRUSHPT
                        | RecordType::EMR_CREATEMONOBRUSH
                )
            }
            // The state to restore is not one of those that are saved.
            ParseError::UnexpectedPattern { .. } => {
                matches!(record_type, RecordType::EMR_RESTOREDC)
            }
            ParseError::FieldOutOfRange { .. } => matches!(
                record_type,
                RecordType::EMR_RESIZEPALETTE
                    | RecordType::EMR_SETCOLORADJUSTMENT
            ),
            // The size of the object is unknown, and not the one of the record.
            ParseError::MismatchedField { field, .. } => {
                *field == "size (ColorAdjustment)"
            }
            _ => false,
        }
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip_all,
        err(level = tracing::Level::ERROR, Display),
    ))]
    pub fn run(self) -> Result<Vec<u8>, ConvertError> {
        use crate::parser::records::read_field;

        let Self { mut buffer, mut player, wmf_player } = self;

        let buffer = {
            let mut buf = vec![];
            let mut chunk = vec![0; 8192];

            // Only a read of zero bytes marks the end of the input. A
            // reader may return less than requested at any time.
            loop {
                let read = buffer.read(&mut chunk).map_err(|err| {
                    ConvertError::IoError { cause: format!("{err:?}") }
                })?;

                if read == 0 {
                    break;
                }

                buf.extend_from_slice(&chunk[..read]);
            }

            buf
        };

        // `RecordType::parse` reads exactly 4 bytes and reports a short
        // read as an error, so the buffer is passed as-is; slicing
        // `buffer[0..4]` here would panic on inputs shorter than 4
        // bytes.
        let mut b = buffer.as_slice();

        match RecordType::parse(&mut b) {
            Ok((RecordType::EMR_HEADER, _)) => {}
            Ok((record_type, _)) => {
                return Err(ConvertError::ParseError {
                    source: ParseError::UnexpectedPattern {
                        cause: format!(
                            "First 4 byte of file is expected {:010X}, but \
                             parsed value is {:010X}({record_type:?})",
                            RecordType::EMR_HEADER as u32,
                            record_type as u32,
                        )
                        .into(),
                    },
                });
            }
            Err(_) => {
                info!("This file may be WMF. Try to convert as WMF.");

                let wmf_converter = wmf_core::converter::WMFConverter::new(
                    buffer.as_slice(),
                    wmf_player,
                );

                return wmf_converter.run().map_err(|source| {
                    ConvertError::WMFConvertError { source }
                });
            }
        }

        // Like every other record, the header cannot read past its own size,
        // which `b` has reached.
        let size = Size::parse(read_field(&mut b, &mut 0_usize)?)?;
        let (mut header, mut rest) =
            buffer.split_at(size.byte_count().min(buffer.len()));
        let buf = &mut rest;
        let header = EMR_HEADER::parse(&mut header)?;
        let mut record_number = 0;

        debug!(%record_number, ?header);
        player = player.header(record_number, header)?;

        loop {
            record_number += 1;

            // Track header bytes via a stand-alone counter; the record
            // payload uses its own `Size` tracker created below.
            let mut header_bytes: usize = 0;
            let record_type: u32 = read_field(buf, &mut header_bytes)?;
            let size_raw = read_field(buf, &mut header_bytes)?;

            // Reject malformed/oversized record sizes up front. Without
            // this guard `byte_count()` and `remaining_bytes()` consumers
            // could be steered toward huge allocations.
            let mut size = Size::parse(size_raw)?;
            size.consume(header_bytes);

            if size.byte_count() == 0 {
                debug!(%size, "skip parsing zero-sized record");

                continue;
            }

            // The size counts the type and itself. No parser would notice
            // that they do not fit when the record is skipped.
            if size.is_overrun() {
                return Err(ConvertError::ParseError {
                    source: ParseError::UnexpectedPattern {
                        cause: format!(
                            "The size of a record must be at least \
                             {header_bytes} bytes. But parsed value is \
                             `{size}`",
                        )
                        .into(),
                    },
                });
            }

            // A record cannot read past its own size: its missing fields
            // would come from the record behind it, which then starts in
            // the wrong place.
            let (record, rest) =
                buf.split_at(size.remaining_bytes().min(buf.len()));
            *buf = rest;
            let buf = &mut &record[..];

            // GDI also ignores the records that it does not recognize.
            let Some(record_type) = RecordType::from_repr(record_type) else {
                info!(
                    %record_number,
                    record_type = %format_args!("{record_type:#010X}"),
                    "a record of an unknown type is skipped",
                );

                continue;
            };

            if player.skips_emf_records()
                && !Self::is_always_played(record_type)
            {
                debug!(%record_number, ?record_type, "skip an EMF record");

                continue;
            }

            // Parses the record and hands it to the method of the player.
            macro_rules! deliver {
                ($record:ident, $method:ident) => {{
                    let record = match $record::parse(buf, record_type, size) {
                        Err(err) if Self::is_ignored(record_type, &err) => {
                            info!(
                                %record_number,
                                ?record_type,
                                %err,
                                "a record that GDI ignores is skipped",
                            );

                            if Self::creates_object(record_type) {
                                player = Self::delete_uncreated(
                                    player,
                                    record_number,
                                    record,
                                    size,
                                )?;
                            }

                            continue;
                        }
                        parsed => parsed?,
                    };

                    debug!(%record_number, ?record);
                    player = player.$method(record_number, record)?;
                }};
            }

            match record_type {
                // bitmap record
                RecordType::EMR_ALPHABLEND => {
                    deliver!(EMR_ALPHABLEND, alpha_blend);
                }
                RecordType::EMR_BITBLT => {
                    deliver!(EMR_BITBLT, bit_blt);
                }
                RecordType::EMR_MASKBLT => {
                    deliver!(EMR_MASKBLT, mask_blt);
                }
                RecordType::EMR_PLGBLT => {
                    deliver!(EMR_PLGBLT, plg_blt);
                }
                RecordType::EMR_SETDIBITSTODEVICE => {
                    deliver!(EMR_SETDIBITSTODEVICE, set_dibits_to_device);
                }
                RecordType::EMR_STRETCHBLT => {
                    deliver!(EMR_STRETCHBLT, stretch_blt);
                }
                RecordType::EMR_STRETCHDIBITS => {
                    deliver!(EMR_STRETCHDIBITS, stretch_dibits);
                }
                RecordType::EMR_TRANSPARENTBLT => {
                    deliver!(EMR_TRANSPARENTBLT, transparent_blt);
                }
                // clipping record
                RecordType::EMR_EXCLUDECLIPRECT => {
                    deliver!(EMR_EXCLUDECLIPRECT, exclude_clip_rect);
                }
                RecordType::EMR_EXTSELECTCLIPRGN => {
                    deliver!(EMR_EXTSELECTCLIPRGN, ext_select_clip_rgn);
                }
                RecordType::EMR_INTERSECTCLIPRECT => {
                    deliver!(EMR_INTERSECTCLIPRECT, intersect_clip_rect);
                }
                RecordType::EMR_OFFSETCLIPRGN => {
                    deliver!(EMR_OFFSETCLIPRGN, offset_clip_rgn);
                }
                RecordType::EMR_SELECTCLIPPATH => {
                    deliver!(EMR_SELECTCLIPPATH, select_clip_path);
                }
                RecordType::EMR_SETMETARGN => {
                    deliver!(EMR_SETMETARGN, set_meta_rgn);
                }
                // comment record
                RecordType::EMR_COMMENT => {
                    deliver!(EMR_COMMENT, comment);
                }
                // control record
                RecordType::EMR_EOF => {
                    deliver!(EMR_EOF, eof);
                    break;
                }
                RecordType::EMR_HEADER => {
                    // The first record is the header of the metafile. A
                    // further one is skipped along with its content.
                }
                // drawing record
                RecordType::EMR_ANGLEARC => {
                    deliver!(EMR_ANGLEARC, angle_arc);
                }
                RecordType::EMR_ARC => {
                    deliver!(EMR_ARC, arc);
                }
                RecordType::EMR_ARCTO => {
                    deliver!(EMR_ARCTO, arc_to);
                }
                RecordType::EMR_CHORD => {
                    deliver!(EMR_CHORD, chord);
                }
                RecordType::EMR_ELLIPSE => {
                    deliver!(EMR_ELLIPSE, ellipse);
                }
                RecordType::EMR_EXTFLOODFILL => {
                    deliver!(EMR_EXTFLOODFILL, ext_flood_fill);
                }
                RecordType::EMR_EXTTEXTOUTA => {
                    deliver!(EMR_EXTTEXTOUTA, ext_text_out_a);
                }
                RecordType::EMR_EXTTEXTOUTW => {
                    deliver!(EMR_EXTTEXTOUTW, ext_text_out_w);
                }
                RecordType::EMR_FILLPATH => {
                    deliver!(EMR_FILLPATH, fill_path);
                }
                RecordType::EMR_FILLRGN => {
                    deliver!(EMR_FILLRGN, fill_rgn);
                }
                RecordType::EMR_FRAMERGN => {
                    deliver!(EMR_FRAMERGN, frame_rgn);
                }
                RecordType::EMR_GRADIENTFILL => {
                    deliver!(EMR_GRADIENTFILL, gradient_fill);
                }
                RecordType::EMR_LINETO => {
                    deliver!(EMR_LINETO, line_to);
                }
                RecordType::EMR_PAINTRGN => {
                    deliver!(EMR_PAINTRGN, paint_rgn);
                }
                RecordType::EMR_PIE => {
                    deliver!(EMR_PIE, pie);
                }
                RecordType::EMR_POLYBEZIER => {
                    deliver!(EMR_POLYBEZIER, poly_bezier);
                }
                RecordType::EMR_POLYBEZIER16 => {
                    deliver!(EMR_POLYBEZIER16, poly_bezier_16);
                }
                RecordType::EMR_POLYBEZIERTO => {
                    deliver!(EMR_POLYBEZIERTO, poly_bezier_to);
                }
                RecordType::EMR_POLYBEZIERTO16 => {
                    deliver!(EMR_POLYBEZIERTO16, poly_bezier_to_16);
                }
                RecordType::EMR_POLYDRAW => {
                    deliver!(EMR_POLYDRAW, poly_draw);
                }
                RecordType::EMR_POLYDRAW16 => {
                    deliver!(EMR_POLYDRAW16, poly_draw_16);
                }
                RecordType::EMR_POLYPOLYGON => {
                    deliver!(EMR_POLYPOLYGON, poly_polygon);
                }
                RecordType::EMR_POLYPOLYGON16 => {
                    deliver!(EMR_POLYPOLYGON16, poly_polygon_16);
                }
                RecordType::EMR_POLYPOLYLINE => {
                    deliver!(EMR_POLYPOLYLINE, poly_polyline);
                }
                RecordType::EMR_POLYPOLYLINE16 => {
                    deliver!(EMR_POLYPOLYLINE16, poly_polyline_16);
                }
                RecordType::EMR_POLYTEXTOUTA => {
                    deliver!(EMR_POLYTEXTOUTA, poly_text_out_a);
                }
                RecordType::EMR_POLYTEXTOUTW => {
                    deliver!(EMR_POLYTEXTOUTW, poly_text_out_w);
                }
                RecordType::EMR_POLYGON => {
                    deliver!(EMR_POLYGON, polygon);
                }
                RecordType::EMR_POLYGON16 => {
                    deliver!(EMR_POLYGON16, polygon_16);
                }
                RecordType::EMR_POLYLINE => {
                    deliver!(EMR_POLYLINE, polyline);
                }
                RecordType::EMR_POLYLINE16 => {
                    deliver!(EMR_POLYLINE16, polyline_16);
                }
                RecordType::EMR_POLYLINETO => {
                    deliver!(EMR_POLYLINETO, polyline_to);
                }
                RecordType::EMR_POLYLINETO16 => {
                    deliver!(EMR_POLYLINETO16, polyline_to_16);
                }
                RecordType::EMR_RECTANGLE => {
                    deliver!(EMR_RECTANGLE, rectangle);
                }
                RecordType::EMR_ROUNDRECT => {
                    deliver!(EMR_ROUNDRECT, round_rect);
                }
                RecordType::EMR_SETPIXELV => {
                    deliver!(EMR_SETPIXELV, set_pixel_v);
                }
                RecordType::EMR_SMALLTEXTOUT => {
                    deliver!(EMR_SMALLTEXTOUT, small_text_out);
                }
                RecordType::EMR_STROKEANDFILLPATH => {
                    deliver!(EMR_STROKEANDFILLPATH, stroke_and_fill_path);
                }
                RecordType::EMR_STROKEPATH => {
                    deliver!(EMR_STROKEPATH, stroke_path);
                }
                // escape record
                RecordType::EMR_DRAWESCAPE => {
                    deliver!(EMR_DRAWESCAPE, draw_escape);
                }
                RecordType::EMR_EXTESCAPE => {
                    deliver!(EMR_EXTESCAPE, ext_escape);
                }
                RecordType::EMR_NAMEDESCAPE => {
                    deliver!(EMR_NAMEDESCAPE, named_escape);
                }
                // object creation record
                RecordType::EMR_CREATEBRUSHINDIRECT => {
                    deliver!(EMR_CREATEBRUSHINDIRECT, create_brush_indirect);
                }
                RecordType::EMR_CREATECOLORSPACE => {
                    deliver!(EMR_CREATECOLORSPACE, create_color_space);
                }
                RecordType::EMR_CREATECOLORSPACEW => {
                    deliver!(EMR_CREATECOLORSPACEW, create_color_space_w);
                }
                RecordType::EMR_CREATEDIBPATTERNBRUSHPT => {
                    deliver!(
                        EMR_CREATEDIBPATTERNBRUSHPT,
                        create_dib_pattern_brush_pt
                    );
                }
                RecordType::EMR_CREATEMONOBRUSH => {
                    deliver!(EMR_CREATEMONOBRUSH, create_mono_brush);
                }
                RecordType::EMR_CREATEPALETTE => {
                    deliver!(EMR_CREATEPALETTE, create_palette);
                }
                RecordType::EMR_CREATEPEN => {
                    deliver!(EMR_CREATEPEN, create_pen);
                }
                RecordType::EMR_EXTCREATEFONTINDIRECTW => {
                    deliver!(
                        EMR_EXTCREATEFONTINDIRECTW,
                        ext_create_font_indirect_w
                    );
                }
                RecordType::EMR_EXTCREATEPEN => {
                    deliver!(EMR_EXTCREATEPEN, ext_create_pen);
                }
                // object manipulation record
                RecordType::EMR_COLORCORRECTPALETTE => {
                    deliver!(EMR_COLORCORRECTPALETTE, color_correct_palette);
                }
                RecordType::EMR_DELETECOLORSPACE => {
                    deliver!(EMR_DELETECOLORSPACE, delete_color_space);
                }
                RecordType::EMR_DELETEOBJECT => {
                    deliver!(EMR_DELETEOBJECT, delete_object);
                }
                RecordType::EMR_RESIZEPALETTE => {
                    deliver!(EMR_RESIZEPALETTE, resize_palette);
                }
                RecordType::EMR_SELECTOBJECT => {
                    deliver!(EMR_SELECTOBJECT, select_object);
                }
                RecordType::EMR_SELECTPALETTE => {
                    deliver!(EMR_SELECTPALETTE, select_palette);
                }
                RecordType::EMR_SETCOLORSPACE => {
                    deliver!(EMR_SETCOLORSPACE, set_color_space);
                }
                RecordType::EMR_SETPALETTEENTRIES => {
                    deliver!(EMR_SETPALETTEENTRIES, set_palette_entries);
                }
                // opengl record
                RecordType::EMR_GLSBOUNDEDRECORD => {
                    deliver!(EMR_GLSBOUNDEDRECORD, gls_bounded_record);
                }
                RecordType::EMR_GLSRECORD => {
                    deliver!(EMR_GLSRECORD, gls_record);
                }
                // path bracket record
                RecordType::EMR_ABORTPATH => {
                    deliver!(EMR_ABORTPATH, abort_path);
                }
                RecordType::EMR_BEGINPATH => {
                    deliver!(EMR_BEGINPATH, begin_path);
                }
                RecordType::EMR_CLOSEFIGURE => {
                    deliver!(EMR_CLOSEFIGURE, close_figure);
                }
                RecordType::EMR_ENDPATH => {
                    deliver!(EMR_ENDPATH, end_path);
                }
                RecordType::EMR_FLATTENPATH => {
                    deliver!(EMR_FLATTENPATH, flatten_path);
                }
                RecordType::EMR_WIDENPATH => {
                    deliver!(EMR_WIDENPATH, widen_path);
                }
                // state record
                RecordType::EMR_COLORMATCHTOTARGETW => {
                    deliver!(EMR_COLORMATCHTOTARGETW, color_match_to_target_w);
                }
                RecordType::EMR_FORCEUFIMAPPING => {
                    deliver!(EMR_FORCEUFIMAPPING, force_ufi_mapping);
                }
                RecordType::EMR_INVERTRGN => {
                    deliver!(EMR_INVERTRGN, invert_rgn);
                }
                RecordType::EMR_MOVETOEX => {
                    deliver!(EMR_MOVETOEX, move_to_ex);
                }
                RecordType::EMR_PIXELFORMAT => {
                    deliver!(EMR_PIXELFORMAT, pixel_format);
                }
                RecordType::EMR_REALIZEPALETTE => {
                    deliver!(EMR_REALIZEPALETTE, realize_palette);
                }
                RecordType::EMR_RESTOREDC => {
                    deliver!(EMR_RESTOREDC, restore_dc);
                }
                RecordType::EMR_SAVEDC => {
                    deliver!(EMR_SAVEDC, save_dc);
                }
                RecordType::EMR_SCALEVIEWPORTEXTEX => {
                    deliver!(EMR_SCALEVIEWPORTEXTEX, scale_viewport_ext_ex);
                }
                RecordType::EMR_SCALEWINDOWEXTEX => {
                    deliver!(EMR_SCALEWINDOWEXTEX, scale_window_ext_ex);
                }
                RecordType::EMR_SETARCDIRECTION => {
                    deliver!(EMR_SETARCDIRECTION, set_arc_direction);
                }
                RecordType::EMR_SETBKCOLOR => {
                    deliver!(EMR_SETBKCOLOR, set_bk_color);
                }
                RecordType::EMR_SETBKMODE => {
                    deliver!(EMR_SETBKMODE, set_bk_mode);
                }
                RecordType::EMR_SETBRUSHORGEX => {
                    deliver!(EMR_SETBRUSHORGEX, set_brush_org_ex);
                }
                RecordType::EMR_SETCOLORADJUSTMENT => {
                    deliver!(EMR_SETCOLORADJUSTMENT, set_color_adjustment);
                }
                RecordType::EMR_SETICMMODE => {
                    deliver!(EMR_SETICMMODE, set_icm_mode);
                }
                RecordType::EMR_SETICMPROFILEA => {
                    deliver!(EMR_SETICMPROFILEA, set_icm_profile_a);
                }
                RecordType::EMR_SETICMPROFILEW => {
                    deliver!(EMR_SETICMPROFILEW, set_icm_profile_w);
                }
                // GDI accepts a combination of the flags as well, which
                // `LayoutMode` cannot represent.
                RecordType::EMR_SETLAYOUT => {
                    deliver!(EMR_SETLAYOUT, set_layout);
                }
                RecordType::EMR_SETLINKEDUFIS => {
                    deliver!(EMR_SETLINKEDUFIS, set_linked_ufis);
                }
                RecordType::EMR_SETMAPMODE => {
                    deliver!(EMR_SETMAPMODE, set_map_mode);
                }
                RecordType::EMR_SETMAPPERFLAGS => {
                    deliver!(EMR_SETMAPPERFLAGS, set_mapper_flags);
                }
                RecordType::EMR_SETMITERLIMIT => {
                    deliver!(EMR_SETMITERLIMIT, set_miter_limit);
                }
                RecordType::EMR_SETPOLYFILLMODE => {
                    deliver!(EMR_SETPOLYFILLMODE, set_polyfill_mode);
                }
                RecordType::EMR_SETROP2 => {
                    deliver!(EMR_SETROP2, set_rop2);
                }
                RecordType::EMR_SETSTRETCHBLTMODE => {
                    deliver!(EMR_SETSTRETCHBLTMODE, set_stretch_blt_mode);
                }
                RecordType::EMR_SETTEXTALIGN => {
                    deliver!(EMR_SETTEXTALIGN, set_text_align);
                }
                RecordType::EMR_SETTEXTCOLOR => {
                    deliver!(EMR_SETTEXTCOLOR, set_text_color);
                }
                RecordType::EMR_SETTEXTJUSTIFICATION => {
                    deliver!(EMR_SETTEXTJUSTIFICATION, set_text_justification);
                }
                RecordType::EMR_SETVIEWPORTEXTEX => {
                    deliver!(EMR_SETVIEWPORTEXTEX, set_viewport_ext_ex);
                }
                RecordType::EMR_SETVIEWPORTORGEX => {
                    deliver!(EMR_SETVIEWPORTORGEX, set_viewport_org_ex);
                }
                RecordType::EMR_SETWINDOWEXTEX => {
                    deliver!(EMR_SETWINDOWEXTEX, set_window_ext_ex);
                }
                RecordType::EMR_SETWINDOWORGEX => {
                    deliver!(EMR_SETWINDOWORGEX, set_window_org_ex);
                }
                // transform record
                RecordType::EMR_MODIFYWORLDTRANSFORM => {
                    deliver!(EMR_MODIFYWORLDTRANSFORM, modify_world_transform);
                }
                RecordType::EMR_SETWORLDTRANSFORM => {
                    deliver!(EMR_SETWORLDTRANSFORM, set_world_transform);
                }
            }
        }

        Ok(player.generate()?)
    }
}
