//! End-to-end checks for the one-shot conversion entry points against
//! synthesized metafile binaries: `convert_to_svg` for the built-in
//! players (including the automatic WMF fallback) and `convert` for
//! explicitly supplied players.

use emf_core::converter::ConvertError;

use crate::support::{EMR_RECTANGLE, emf_binary};

/// Builds a minimal WMF binary (memory metafile, version 3) carrying a
/// window extent and EOF, to exercise the automatic WMF fallback.
fn wmf_binary() -> Vec<u8> {
    let mut data = Vec::new();
    data.extend_from_slice(&0x0001_u16.to_le_bytes()); // Type: memory
    data.extend_from_slice(&9_u16.to_le_bytes()); // HeaderSize in words
    data.extend_from_slice(&0x0300_u16.to_le_bytes()); // Version
    data.extend_from_slice(&0_u16.to_le_bytes()); // SizeLow
    data.extend_from_slice(&0_u16.to_le_bytes()); // SizeHigh
    data.extend_from_slice(&0_u16.to_le_bytes()); // NumberOfObjects
    data.extend_from_slice(&0_u32.to_le_bytes()); // MaxRecord
    data.extend_from_slice(&0_u16.to_le_bytes()); // NumberOfMembers

    // META_SETWINDOWEXT (Y then X on the wire), then META_EOF.
    let records: [(u16, &[i16]); 2] = [(0x020C, &[200, 320]), (0x0000, &[])];

    for (function, params) in records {
        let words = 3 + u32::try_from(params.len()).expect("too many params");
        data.extend_from_slice(&words.to_le_bytes());
        data.extend_from_slice(&function.to_le_bytes());

        for param in params {
            data.extend_from_slice(&param.to_le_bytes());
        }
    }

    data
}

#[test]
fn convert_to_svg_renders_records() {
    struct TestCase {
        desc: &'static str,
        width: i32,
        height: i32,
        records: Vec<Vec<u8>>,
        expected_svg: &'static str,
    }

    let cases = [
        TestCase {
            desc: "Empty metafile produces an empty SVG document",
            width: 100,
            height: 100,
            records: vec![crate::support::record(crate::support::EMR_EOF, &[
                0, 0,
            ])],
            expected_svg: r#"<svg viewBox="0 0 100 100" xmlns="http://www.w3.org/2000/svg"></svg>"#,
        },
        TestCase {
            desc: "Header bounds become the viewBox",
            width: 320,
            height: 200,
            records: vec![crate::support::record(crate::support::EMR_EOF, &[
                0, 0,
            ])],
            expected_svg: r#"<svg viewBox="0 0 320 200" xmlns="http://www.w3.org/2000/svg"></svg>"#,
        },
        TestCase {
            desc: "Rectangle is rendered with default pen and brush",
            width: 200,
            height: 200,
            records: vec![
                // EMR_RECTANGLE carries Left, Top, Right, Bottom.
                crate::support::record(EMR_RECTANGLE, &[10, 20, 150, 120]),
                crate::support::record(crate::support::EMR_EOF, &[0, 0]),
            ],
            expected_svg: r##"<svg viewBox="0 0 200 200" xmlns="http://www.w3.org/2000/svg"><rect fill="#FFFFFF" fill-rule="evenodd" height="100" id="elem1" stroke="#000000" stroke-dasharray="none" stroke-linecap="butt" stroke-linejoin="miter" stroke-opacity="1.00" stroke-width="1" width="140" x="10" y="20"></rect></svg>"##,
        },
    ];

    for (i, case) in cases.iter().enumerate() {
        let data = emf_binary(case.width, case.height, &case.records);
        let svg = emf_core::converter::convert_to_svg(data.as_slice())
            .unwrap_or_else(|err| {
                panic!("case {i}: {}: conversion failed: {err}", case.desc)
            });
        let svg_str = String::from_utf8(svg).expect("SVG output is not UTF-8");

        assert_eq!(
            svg_str.trim(),
            case.expected_svg.trim(),
            "case {i}: {}: SVG output does not match expected",
            case.desc,
        );
    }
}

