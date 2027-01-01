//! Conversions of crafted metafiles: a malformed file must end in an
//! error instead of a panic, and the output must stay proportional to
//! the size of the input.

use emf_core::converter::{ConvertError, convert_to_svg};

use crate::support::{EMR_EOF, emf_binary, record};

const EMR_POLYLINE: u32 = 0x0000_0004;
const EMR_POLYLINETO16: u32 = 0x0000_0059;
const EMR_POLYPOLYLINE: u32 = 0x0000_0007;
const EMR_POLYPOLYLINE16: u32 = 0x0000_005A;
const EMR_POLYPOLYGON16: u32 = 0x0000_005B;
const EMR_SETMAPMODE: u32 = 0x0000_0011;
const EMR_MOVETOEX: u32 = 0x0000_001B;
const EMR_SCALEVIEWPORTEXTEX: u32 = 0x0000_001F;
const EMR_SCALEWINDOWEXTEX: u32 = 0x0000_0020;
const EMR_SAVEDC: u32 = 0x0000_0021;
const EMR_SETCOLORADJUSTMENT: u32 = 0x0000_0017;
const EMR_SETARCDIRECTION: u32 = 0x0000_0039;
const EMR_SELECTOBJECT: u32 = 0x0000_0025;
const EMR_CREATEPEN: u32 = 0x0000_0026;
const EMR_CREATEBRUSHINDIRECT: u32 = 0x0000_0027;
const EMR_DELETEOBJECT: u32 = 0x0000_0028;
const EMR_BEGINPATH: u32 = 0x0000_003B;
const EMR_ENDPATH: u32 = 0x0000_003C;
const EMR_FLATTENPATH: u32 = 0x0000_0041;
const EMR_STROKEPATH: u32 = 0x0000_0040;
const EMR_COMMENT: u32 = 0x0000_0046;
const EMR_EXTTEXTOUTA: u32 = 0x0000_0053;
const EMR_EXTTEXTOUTW: u32 = 0x0000_0054;
const EMR_EXTCREATEFONTINDIRECTW: u32 = 0x0000_0052;
const EMR_CREATEMONOBRUSH: u32 = 0x0000_005D;
const EMR_CREATEDIBPATTERNBRUSHPT: u32 = 0x0000_005E;
const EMR_EXTCREATEPEN: u32 = 0x0000_005F;
const EMR_POLYTEXTOUTA: u32 = 0x0000_0060;
const EMR_POLYTEXTOUTW: u32 = 0x0000_0061;
const EMR_SETICMPROFILEA: u32 = 0x0000_0070;
const EMR_SETLINKEDUFIS: u32 = 0x0000_0077;
const EMR_DRAWESCAPE: u32 = 0x0000_0069;
const EMR_EXTESCAPE: u32 = 0x0000_006A;
const EMR_NAMEDESCAPE: u32 = 0x0000_006E;
const EMR_SETICMPROFILEW: u32 = 0x0000_0071;
const EMR_COLORMATCHTOTARGETW: u32 = 0x0000_0079;

const MM_ANISOTROPIC: i32 = 8;
/// `0x80000000`, the stock object form of an object index.
const STOCK_OBJECT_BASE: i32 = i32::MIN;
/// Byte offsets of the description fields inside EMR_HEADER.
const HEADER_N_DESCRIPTION: usize = 60;
const HEADER_OFF_DESCRIPTION: usize = 64;

fn eof() -> Vec<u8> {
    record(EMR_EOF, &[0, 0])
}

/// Appends EMR_EOF and converts, so that a case only lists the records
/// under test.
fn convert(mut records: Vec<Vec<u8>>) -> Result<String, ConvertError> {
    records.push(eof());

    convert_to_svg(emf_binary(100, 100, &records).as_slice())
        .map(|svg| String::from_utf8(svg).expect("SVG output is not UTF-8"))
}

/// Params of an EMR_EXTTEXTOUTA / EMR_EXTTEXTOUTW record without any
/// character. The fixed part of the record ends at byte 76, or at byte
/// 60 when the optional Rectangle is left out, as it is here.
fn text_params(off_string: i32, off_dx: i32) -> Vec<i32> {
    vec![
        0, 0, 0, 0, // Bounds
        1, // iGraphicsMode: GM_COMPATIBLE
        0, 0, // exScale, eyScale
        0, 0, // Reference
        0, // Chars
        off_string, 0, // Options
        off_dx,
    ]
}

/// Params of an EMR_POLYTEXTOUTA / EMR_POLYTEXTOUTW record that declares
/// `count` strings and holds none.
fn poly_text_params(count: i32) -> Vec<i32> {
    vec![0, 0, 0, 0, 1, 0, 0, count]
}