#[test]
fn convert_to_svg_rejects_broken_input() {
    enum Expected {
        // The input is recognized as EMF but its records are malformed.
        ParseError,
        // The input is not recognized as EMF, so conversion falls back
        // to WMF, which rejects it as well.
        WmfConvertError,
    }

    struct TestCase {
        desc: &'static str,
        data: Vec<u8>,
        expected: Expected,
    }

    let cases = [
        TestCase {
            desc: "Empty input",
            data: Vec::new(),
            expected: Expected::WmfConvertError,
        },
        TestCase {
            desc: "Input shorter than the 4-byte record type field",
            data: vec![0x01, 0x00],
            expected: Expected::WmfConvertError,
        },
        TestCase {
            desc: "First record is not EMR_HEADER",
            data: crate::support::record(EMR_RECTANGLE, &[10, 20, 150, 120]),
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "Truncated EMR_HEADER",
            data: crate::support::emf_header(100, 100)[..40].to_vec(),
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "Truncated further EMR_HEADER",
            data: emf_binary(100, 100, &[crate::support::emf_header(50, 50)
                [..40]
                .to_vec()]),
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "Header without any record",
            data: emf_binary(100, 100, &[]),
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "Unknown record that reaches beyond the end",
            data: emf_binary(100, 100, &[crate::support::record(
                0x7FFF_FFFF,
                &[0, 0],
            )[..12]
                .to_vec()]),
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "Unknown record of 1 byte, less than its type and size",
            data: emf_binary(100, 100, &[
                [0x7FFF_FFFF_u32.to_le_bytes(), 1_u32.to_le_bytes()].concat(),
                crate::support::record(crate::support::EMR_EOF, &[0, 0]),
            ]),
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "Unknown record of 7 bytes, less than its type and size",
            data: emf_binary(100, 100, &[
                [0x7FFF_FFFF_u32.to_le_bytes(), 7_u32.to_le_bytes()].concat(),
                crate::support::record(crate::support::EMR_EOF, &[0, 0]),
            ]),
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "Further EMR_HEADER of 7 bytes, less than its type and size",
            data: emf_binary(100, 100, &[
                [1_u32.to_le_bytes(), 7_u32.to_le_bytes()].concat(),
                crate::support::record(crate::support::EMR_EOF, &[0, 0]),
            ]),
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "Record payload shorter than the declared size",
            data: emf_binary(100, 100, &[{
                // Declares a 24-byte rectangle record but omits the box.
                let mut r = Vec::new();
                r.extend_from_slice(&EMR_RECTANGLE.to_le_bytes());
                r.extend_from_slice(&24_u32.to_le_bytes());
                r
            }]),
            expected: Expected::ParseError,
        },
    ];

    for (i, case) in cases.iter().enumerate() {
        let result = emf_core::converter::convert_to_svg(case.data.as_slice());

        match case.expected {
            Expected::ParseError => assert!(
                matches!(result, Err(ConvertError::ParseError { .. })),
                "case {i}: {}: expected ParseError, got {result:?}",
                case.desc,
            ),
            Expected::WmfConvertError => assert!(
                matches!(result, Err(ConvertError::WMFConvertError { .. })),
                "case {i}: {}: expected WMFConvertError, got {result:?}",
                case.desc,
            ),
        }
    }
}

#[test]
fn convert_to_svg_falls_back_to_wmf() {
    let data = wmf_binary();

    let svg = emf_core::converter::convert_to_svg(data.as_slice())
        .expect("WMF input should fall back to the WMF player");
    let svg_str = String::from_utf8(svg).expect("SVG output is not UTF-8");

    assert_eq!(
        svg_str.trim(),
        r#"<svg viewBox="0 0 320 200" xmlns="http://www.w3.org/2000/svg"></svg>"#,
        "WMF fallback SVG output does not match expected",
    );
}

#[test]
fn convert_drives_explicit_players() {
    // `convert` is the generic entry point behind `convert_to_svg`;
    // drive it with explicitly constructed players to cover the
    // three-argument signature.
    let data = emf_binary(100, 100, &[
        crate::support::record(EMR_RECTANGLE, &[10, 20, 150, 120]),
        crate::support::record(crate::support::EMR_EOF, &[0, 0]),
    ]);

    let output = emf_core::converter::convert(
        data.as_slice(),
        emf_core::converter::SVGPlayer::new(),
        emf_core::wmf_core::converter::SVGPlayer::new(),
    )
    .expect("conversion failed");

    let svg = String::from_utf8(output).expect("SVG output is not UTF-8");
    assert!(svg.contains("<rect "), "expected a rect element: {svg}");
}

/// A player that relies on the default no-op record handlers of
/// [`emf_core::converter::Player`], overriding only the records it
/// observes.
struct RecordingPlayer {
    events: Vec<String>,
}

impl emf_core::converter::Player for RecordingPlayer {
    fn create_dib_pattern_brush_pt(
        mut self,
        record_number: usize,
        _record: emf_core::parser::EMR_CREATEDIBPATTERNBRUSHPT,
    ) -> Result<Self, emf_core::converter::PlayError> {
        self.events.push(format!("create:{record_number}"));

        Ok(self)
    }

    fn create_mono_brush(
        mut self,
        record_number: usize,
        _record: emf_core::parser::EMR_CREATEMONOBRUSH,
    ) -> Result<Self, emf_core::converter::PlayError> {
        self.events.push(format!("create:{record_number}"));

        Ok(self)
    }

    fn delete_object(
        mut self,
        record_number: usize,
        record: emf_core::parser::EMR_DELETEOBJECT,
    ) -> Result<Self, emf_core::converter::PlayError> {
        self.events.push(format!(
            "delete:{record_number} {:?} of {} bytes, index {}",
            record.record_type,
            record.size.byte_count(),
            record.in_object,
        ));

        Ok(self)
    }

    fn generate(self) -> Result<Vec<u8>, emf_core::converter::PlayError> {
        Ok(self.events.join(",").into_bytes())
    }

    fn rectangle(
        mut self,
        record_number: usize,
        _record: emf_core::parser::EMR_RECTANGLE,
    ) -> Result<Self, emf_core::converter::PlayError> {
        self.events.push(format!("rectangle:{record_number}"));

        Ok(self)
    }
}

#[test]
fn convert_drives_player_default_handlers() {
    // EMR_HEADER and EMR_EOF flow through the default no-op handlers;
    // only the overridden `rectangle` observes its record.
    let data = emf_binary(100, 100, &[
        crate::support::record(EMR_RECTANGLE, &[10, 20, 150, 120]),
        crate::support::record(crate::support::EMR_EOF, &[0, 0]),
    ]);

    let output = emf_core::converter::convert(
        data.as_slice(),
        RecordingPlayer { events: Vec::new() },
        emf_core::wmf_core::converter::SVGPlayer::new(),
    )
    .expect("conversion failed");

    assert_eq!(
        String::from_utf8(output).expect("output is not UTF-8"),
        "rectangle:1",
    );
}

#[test]
fn a_brush_that_gdi_cannot_create_deletes_the_object_with_its_index() {
    const EMR_CREATEBRUSHINDIRECT: u32 = 0x0000_0027;
    const EMR_CREATEMONOBRUSH: u32 = 0x0000_005D;
    const EMR_CREATEDIBPATTERNBRUSHPT: u32 = 0x0000_005E;
    const BS_PATTERN: i32 = 3;
    const UNKNOWN_USAGE: i32 = 3;

    for (record_type, value) in [
        (EMR_CREATEBRUSHINDIRECT, BS_PATTERN),
        (EMR_CREATEMONOBRUSH, UNKNOWN_USAGE),
        (EMR_CREATEDIBPATTERNBRUSHPT, UNKNOWN_USAGE),
    ] {
        let data = emf_binary(100, 100, &[
            crate::support::record(record_type, &[7, value, 0, 0]),
            crate::support::record(crate::support::EMR_EOF, &[0, 0]),
        ]);

        let output = emf_core::converter::convert(
            data.as_slice(),
            RecordingPlayer { events: Vec::new() },
            emf_core::wmf_core::converter::SVGPlayer::new(),
        )
        .expect("conversion failed");

        assert_eq!(
            String::from_utf8(output).expect("output is not UTF-8"),
            "delete:1 EMR_DELETEOBJECT of 24 bytes, index 7",
            "{record_type:#X}",
        );
    }
}

/// Generates a handler that fails for each `(method, record type)` pair.
macro_rules! refuse_records {
    ($($method:ident : $record:ident),+ $(,)?) => {
        $(
            fn $method(
                self,
                _record_number: usize,
                _record: emf_core::parser::$record,
            ) -> Result<Self, emf_core::converter::PlayError> {
                Err(emf_core::converter::PlayError::InvalidRecord {
                    cause: stringify!($record).to_owned(),
                })
            }
        )+
    };
}

/// A player for which none of the EMF records belong to the drawing.
struct SkippingPlayer;

impl emf_core::converter::Player for SkippingPlayer {
    // The records that have no fields.
    refuse_records! {
        abort_path: EMR_ABORTPATH,
        begin_path: EMR_BEGINPATH,
        close_figure: EMR_CLOSEFIGURE,
        end_path: EMR_ENDPATH,
        flatten_path: EMR_FLATTENPATH,
        realize_palette: EMR_REALIZEPALETTE,
        save_dc: EMR_SAVEDC,
        set_meta_rgn: EMR_SETMETARGN,
        widen_path: EMR_WIDENPATH,
    }