/// Params of a pattern brush record for object index `ih_brush`, with a
/// 1 x 1 monochrome DIB header and no pixel data.
fn pattern_brush_params(ih_brush: i32) -> Vec<i32> {
    vec![
        ih_brush,
        0,
        32,
        40,
        72,
        0, // offBmi, cbBmi, offBits, cbBits
        40,
        1,
        1,
        0x0001_0001,
        0,
        0,
        0,
        0,
        0,
        0,
    ]
}

/// Params of an EMR_EXTCREATEFONTINDIRECTW record that holds a
/// LogFontPanose object of 320 zero bytes.
fn font_params(ih_fonts: i32) -> Vec<i32> {
    let mut params = vec![ih_fonts];
    params.extend([0; 80]);
    params
}

fn point_s(x: i16, y: i16) -> i32 {
    i32::from(y) << 16 | i32::from(x.cast_unsigned())
}

#[test]
fn malformed_records_are_rejected_without_a_panic() {
    enum Expected {
        ParseError,
        PlayError,
    }

    struct TestCase {
        desc: &'static str,
        records: Vec<Vec<u8>>,
        expected: Expected,
    }

    let cases = [
        TestCase {
            desc: "EMR_DELETEOBJECT with a stock object index",
            records: vec![record(EMR_DELETEOBJECT, &[STOCK_OBJECT_BASE])],
            expected: Expected::PlayError,
        },
        TestCase {
            // The header declares one handle, so index 1 is the last one.
            desc: "EMR_DELETEOBJECT one past the object table",
            records: vec![record(EMR_DELETEOBJECT, &[2])],
            expected: Expected::PlayError,
        },
        TestCase {
            desc: "EMR_CREATEBRUSHINDIRECT past the object table",
            records: vec![record(EMR_CREATEBRUSHINDIRECT, &[0xFFFF, 0, 0, 0])],
            expected: Expected::PlayError,
        },
        TestCase {
            desc: "EMR_CREATEPEN past the object table",
            records: vec![record(EMR_CREATEPEN, &[2, 0, 1, 0, 0])],
            expected: Expected::PlayError,
        },
        TestCase {
            desc: "EMR_EXTCREATEPEN past the object table",
            records: vec![record(EMR_EXTCREATEPEN, &[
                -1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0,
            ])],
            expected: Expected::PlayError,
        },
        TestCase {
            desc: "EMR_CREATEMONOBRUSH past the object table",
            records: vec![record(
                EMR_CREATEMONOBRUSH,
                &pattern_brush_params(2),
            )],
            expected: Expected::PlayError,
        },
        TestCase {
            desc: "EMR_CREATEDIBPATTERNBRUSHPT past the object table",
            records: vec![record(
                EMR_CREATEDIBPATTERNBRUSHPT,
                &pattern_brush_params(2),
            )],
            expected: Expected::PlayError,
        },
        TestCase {
            desc: "Unusable EMR_CREATEBRUSHINDIRECT past the object table",
            // The style is BS_PATTERN.
            records: vec![record(EMR_CREATEBRUSHINDIRECT, &[2, 3, 0, 0])],
            expected: Expected::PlayError,
        },
        TestCase {
            desc: "Unusable EMR_CREATEMONOBRUSH past the object table",
            records: vec![{
                let mut params = pattern_brush_params(2);
                params[1] = 3; // Unknown Usage
                record(EMR_CREATEMONOBRUSH, &params)
            }],
            expected: Expected::PlayError,
        },
        TestCase {
            desc: "Unusable EMR_CREATEDIBPATTERNBRUSHPT past the object table",
            records: vec![{
                let mut params = pattern_brush_params(2);
                params[1] = 3; // Unknown Usage
                record(EMR_CREATEDIBPATTERNBRUSHPT, &params)
            }],
            expected: Expected::PlayError,
        },
        TestCase {
            desc: "EMR_DRAWESCAPE with cjIn past the record",
            records: vec![record(EMR_DRAWESCAPE, &[1, 5, 0])],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_EXTESCAPE with cjIn past the record",
            records: vec![record(EMR_EXTESCAPE, &[1, 5, 0])],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_NAMEDESCAPE with cjIn past the record",
            records: vec![record(EMR_NAMEDESCAPE, &[1, 2, 5, 0])],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_EXTCREATEFONTINDIRECTW past the object table",
            records: vec![record(EMR_EXTCREATEFONTINDIRECTW, &font_params(2))],
            expected: Expected::PlayError,
        },
        TestCase {
            desc: "EMR_CREATEMONOBRUSH with offBmi past the file",
            records: vec![{
                let mut params = pattern_brush_params(1);
                params[2] = 0x1000;
                record(EMR_CREATEMONOBRUSH, &params)
            }],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_CREATEMONOBRUSH with offBits past the file",
            records: vec![{
                let mut params = pattern_brush_params(1);
                params[4] = 0x1000;
                record(EMR_CREATEMONOBRUSH, &params)
            }],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_CREATEMONOBRUSH with cbBits past the file",
            records: vec![{
                let mut params = pattern_brush_params(1);
                params[5] = -1;
                record(EMR_CREATEMONOBRUSH, &params)
            }],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_EXTTEXTOUTW with offString before the string",
            records: vec![record(EMR_EXTTEXTOUTW, &text_params(0, 60))],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_EXTTEXTOUTW with offString inside the fixed fields",
            records: vec![record(EMR_EXTTEXTOUTW, &text_params(59, 60))],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_EXTTEXTOUTW with offDx before the spacing array",
            records: vec![record(EMR_EXTTEXTOUTW, &text_params(60, 0))],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_EXTTEXTOUTA with offString before the string",
            records: vec![record(EMR_EXTTEXTOUTA, &text_params(0, 60))],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_EXTTEXTOUTA with offDx before the spacing array",
            records: vec![record(EMR_EXTTEXTOUTA, &text_params(60, 0))],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_EXTTEXTOUTW with offString past the end of the file",
            records: vec![record(EMR_EXTTEXTOUTW, &text_params(-1, -1))],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_EXTTEXTOUTW with offDx past the end of the file",
            records: vec![record(EMR_EXTTEXTOUTW, &text_params(60, -1))],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_POLYTEXTOUTA with cStrings but no entry",
            records: vec![record(
                EMR_POLYTEXTOUTA,
                &poly_text_params(0x0100_0000),
            )],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_POLYTEXTOUTW with cStrings but no entry",
            records: vec![record(
                EMR_POLYTEXTOUTW,
                &poly_text_params(0x0100_0000),
            )],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_POLYTEXTOUTA with offDx before the spacing array",
            records: vec![record(EMR_POLYTEXTOUTA, &[
                0, 0, 0, 0, 1, 0, 0, 1, // up to cStrings
                0, 0, 1, 80, 0, 0, 0, 0, 0, 76, // one entry
                0x48, 5,
            ])],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_POLYTEXTOUTA with offDx past the record",
            records: vec![record(EMR_POLYTEXTOUTA, &[
                0, 0, 0, 0, 1, 0, 0, 1, // up to cStrings
                0, 0, 1, 80, 0, 0, 0, 0, 0, -1, // one entry
                0x48, 5,
            ])],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_POLYTEXTOUTA with offString before the strings",
            records: vec![record(
                EMR_POLYTEXTOUTA,
                &[&poly_text_params(1)[..], &[0, 0, 4, 40, 0], &[0; 4], &[
                    84, 0, 0, 0, 0, 0,
                ]]
                .concat(),
            )],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_POLYTEXTOUTA with offString past the record",
            records: vec![record(
                EMR_POLYTEXTOUTA,
                &[&poly_text_params(1)[..], &[0, 0, 4, -1, 0], &[0; 4], &[
                    84, 0, 0, 0, 0, 0,
                ]]
                .concat(),
            )],
            expected: Expected::ParseError,
        },
        TestCase {
            // Each string alone would fit.
            desc: "EMR_POLYTEXTOUTA with strings that share their bytes",
            records: vec![{
                let mut params = poly_text_params(3);
                for _ in 0..3 {
                    params.extend([0, 0, 4, 160, 0, 0, 0, 0, 0, 164]);
                }
                params.extend([0; 5]);
                record(EMR_POLYTEXTOUTA, &params)
            }],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_SETCOLORADJUSTMENT without most of its fields",
            records: vec![record(EMR_SETCOLORADJUSTMENT, &[24])],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_SETARCDIRECTION without its field",
            records: vec![record(EMR_SETARCDIRECTION, &[])],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_POLYLINE with more points than the limit",
            records: vec![record(EMR_POLYLINE, &[
                0,
                0,
                9,
                9,
                16 * 1024 * 1024 + 1,
            ])],
            expected: Expected::ParseError,
        },
        TestCase {
            // The record behind it would fill the missing field.
            desc: "EMR_MOVETOEX smaller than its fields",
            records: vec![
                record(EMR_MOVETOEX, &[1]),
                record(EMR_MOVETOEX, &[1, 2]),
            ],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_COMMENT with DataSize past the end of the file",
            records: vec![record(EMR_COMMENT, &[-1])],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_SETICMPROFILEA whose lengths overflow when added",
            records: vec![record(EMR_SETICMPROFILEA, &[0, -1, 2, 0])],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_SETICMPROFILEW whose lengths overflow when added",
            records: vec![record(EMR_SETICMPROFILEW, &[0, -1, 2, 0])],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_COLORMATCHTOTARGETW whose lengths overflow when added",
            records: vec![record(EMR_COLORMATCHTOTARGETW, &[1, 0, -1, 2, 0])],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_EOF with offPalEntries but nothing behind it",
            records: vec![record(EMR_EOF, &[0, 16])],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_EOF whose palette leaves no room for SizeLast",
            records: vec![record(EMR_EOF, &[1, 16, 0])],
            expected: Expected::ParseError,
        },
        TestCase {
            desc: "EMR_EOF whose palette leaves 3 bytes for SizeLast",
            records: vec![{
                let mut data = record(EMR_EOF, &[1, 16, 0]);
                data.extend([0; 3]);
                data[4] = 23; // Size
                data
            }],
            expected: Expected::ParseError,
        },
    ];

    for (i, case) in cases.into_iter().enumerate() {
        let result = convert(case.records);

        match case.expected {
            Expected::ParseError => assert!(
                matches!(result, Err(ConvertError::ParseError { .. })),
                "case {i}: {}: expected ParseError, got {result:?}",
                case.desc,
            ),
            Expected::PlayError => assert!(
                matches!(result, Err(ConvertError::PlayError { .. })),
                "case {i}: {}: expected PlayError, got {result:?}",
                case.desc,
            ),
        }
    }
}