    fn generate(self) -> Result<Vec<u8>, emf_core::converter::PlayError> {
        Ok(vec![])
    }

    fn skips_emf_records(&self) -> bool {
        true
    }
}

#[test]
fn a_player_that_skips_emf_records_receives_objects_comments_and_the_end() {
    use strum::IntoEnumIterator;

    let mut played = vec![];

    for record_type in emf_core::parser::RecordType::iter() {
        // The conversion fails for every record that is not skipped: it
        // lacks its fields, or the player refuses it when it has none.
        let data = emf_binary(100, 100, &[
            crate::support::record(record_type as u32, &[]),
            crate::support::record(crate::support::EMR_EOF, &[0, 0]),
        ]);
        let result = emf_core::converter::convert(
            data.as_slice(),
            SkippingPlayer,
            emf_core::wmf_core::converter::SVGPlayer::new(),
        );

        if result.is_err() {
            played.push(record_type);
        }
    }

    assert_eq!(played, [
        emf_core::parser::RecordType::EMR_EOF,
        emf_core::parser::RecordType::EMR_CREATEPEN,
        emf_core::parser::RecordType::EMR_CREATEBRUSHINDIRECT,
        emf_core::parser::RecordType::EMR_DELETEOBJECT,
        emf_core::parser::RecordType::EMR_CREATEPALETTE,
        emf_core::parser::RecordType::EMR_SETPALETTEENTRIES,
        emf_core::parser::RecordType::EMR_RESIZEPALETTE,
        emf_core::parser::RecordType::EMR_COMMENT,
        emf_core::parser::RecordType::EMR_EXTCREATEFONTINDIRECTW,
        emf_core::parser::RecordType::EMR_CREATEMONOBRUSH,
        emf_core::parser::RecordType::EMR_CREATEDIBPATTERNBRUSHPT,
        emf_core::parser::RecordType::EMR_EXTCREATEPEN,
        emf_core::parser::RecordType::EMR_CREATECOLORSPACE,
        emf_core::parser::RecordType::EMR_DELETECOLORSPACE,
        emf_core::parser::RecordType::EMR_COLORCORRECTPALETTE,
        emf_core::parser::RecordType::EMR_CREATECOLORSPACEW,
    ]);
}

#[test]
fn every_record_is_parsed_as_its_own_type() {
    use strum::IntoEnumIterator;

    for record_type in emf_core::parser::RecordType::iter() {
        // Each parser checks the type before it reads any field.
        let data = emf_binary(100, 100, &[
            crate::support::record(record_type as u32, &[]),
            crate::support::record(crate::support::EMR_EOF, &[0, 0]),
        ]);
        let result = emf_core::converter::convert_to_svg(data.as_slice());

        assert!(
            !matches!(
                result,
                Err(ConvertError::ParseError {
                    source: emf_core::parser::ParseError::MismatchedField {
                        field: "record_type",
                        ..
                    },
                }),
            ),
            "{record_type:?}: {result:?}",
        );
    }
}

/// Hands out at most `chunk` bytes per call, as pipes and sockets do.
struct ChunkedReader<'a> {
    data: &'a [u8],
    chunk: usize,
}

impl embedded_io::ErrorType for ChunkedReader<'_> {
    type Error = core::convert::Infallible;
}

impl emf_core::Read for ChunkedReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Self::Error> {
        let len = self.data.len().min(self.chunk).min(buf.len());
        let (head, tail) = self.data.split_at(len);
        buf[..len].copy_from_slice(head);
        self.data = tail;

        Ok(len)
    }
}

#[test]
fn input_is_read_to_the_end_whatever_the_size_of_a_read() {
    let mut records =
        vec![crate::support::record(EMR_RECTANGLE, &[10, 20, 150, 120]); 1000];
    records.push(crate::support::record(crate::support::EMR_EOF, &[0, 0]));
    let data = emf_binary(100, 100, &records);
    let expected = emf_core::converter::convert_to_svg(data.as_slice())
        .expect("conversion failed");

    for chunk in [1, 100, 8191, 8192, 8193] {
        let reader = ChunkedReader { data: &data, chunk };
        let svg = emf_core::converter::convert_to_svg(reader)
            .unwrap_or_else(|err| panic!("chunks of {chunk} bytes: {err}"));

        assert_eq!(svg, expected, "chunks of {chunk} bytes");
    }
}

#[test]
fn a_further_header_is_skipped() {
    let data = emf_binary(100, 100, &[
        crate::support::emf_header(50, 50),
        crate::support::record(EMR_RECTANGLE, &[10, 20, 150, 120]),
        crate::support::record(crate::support::EMR_EOF, &[0, 0]),
    ]);
    let svg = emf_core::converter::convert_to_svg(data.as_slice())
        .expect("conversion failed");
    let svg = String::from_utf8(svg).expect("SVG output is not UTF-8");

    assert!(svg.contains(r#"viewBox="0 0 100 100""#), "{svg}");
    assert_eq!(svg.matches("<rect ").count(), 1, "{svg}");
}

#[test]
fn records_of_an_unknown_type_are_skipped() {
    let rectangle = crate::support::record(EMR_RECTANGLE, &[10, 20, 150, 120]);

    for (desc, unknown) in [
        ("Without fields", crate::support::record(0x7FFF_FFFF, &[])),
        // Its content looks like a record.
        ("With fields", crate::support::record(0, &[0x2B, 24, 1, 2, 3, 4])),
        ("Between two known types", crate::support::record(0x75, &[1])),
        ("Without a size", vec![0; 8]),
    ] {
        let data = emf_binary(100, 100, &[
            unknown.clone(),
            rectangle.clone(),
            unknown,
            crate::support::record(crate::support::EMR_EOF, &[0, 0]),
        ]);
        let svg = emf_core::converter::convert_to_svg(data.as_slice())
            .unwrap_or_else(|err| panic!("{desc}: {err}"));
        let svg = String::from_utf8(svg).expect("SVG output is not UTF-8");

        assert_eq!(svg.matches("<rect ").count(), 1, "{desc}: {svg}");
        assert!(svg.contains(r#"id="elem2""#), "{desc}: {svg}");
    }
}

#[test]
fn escapes_for_a_printer_do_not_stop_the_conversion() {
    const EMR_DRAWESCAPE: u32 = 0x0000_0069;
    const EMR_EXTESCAPE: u32 = 0x0000_006A;
    const EMR_NAMEDESCAPE: u32 = 0x0000_006E;
    const POSTSCRIPT_PASSTHROUGH: i32 = 0x1013;
    const UNKNOWN: i32 = 0x0001_0001;

    for escape in [POSTSCRIPT_PASSTHROUGH, UNKNOWN] {
        let data = emf_binary(100, 100, &[
            crate::support::record(EMR_DRAWESCAPE, &[escape, 4, 0x1234]),
            crate::support::record(EMR_EXTESCAPE, &[escape, 4, 0x1234]),
            // The name of the driver is "A".
            crate::support::record(EMR_NAMEDESCAPE, &[
                escape, 4, 4, 0x41, 0x1234,
            ]),
            crate::support::record(EMR_RECTANGLE, &[10, 20, 150, 120]),
            crate::support::record(crate::support::EMR_EOF, &[0, 0]),
        ]);
        let svg = emf_core::converter::convert_to_svg(data.as_slice())
            .unwrap_or_else(|err| panic!("{escape:#X}: {err}"));
        let svg = String::from_utf8(svg).expect("SVG output is not UTF-8");

        assert_eq!(svg.matches("<rect ").count(), 1, "{escape:#X}: {svg}");
    }
}

/// Fails once it has handed out all of its data.
struct FailingReader<'a>(&'a [u8]);

#[derive(Debug)]
struct Disconnected;

impl core::fmt::Display for Disconnected {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("disconnected")
    }
}

impl core::error::Error for Disconnected {}

impl embedded_io::Error for Disconnected {
    fn kind(&self) -> embedded_io::ErrorKind {
        embedded_io::ErrorKind::ConnectionReset
    }
}

impl embedded_io::ErrorType for FailingReader<'_> {
    type Error = Disconnected;
}

impl emf_core::Read for FailingReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Self::Error> {
        if self.0.is_empty() {
            return Err(Disconnected);
        }

        let len = self.0.len().min(buf.len());
        let (head, tail) = self.0.split_at(len);
        buf[..len].copy_from_slice(head);
        self.0 = tail;

        Ok(len)
    }
}

#[test]
fn a_failed_read_is_not_taken_for_the_end_of_the_input() {
    let data = emf_binary(100, 100, &[crate::support::record(
        crate::support::EMR_EOF,
        &[0, 0],
    )]);
    let result = emf_core::converter::convert_to_svg(FailingReader(&data));

    assert!(matches!(result, Err(ConvertError::IoError { .. })), "{result:?}");
}