#[test]
fn headers_that_reach_into_the_next_record_are_rejected() {
    // (description, Size, nDescription). The description starts at byte 88.
    let cases = [
        ("Size ends inside the fixed fields", 84_u32, 0_u32),
        ("Size is only Type and Size", 8, 0),
        ("Size is zero", 0, 0),
        // As long as the rectangle, which would be lost without an error.
        ("The description is the next record", 88, 12),
    ];

    for (desc, size, n_description) in cases {
        let mut data = emf_binary(100, 100, &[
            record(crate::support::EMR_RECTANGLE, &[10, 20, 30, 40]),
            eof(),
        ]);
        data[4..8].copy_from_slice(&size.to_le_bytes());
        data[HEADER_N_DESCRIPTION..][..4]
            .copy_from_slice(&n_description.to_le_bytes());
        data[HEADER_OFF_DESCRIPTION..][..4]
            .copy_from_slice(&88_u32.to_le_bytes());

        let result = convert_to_svg(data.as_slice());

        assert!(
            matches!(result, Err(ConvertError::ParseError { .. })),
            "{desc}: expected ParseError, got {result:?}",
        );
    }
}

#[test]
fn files_that_end_inside_a_record_are_rejected() {
    let cases = [
        ("EMR_SETICMPROFILEA without cbName", record(EMR_SETICMPROFILEA, &[0])),
        (
            "EMR_SETICMPROFILEA without cbData",
            record(EMR_SETICMPROFILEA, &[0, 1]),
        ),
    ];

    for (desc, last_record) in cases {
        let data = emf_binary(100, 100, &[last_record]);
        let result = convert_to_svg(data.as_slice());

        assert!(
            matches!(result, Err(ConvertError::ParseError { .. })),
            "{desc}: expected ParseError, got {result:?}",
        );
    }
}

#[test]
fn objects_inside_the_table_are_accepted() {
    // The header declares one handle, so index 1 is the last one.
    for (desc, create) in [
        (
            "EMR_CREATEMONOBRUSH",
            record(EMR_CREATEMONOBRUSH, &pattern_brush_params(1)),
        ),
        (
            "EMR_CREATEDIBPATTERNBRUSHPT",
            record(EMR_CREATEDIBPATTERNBRUSHPT, &pattern_brush_params(1)),
        ),
        (
            "EMR_EXTCREATEFONTINDIRECTW",
            record(EMR_EXTCREATEFONTINDIRECTW, &font_params(1)),
        ),
    ] {
        let result = convert(vec![create, record(EMR_SELECTOBJECT, &[1])]);

        assert!(result.is_ok(), "{desc}: {result:?}");
    }
}

#[test]
fn linked_fonts_are_skipped() {
    let svg = convert(vec![
        // One UniversalFontId, then the 8 reserved bytes.
        record(EMR_SETLINKEDUFIS, &[1, 2, 3, 0, 0]),
        record(crate::support::EMR_RECTANGLE, &[10, 20, 30, 40]),
    ])
    .expect("conversion failed");

    assert!(svg.contains("<rect "), "{svg}");
}

#[test]
fn eof_with_a_palette_is_accepted() {
    // One palette entry at byte 16, then SizeLast in the last 4 bytes.
    for params in [&[1, 16, 0, 0][..], &[1, 16, 0, 0, 0]] {
        let data = emf_binary(100, 100, &[record(EMR_EOF, params)]);
        let result = convert_to_svg(data.as_slice());

        assert!(result.is_ok(), "{params:?}: {result:?}");
    }
}

#[test]
fn header_description_outside_the_record_is_rejected() {
    let cases = [
        ("nDescription doubles past u32", 88_u32, 0x8000_0000_u32),
        ("nDescription reads past the record", 88, u32::MAX),
        ("offDescription is close to u32::MAX", u32::MAX - 1, 1),
        ("offDescription points into the fixed fields", 8, 1),
    ];

    for (i, (desc, off_description, n_description)) in
        cases.into_iter().enumerate()
    {
        let mut data = emf_binary(100, 100, &[eof()]);
        data[HEADER_N_DESCRIPTION..][..4]
            .copy_from_slice(&n_description.to_le_bytes());
        data[HEADER_OFF_DESCRIPTION..][..4]
            .copy_from_slice(&off_description.to_le_bytes());

        let result = convert_to_svg(data.as_slice());

        assert!(
            matches!(result, Err(ConvertError::ParseError { .. })),
            "case {i}: {desc}: expected ParseError, got {result:?}",
        );
    }
}

#[test]
fn extreme_scale_factors_do_not_panic() {
    let cases = [
        ("i32::MIN / -1", [i32::MIN, -1, i32::MIN, -1]),
        ("i32::MAX / 1", [i32::MAX, 1, i32::MAX, 1]),
        ("1 / i32::MIN", [1, i32::MIN, 1, i32::MIN]),
    ];

    for record_type in [EMR_SCALEVIEWPORTEXTEX, EMR_SCALEWINDOWEXTEX] {
        for (desc, factors) in cases {
            let svg = convert(vec![
                record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
                record(record_type, &factors),
                record(crate::support::EMR_RECTANGLE, &[10, 20, 30, 40]),
            ])
            .unwrap_or_else(|err| {
                panic!("{record_type:#X} with {desc} failed: {err}")
            });

            assert!(svg.contains("<rect "), "{desc}: rect missing: {svg}");
        }
    }
}

#[test]
fn scale_factors_are_applied_to_their_axis() {
    // (record, x, y, width, height) for a rectangle at (10, 20) of
    // 20 x 20 units, with x scaled by 2 and y by 4.
    let cases = [
        (EMR_SCALEVIEWPORTEXTEX, 20, 80, 40, 80),
        (EMR_SCALEWINDOWEXTEX, 5, 5, 10, 5),
    ];

    for (record_type, x, y, width, height) in cases {
        let svg = convert(vec![
            record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
            record(record_type, &[2, 1, 4, 1]),
            record(crate::support::EMR_RECTANGLE, &[10, 20, 30, 40]),
        ])
        .expect("conversion failed");

        assert!(svg.contains(&format!(r#"height="{height}""#)), "{svg}");
        assert!(
            svg.contains(&format!(r#"width="{width}" x="{x}" y="{y}""#)),
            "{record_type:#X}: {svg}",
        );
    }
}

#[test]
fn a_clamped_extent_survives_further_scaling() {
    let scale = |num: i32| record(EMR_SCALEVIEWPORTEXTEX, &[num, 1, num, 1]);
    let draw = |mut records: Vec<Vec<u8>>| {
        records.insert(0, record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]));
        records.push(record(crate::support::EMR_RECTANGLE, &[10, 20, 30, 40]));
        let svg = convert(records).expect("conversion failed");
        let start = svg.find(" width=").expect("width missing");

        // The id depends on the number of records; compare the geometry.
        svg[start..].to_owned()
    };

    let clamped = draw(vec![scale(100_000), scale(100_000)]);
    let identity = draw(vec![scale(100_000), scale(100_000), scale(1)]);

    assert_eq!(clamped, identity);
}

#[test]
fn saved_device_contexts_are_limited() {
    let save = |count: usize| vec![record(EMR_SAVEDC, &[]); count];

    assert!(convert(save(65_536)).is_ok());

    let result = convert(save(65_537));
    assert!(
        matches!(result, Err(ConvertError::PlayError { .. })),
        "expected PlayError, got {result:?}",
    );
}

#[test]
fn flatten_path_does_not_draw_the_path() {
    let mut records = vec![
        record(EMR_BEGINPATH, &[]),
        record(EMR_POLYLINETO16, &[
            0,
            0,
            100,
            100,
            2,
            point_s(10, 20),
            point_s(30, 40),
        ]),
        record(EMR_ENDPATH, &[]),
    ];
    records.extend(vec![record(EMR_FLATTENPATH, &[]); 100]);
    records.push(record(EMR_STROKEPATH, &[0, 0, 100, 100]));

    let svg = convert(records).expect("conversion failed");

    // Only EMR_STROKEPATH draws, and flattening keeps the path for it.
    assert_eq!(svg.matches("<path ").count(), 1, "{svg}");
    assert!(svg.contains("L 10 20 L 30 40"), "path data missing: {svg}");
}

/// Renderers follow the references between clip paths recursively.
#[test]
fn clip_paths_do_not_refer_to_each_other_without_a_limit() {
    const EMR_OFFSETCLIPRGN: u32 = 0x0000_001A;
    const EMR_SETMETARGN: u32 = 0x0000_001C;
    const EMR_EXCLUDECLIPRECT: u32 = 0x0000_001D;

    // (description, record that follows every excluded rectangle)
    let cases = [
        ("excluded", None),
        ("moved", Some(record(EMR_OFFSETCLIPRGN, &[1, 1]))),
        ("metaregion", Some(record(EMR_SETMETARGN, &[]))),
    ];

    for (desc, next) in cases {
        let mut records = vec![];

        for i in 0..1000 {
            records.push(record(EMR_EXCLUDECLIPRECT, &[i, i, i + 1, i + 1]));
            records.extend(next.clone());
        }

        records.push(record(crate::support::EMR_RECTANGLE, &[0, 0, 9, 9]));
        let svg = convert(records).expect("conversion failed");

        let count = svg.matches("<clipPath").count();
        assert!((100..400).contains(&count), "{desc}: {count}");
    }
}

#[test]
fn pattern_brushes_with_a_broken_bitmap_do_not_panic() {
    // (description, DIB header with whatever follows it)
    let cases: [(&str, &[i32]); 7] = [
        ("no color table", &[40, 8, 8, 0x0001_0001, 0, 0, 0, 0, 0, 0]),
        ("half a table", &[40, 8, 8, 0x0001_0001, 0, 0, 0, 0, 0, 0, 0]),
        ("no pixels for 32 bits", &[
            40,
            i32::MAX,
            i32::MIN,
            0x0020_0001,
            0,
            0,
            0,
            0,
            0,
            0,
        ]),
        ("too many colors", &[40, 8, 8, 0x0018_0001, 0, 0, 0, 0, -1, 0]),
        ("core header, no width", &[12, 0x0008_0000, 0x0001_0001]),
        ("core header, 1 bit", &[12, 0x0008_0008, 0x0001_0001]),
        ("core header, 24 bits", &[12, 0x0008_0008, 0x0018_0001]),
    ];

    for (desc, dib) in cases {
        for record_type in [EMR_CREATEMONOBRUSH, EMR_CREATEDIBPATTERNBRUSHPT] {
            for usage in 0..=2 {
                let size = i32::try_from(dib.len() * 4).unwrap();
                let mut params = vec![1, usage, 32, size, 32 + size, 0];
                params.extend(dib);

                let svg = convert(vec![
                    record(record_type, &params),
                    record(EMR_SELECTOBJECT, &[1]),
                    record(crate::support::EMR_RECTANGLE, &[10, 20, 30, 40]),
                ])
                .unwrap_or_else(|err| panic!("{desc}: {err}"));

                assert!(svg.contains("<rect "), "{desc}: {svg}");
            }
        }
    }
}

/// A record of a few bytes must not repeat a bitmap that an earlier one
/// has brought along.
#[test]
fn repeated_pattern_fills_share_one_bitmap() {
    const EMR_SETTEXTCOLOR: u32 = 0x0000_0018;
    const EMR_SETBRUSHORGEX: u32 = 0x0000_000D;

    for record_type in [EMR_CREATEMONOBRUSH, EMR_CREATEDIBPATTERNBRUSHPT] {
        let mut params = vec![1, 0, 32, 48, 80, 4096];
        params.extend([40, 128, 256, 0x0001_0001, 0, 0, 0, 0, 0, 0]);
        params.extend([0, 0x00FF_FFFF]);
        params.extend([0x55; 1024]);
        let mut records =
            vec![record(record_type, &params), record(EMR_SELECTOBJECT, &[1])];

        for i in 0..100 {
            records.push(record(EMR_SETTEXTCOLOR, &[i]));
            records.push(record(EMR_SETBRUSHORGEX, &[i, i]));
            records
                .push(record(crate::support::EMR_RECTANGLE, &[10, 20, 30, 40]));
        }

        let svg = convert(records).expect("conversion failed");

        assert_eq!(svg.matches("<image").count(), 1, "{record_type:#X}");
        assert!(svg.len() < 100_000, "{record_type:#X}: {}", svg.len());
    }
}

#[test]
fn repeated_hatched_fills_share_one_pattern() {
    let rectangle = record(crate::support::EMR_RECTANGLE, &[10, 20, 30, 40]);
    let brush = |color: i32| {
        // BS_HATCHED (2) with HS_CROSS (4).
        record(EMR_CREATEBRUSHINDIRECT, &[1, 2, color, 4])
    };
    let select = record(EMR_SELECTOBJECT, &[1]);

    let mut records = vec![brush(0x0000_00FF), select.clone()];
    records.extend(vec![rectangle.clone(); 50]);
    records.extend([brush(0x0000_FF00), select, rectangle]);

    let svg = convert(records).expect("conversion failed");

    assert_eq!(svg.matches("<rect ").count(), 51, "{svg}");
    // One pattern per distinct brush, not per filled shape.
    assert_eq!(svg.matches("<pattern ").count(), 2, "{svg}");

    let mut uses = svg
        .split("<pattern ")
        .skip(1)
        .map(|pattern| {
            let id = pattern.split('"').nth(3).expect("id missing");
            svg.matches(&format!(r#"fill="url(#{id})""#)).count()
        })
        .collect::<Vec<_>>();
    uses.sort_unstable();
    assert_eq!(uses, [1, 50], "{svg}");
}

#[test]
fn invisible_sub_shapes_emit_no_element() {
    struct TestCase {
        desc: &'static str,
        record: Vec<u8>,
        expected_elements: usize,
        expected_shape: &'static str,
    }

    let cases = [
        TestCase {
            desc: "EMR_POLYPOLYLINE16 with one-point polylines",
            record: record(EMR_POLYPOLYLINE16, &[
                0,
                0,
                100,
                100,
                4,
                5,
                1,
                2,
                1,
                1,
                point_s(1, 1),
                point_s(2, 2),
                point_s(3, 3),
                point_s(4, 4),
                point_s(5, 5),
            ]),
            expected_elements: 1,
            expected_shape: "M 2 2 L 3 3",
        },
        TestCase {
            desc: "EMR_POLYPOLYLINE with one-point polylines",
            record: record(EMR_POLYPOLYLINE, &[
                0, 0, 100, 100, 3, 4, 1, 2, 1, 1, 1, 2, 2, 3, 3, 4, 4,
            ]),
            expected_elements: 1,
            expected_shape: "M 2 2 L 3 3",
        },
        TestCase {
            desc: "EMR_POLYPOLYLINE16 with a three-point polyline",
            record: record(EMR_POLYPOLYLINE16, &[
                0,
                0,
                100,
                100,
                2,
                4,
                1,
                3,
                point_s(1, 1),
                point_s(2, 2),
                point_s(3, 3),
                point_s(4, 4),
            ]),
            expected_elements: 1,
            expected_shape: "M 2 2 L 3 3 L 4 4",
        },
        TestCase {
            desc: "EMR_POLYPOLYLINE with a three-point polyline",
            record: record(EMR_POLYPOLYLINE, &[
                0, 0, 100, 100, 2, 4, 1, 3, 1, 1, 2, 2, 3, 3, 4, 4,
            ]),
            expected_elements: 1,
            expected_shape: "M 2 2 L 3 3 L 4 4",
        },
        TestCase {
            desc: "EMR_POLYPOLYGON16 with empty polygons",
            record: record(EMR_POLYPOLYGON16, &[
                0,
                0,
                100,
                100,
                4,
                2,
                0,
                2,
                0,
                0,
                point_s(2, 2),
                point_s(3, 3),
            ]),
            expected_elements: 1,
            expected_shape: r#"points="2,2 3,3""#,
        },
        TestCase {
            // Its line caps can still draw a dot.
            desc: "EMR_POLYPOLYGON16 with a one-point polygon",
            record: record(EMR_POLYPOLYGON16, &[
                0,
                0,
                100,
                100,
                2,
                3,
                1,
                2,
                point_s(1, 1),
                point_s(2, 2),
                point_s(3, 3),
            ]),
            expected_elements: 1,
            expected_shape: "M 1 1 Z M 2 2 L 3 3 Z",
        },
    ];

    for (i, case) in cases.into_iter().enumerate() {
        let svg = convert(vec![case.record]).unwrap_or_else(|err| {
            panic!("case {i}: {}: conversion failed: {err}", case.desc)
        });

        assert_eq!(
            svg.matches("<path ").count() + svg.matches("<polygon ").count(),
            case.expected_elements,
            "case {i}: {}: {svg}",
            case.desc,
        );
        // The remaining shape must still use its own points.
        assert!(
            svg.contains(case.expected_shape),
            "case {i}: {}: wrong points: {svg}",
            case.desc,
        );
    }
}

#[test]
fn text_with_undefined_space_still_converts() {
    // 0x8000000D is the stock SYSTEM_FONT.
    let select_font = record(EMR_SELECTOBJECT, &[STOCK_OBJECT_BASE + 13]);
    let text = |params: &[i32]| record(EMR_EXTTEXTOUTW, params);
    let hi = i32::from(b'i') << 16 | i32::from(b'H');

    let cases = [
        (
            "Fields packed without a gap",
            text(&[
                0, 0, 0, 0, 1, 0, 0, 7, 9, 2, 60, 0, 64, // fixed fields
                hi, 5, 5,
            ]),
        ),
        (
            "Gaps before the string and the spacing array",
            text(&[
                0, 0, 0, 0, 1, 0, 0, 7, 9, 2, 68, 0, 76, // fixed fields
                -1, -1, hi, -1, 5, 5,
            ]),
        ),
        (
            "Gap one word too short for a rectangle",
            text(&[
                0, 0, 0, 0, 1, 0, 0, 7, 9, 2, 72, 0, 76, // fixed fields
                -1, -1, -1, hi, 5, 5,
            ]),
        ),
        ("Gap two bytes too short for a rectangle", {
            let mut data = text(&[0, 0, 0, 0, 1, 0, 0, 7, 9, 2, 74, 0, 80]);
            data.extend([0xFF; 14]);
            data.extend(*b"H\0i\0");
            data.extend([0xFF; 2]);
            data.extend([5, 0, 0, 0, 5, 0, 0, 0]);
            data[4] = 88; // Size
            data
        }),
        (
            "Rectangle followed by a gap",
            text(&[
                0, 0, 0, 0, 1, 0, 0, 7, 9, 2, 80, 0, 1, 2, 3, 4, 84, -1, hi, 5,
                5,
            ]),
        ),
        (
            "Optional rectangle present",
            text(&[
                0, 0, 0, 0, 1, 0, 0, 7, 9, 2, 76, 0, 1, 2, 3, 4, 80, hi, 5, 5,
            ]),
        ),
    ];

    for (desc, text_record) in cases {
        let svg = convert(vec![select_font.clone(), text_record])
            .unwrap_or_else(|err| panic!("{desc}: conversion failed: {err}"));

        assert!(svg.contains(r#"x="7" y="9">Hi</text>"#), "{desc}: {svg}");
    }
}

#[test]
fn block_transfers_with_a_broken_bitmap_do_not_panic() {
    const EMR_BITBLT: u32 = 0x0000_004C;
    const EMR_STRETCHBLT: u32 = 0x0000_004D;
    const EMR_SETDIBITSTODEVICE: u32 = 0x0000_0050;
    const EMR_STRETCHDIBITS: u32 = 0x0000_0051;
    const EMR_TRANSPARENTBLT: u32 = 0x0000_0074;
    const SRCAND: i32 = 0x0088_00C6;
    const SRCCOPY: i32 = 0x00CC_0020;

    // No header has this size.
    const NO_HEADER: &[i32] = &[7];

    let bitmaps = [
        NO_HEADER,
        &[40, 0, 0, 0x0020_0001, 0, 0, 0, 0, 0, 0],
        // The parser accepts a width of 0 only in this header.
        &[12, 0x0001_0000, 0x0018_0001],
        &[40, i32::MAX, i32::MIN, 0x0020_0001, 0, 0, 0, 0, 0, 0],
        &[40, i32::MIN, i32::MAX, 0x0010_0001, 0, 0, 0, 0, 0, 0],
        // Masks that are empty or cover all bits.
        &[40, 1, 1, 0x0020_0001, 3, 0, 0, 0, 0, 0, 0, -1, 1],
        &[40, i32::MAX, i32::MAX, 0x0001_0001, 0, 0, 0, 0, 0, 0, 0, 0],
        &[12, 0x0008_0008, 0x0018_0001],
    ];
    let areas = [[0, 0, 1, 1], [i32::MIN, i32::MIN, i32::MAX, i32::MAX]];

    for bitmap in bitmaps {
        let size = i32::try_from(bitmap.len() * 4).unwrap();

        for area in areas {
            let [x, y, cx, cy] = area;
            // Bounds, destination, and the operation or transparent color.
            let mut start = vec![0, 0, 9, 9, x, y, cx, cy, SRCCOPY, x, y];
            // XformSrc, BkColorSrc and UsageSrc
            start.extend([0; 8]);
            let block = |record_type: u32, header: i32, end: &[i32]| {
                let mut params = start.clone();
                params.extend([header, size, header + size, 4]);
                params.extend(end);
                params.extend(bitmap);
                params.push(0);
                record(record_type, &params)
            };
            let mut scans = vec![0, 0, 9, 9, x, y, x, y, cx, cy];
            scans.extend([76, size, 76 + size, 4, 0, 1, -1]);
            scans.extend(bitmap);
            scans.push(0);
            let mut stretch = vec![0, 0, 9, 9, x, y, x, y, cx, cy];
            stretch.extend([80, size, 80 + size, 4, 0, SRCAND, cx, cy]);
            stretch.extend(bitmap);
            stretch.push(0);

            for transfer in [
                block(EMR_BITBLT, 100, &[]),
                block(EMR_STRETCHBLT, 108, &[cx, cy]),
                block(EMR_TRANSPARENTBLT, 108, &[cx, cy]),
                record(EMR_SETDIBITSTODEVICE, &scans),
                record(EMR_STRETCHDIBITS, &stretch),
            ] {
                let output = convert(vec![transfer]);

                if bitmap == NO_HEADER {
                    assert!(
                        output.as_ref().is_ok_and(|v| !v.contains("<image")),
                        "{area:?}: {output:?}",
                    );
                    continue;
                }

                assert!(
                    output.is_err() || output.is_ok_and(|v| v.len() < 4096),
                    "{bitmap:?}, {area:?}",
                );
            }
        }
    }
}
