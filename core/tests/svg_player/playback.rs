//! Checks that the state of the playback device context (path bracket,
//! transforms, selected objects) reaches the elements that are drawn.

use emf_core::{
    converter::{ConvertError, convert_to_svg},
    parser::RecordType,
};

use crate::support::{EMR_EOF, EMR_RECTANGLE, emf_binary, record};

const EMR_POLYBEZIER: u32 = 0x0000_0002;
const EMR_POLYGON: u32 = 0x0000_0003;
const EMR_POLYLINE: u32 = 0x0000_0004;
const EMR_POLYBEZIERTO: u32 = 0x0000_0005;
const EMR_POLYLINETO: u32 = 0x0000_0006;
const EMR_POLYPOLYLINE: u32 = 0x0000_0007;
const EMR_SETARCDIRECTION: u32 = 0x0000_0039;
const EMR_SETWINDOWEXTEX: u32 = 0x0000_0009;
const EMR_SETWINDOWORGEX: u32 = 0x0000_000A;
const EMR_SETVIEWPORTEXTEX: u32 = 0x0000_000B;
const EMR_SETVIEWPORTORGEX: u32 = 0x0000_000C;
const EMR_SETMITERLIMIT: u32 = 0x0000_003A;
const EMR_SETMAPMODE: u32 = 0x0000_0011;
const EMR_MOVETOEX: u32 = 0x0000_001B;
const EMR_SCALEVIEWPORTEXTEX: u32 = 0x0000_001F;
const EMR_SCALEWINDOWEXTEX: u32 = 0x0000_0020;
const EMR_SAVEDC: u32 = 0x0000_0021;
const EMR_RESTOREDC: u32 = 0x0000_0022;
const EMR_SETWORLDTRANSFORM: u32 = 0x0000_0023;
const EMR_MODIFYWORLDTRANSFORM: u32 = 0x0000_0024;
const EMR_SELECTOBJECT: u32 = 0x0000_0025;
const EMR_CREATEPEN: u32 = 0x0000_0026;
const EMR_DELETEOBJECT: u32 = 0x0000_0028;
const EMR_SETTEXTCOLOR: u32 = 0x0000_0018;
const EMR_SETBKCOLOR: u32 = 0x0000_0019;
const EMR_SETROP2: u32 = 0x0000_0014;
const EMR_SETTEXTALIGN: u32 = 0x0000_0016;
const EMR_SETBRUSHORGEX: u32 = 0x0000_000D;
const EMR_CREATEMONOBRUSH: u32 = 0x0000_005D;
const EMR_CREATEDIBPATTERNBRUSHPT: u32 = 0x0000_005E;
const EMR_CREATEBRUSHINDIRECT: u32 = 0x0000_0027;
const EMR_OFFSETCLIPRGN: u32 = 0x0000_001A;
const EMR_SETMETARGN: u32 = 0x0000_001C;
const EMR_EXCLUDECLIPRECT: u32 = 0x0000_001D;
const EMR_INTERSECTCLIPRECT: u32 = 0x0000_001E;
const EMR_SELECTCLIPPATH: u32 = 0x0000_0043;
const EMR_FILLRGN: u32 = 0x0000_0047;
const EMR_FRAMERGN: u32 = 0x0000_0048;
const EMR_INVERTRGN: u32 = 0x0000_0049;
const EMR_PAINTRGN: u32 = 0x0000_004A;
const EMR_EXTSELECTCLIPRGN: u32 = 0x0000_004B;
const EMR_ANGLEARC: u32 = 0x0000_0029;
const EMR_ELLIPSE: u32 = 0x0000_002A;
const EMR_POLYPOLYGON: u32 = 0x0000_0008;
const EMR_SETPIXELV: u32 = 0x0000_000F;
const EMR_SETPOLYFILLMODE: u32 = 0x0000_0013;
const EMR_POLYDRAW: u32 = 0x0000_0038;
const EMR_POLYDRAW16: u32 = 0x0000_005C;
const EMR_ROUNDRECT: u32 = 0x0000_002C;
const EMR_ARC: u32 = 0x0000_002D;
const EMR_CHORD: u32 = 0x0000_002E;
const EMR_PIE: u32 = 0x0000_002F;
const EMR_ARCTO: u32 = 0x0000_0037;
const EMR_LINETO: u32 = 0x0000_0036;
const EMR_BEGINPATH: u32 = 0x0000_003B;
const EMR_ENDPATH: u32 = 0x0000_003C;
const EMR_CLOSEFIGURE: u32 = 0x0000_003D;
const EMR_FILLPATH: u32 = 0x0000_003E;
const EMR_STROKEANDFILLPATH: u32 = 0x0000_003F;
const EMR_STROKEPATH: u32 = 0x0000_0040;
const EMR_ABORTPATH: u32 = 0x0000_0044;
const EMR_BITBLT: u32 = 0x0000_004C;
const EMR_STRETCHBLT: u32 = 0x0000_004D;
const EMR_SETDIBITSTODEVICE: u32 = 0x0000_0050;
const EMR_STRETCHDIBITS: u32 = 0x0000_0051;
const EMR_EXTCREATEFONTINDIRECTW: u32 = 0x0000_0052;
const EMR_EXTTEXTOUTA: u32 = 0x0000_0053;
const EMR_EXTTEXTOUTW: u32 = 0x0000_0054;
const EMR_POLYBEZIER16: u32 = 0x0000_0055;
const EMR_POLYGON16: u32 = 0x0000_0056;
const EMR_POLYLINE16: u32 = 0x0000_0057;
const EMR_POLYBEZIERTO16: u32 = 0x0000_0058;
const EMR_POLYLINETO16: u32 = 0x0000_0059;
const EMR_POLYPOLYLINE16: u32 = 0x0000_005A;
const EMR_POLYPOLYGON16: u32 = 0x0000_005B;
const EMR_EXTCREATEPEN: u32 = 0x0000_005F;
const EMR_POLYTEXTOUTA: u32 = 0x0000_0060;
const EMR_POLYTEXTOUTW: u32 = 0x0000_0061;
const EMR_SMALLTEXTOUT: u32 = 0x0000_006C;
const EMR_ALPHABLEND: u32 = 0x0000_0072;
const EMR_TRANSPARENTBLT: u32 = 0x0000_0074;

const GM_COMPATIBLE: i32 = 1;
const GM_ADVANCED: i32 = 2;
const MM_TEXT: i32 = 1;
const MM_ISOTROPIC: i32 = 7;
const MM_ANISOTROPIC: i32 = 8;
const MWT_RIGHTMULTIPLY: i32 = 3;
const SYSTEM_FONT: i32 = i32::MIN + 0x0D;

fn convert(mut records: Vec<Vec<u8>>) -> Result<String, ConvertError> {
    records.push(record(EMR_EOF, &[0, 0]));

    convert_to_svg(emf_binary(100, 100, &records).as_slice())
        .map(|svg| String::from_utf8(svg).expect("SVG output is not UTF-8"))
}

fn draw(records: Vec<Vec<u8>>) -> String {
    convert(records).expect("conversion failed")
}

/// Returns the values of every attribute called `name`, in document order.
fn attributes<'a>(svg: &'a str, name: &str) -> Vec<&'a str> {
    svg.split(&format!(r#" {name}=""#))
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap_or_default())
        .collect()
}

fn path_data(records: Vec<Vec<u8>>) -> Vec<String> {
    attributes(&draw(records), "d").into_iter().map(str::to_owned).collect()
}

/// Turns by about 53 degrees, with coordinates that stay integers for
/// multiples of five.
const ROTATION: [f32; 6] = [0.6, 0.8, -0.8, 0.6, 0.0, 0.0];

fn point_s(x: i16, y: i16) -> i32 {
    i32::from(y) << 16 | i32::from(x.cast_unsigned())
}

/// Builds a record of Bounds, the number of points and the points.
fn points(record_type: u32, points: &[(i32, i32)]) -> Vec<u8> {
    let mut params = vec![0, 0, 100, 100];
    params.push(i32::try_from(points.len()).expect("too many points"));
    params.extend(points.iter().flat_map(|(x, y)| [*x, *y]));
    record(record_type, &params)
}

/// The 16-bit variant of `points`.
fn points_16(record_type: u32, points: &[(i16, i16)]) -> Vec<u8> {
    let mut params = vec![0, 0, 100, 100];
    params.push(i32::try_from(points.len()).expect("too many points"));
    params.extend(points.iter().map(|(x, y)| point_s(*x, *y)));
    record(record_type, &params)
}

/// Wraps `records` in a path bracket and strokes the path.
fn stroked_path(records: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let mut all = vec![record(EMR_BEGINPATH, &[])];
    all.extend_from_slice(records);
    all.push(record(EMR_ENDPATH, &[]));
    all.push(record(EMR_STROKEPATH, &[0, 0, 100, 100]));
    all
}

fn transform(m: [f32; 6]) -> Vec<i32> {
    m.map(|v| v.to_bits().cast_signed()).to_vec()
}

fn set_world(m: [f32; 6]) -> Vec<u8> {
    record(EMR_SETWORLDTRANSFORM, &transform(m))
}

fn modify_world(m: [f32; 6], mode: i32) -> Vec<u8> {
    let mut params = transform(m);
    params.push(mode);
    record(EMR_MODIFYWORLDTRANSFORM, &params)
}

/// Creates the font "A" at index 1 of the object table.
fn create_font(height: i32, escapement: i32, orientation: i32) -> Vec<u8> {
    let mut params = vec![1, height, 0, escapement, orientation, 400, 0, 0];
    params.push(i32::from(b'A'));
    params.resize(81, 0);
    record(EMR_EXTCREATEFONTINDIRECTW, &params)
}

/// Draws "Hi" at (`x`, `y`) in the compatible graphics mode.
fn text(x: i32, y: i32) -> Vec<u8> {
    text_in_mode(GM_COMPATIBLE, x, y)
}

fn text_in_mode(graphics_mode: i32, x: i32, y: i32) -> Vec<u8> {
    record(EMR_EXTTEXTOUTW, &[
        0,
        0,
        0,
        0,
        graphics_mode,
        0,
        0,
        x,
        y,
        2,
        60,
        0,
        64,
        0x0069_0048,
        5,
        5,
    ])
}

/// Packs bytes into the parameters of a record.
fn packed(bytes: &[u8]) -> Vec<i32> {
    bytes
        .chunks(4)
        .map(|chunk| {
            let mut word = [0; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            i32::from_le_bytes(word)
        })
        .collect()
}

fn utf16(string: &str) -> Vec<u8> {
    string.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// Draws strings of (x, y, number of characters, bytes). The strings and
/// spacing arrays follow behind the fixed parts of all strings, like in the
/// files that GDI writes.
fn poly_text(record_type: u32, texts: &[(i32, i32, usize, &[u8])]) -> Vec<u8> {
    let int = |v: usize| i32::try_from(v).expect("too long");
    let mut params = vec![0, 0, 0, 0, GM_COMPATIBLE, 0, 0, int(texts.len())];
    let mut variable = vec![];
    let start = 8 + 4 * (params.len() + 10 * texts.len());

    for (x, y, chars, bytes) in texts {
        let off_string = start + 4 * variable.len();
        variable.extend(packed(bytes));
        let off_dx = start + 4 * variable.len();
        variable.extend(vec![5; *chars]);
        params.extend([*x, *y, int(*chars), int(off_string), 0]);
        params.extend([0, 0, 0, 0, int(off_dx)]);
    }

    params.extend(variable);
    record(record_type, &params)
}

/// Returns the position of the first character and the content of each `text`
/// element.
fn texts(svg: &str) -> Vec<(&str, &str, &str)> {
    let first = |tag, name| {
        attributes(tag, name)[0].split(' ').next().unwrap_or_default()
    };

    svg.split("<text")
        .skip(1)
        .map(|rest| {
            let (tag, content) = rest.split_once('>').expect("broken element");
            let content = content.split('<').next().unwrap_or_default();

            (first(tag, "x"), first(tag, "y"), content)
        })
        .collect()
}

#[test]
fn all_text_records_draw_their_strings() {
    const ETO_NO_RECT: i32 = 0x0100;
    const ETO_SMALL_CHARS: i32 = 0x0200;

    let small = |chars, options: i32, bounds: &[i32], bytes: &[u8]| {
        let mut params = vec![7, 9, chars, options, GM_COMPATIBLE, 0, 0];
        params.extend(bounds);
        params.extend(packed(bytes));
        record(EMR_SMALLTEXTOUT, &params)
    };
    let ansi = |bytes: &[u8]| {
        let chars = i32::try_from(bytes.len()).expect("too long");
        let string = packed(bytes);
        let off_dx = 76 + 4 * i32::try_from(string.len()).expect("too long");
        let mut params = vec![0, 0, 0, 0, GM_COMPATIBLE, 0, 0, 7, 9, chars, 76];
        params.extend([0, 0, 0, 0, 0, off_dx]);
        params.extend(string);
        params.extend(vec![5; bytes.len()]);
        record(EMR_EXTTEXTOUTA, &params)
    };
    // The font "A" for Russian text.
    let russian_font = || {
        let mut params = vec![1, 10, 0, 0, 0, 400, 0xCC << 24, 0];
        params.push(i32::from(b'A'));
        params.resize(81, 0);
        record(EMR_EXTCREATEFONTINDIRECTW, &params)
    };
    let hi = utf16("Hi");
    let mut wide = vec![0, 0, 0, 0, GM_COMPATIBLE, 0, 0, 7, 9, 2, 76];
    wide.extend([0, 0, 0, 0, 0, 80]);
    wide.extend(packed(&utf16("\u{3042}\u{E9}")));
    wide.extend([5, 5]);

    // (description, records, expected)
    let cases = [
        (
            "EMR_SMALLTEXTOUT of UTF-16",
            vec![small(2, ETO_NO_RECT, &[], &hi)],
            vec![("7", "9", "Hi")],
        ),
        (
            "EMR_SMALLTEXTOUT without a character",
            vec![small(0, ETO_NO_RECT, &[], &[])],
            vec![],
        ),
        (
            "EMR_EXTTEXTOUTW beyond ASCII",
            vec![record(EMR_EXTTEXTOUTW, &wide)],
            vec![("7", "9", "\u{3042}\u{E9}")],
        ),
        (
            "EMR_EXTTEXTOUTW without a character",
            vec![record(EMR_EXTTEXTOUTW, &[
                0,
                0,
                0,
                0,
                GM_COMPATIBLE,
                0,
                0,
                7,
                9,
                0,
                76,
                0,
                0,
                0,
                0,
                0,
                76,
            ])],
            vec![],
        ),
        (
            "EMR_SMALLTEXTOUT with bounds",
            vec![small(2, 0, &[1, 2, 3, 4], &hi)],
            vec![("7", "9", "Hi")],
        ),
        (
            "EMR_SMALLTEXTOUT of 8-bit characters",
            vec![small(3, ETO_NO_RECT | ETO_SMALL_CHARS, &[], b"Hi\xE9")],
            vec![("7", "9", "Hi\u{E9}")],
        ),
        ("EMR_EXTTEXTOUTA", vec![ansi(b"Hi\xE9")], vec![(
            "7", "9", "Hi\u{E9}",
        )]),
        (
            "EMR_EXTTEXTOUTA with the character set of the font",
            vec![
                russian_font(),
                record(EMR_SELECTOBJECT, &[1]),
                ansi(b"Hi\xE9"),
            ],
            vec![("7", "9", "Hi\u{439}")],
        ),
        (
            "EMR_POLYTEXTOUTA with the character set of the font",
            vec![
                russian_font(),
                record(EMR_SELECTOBJECT, &[1]),
                poly_text(EMR_POLYTEXTOUTA, &[(7, 9, 3, b"Hi\xE9")]),
            ],
            vec![("7", "9", "Hi\u{439}")],
        ),
        (
            "EMR_POLYTEXTOUTA",
            vec![poly_text(EMR_POLYTEXTOUTA, &[
                (1, 2, 2, b"Hi"),
                (3, 4, 0, b""),
                (5, 6, 5, b"there"),
            ])],
            vec![("1", "2", "Hi"), ("5", "6", "there")],
        ),
        (
            "EMR_POLYTEXTOUTA without a character and its offsets",
            vec![record(
                EMR_POLYTEXTOUTA,
                &[&[0, 0, 0, 0, GM_COMPATIBLE, 0, 0, 1, 3, 4][..], &[0; 8]]
                    .concat(),
            )],
            vec![],
        ),
        (
            "EMR_POLYTEXTOUTW",
            vec![poly_text(EMR_POLYTEXTOUTW, &[
                (1, 2, 2, &hi),
                (5, 6, 5, &utf16("there")),
            ])],
            vec![("1", "2", "Hi"), ("5", "6", "there")],
        ),
    ];

    for (desc, mut records, expected) in cases {
        // What follows shows whether the record has ended in time.
        records.push(record(EMR_RECTANGLE, &[10, 20, 40, 60]));
        let svg = draw(records);

        assert_eq!(texts(&svg), expected, "{desc}: {svg}");
        assert_eq!(svg.matches("<rect ").count(), 1, "{desc}: {svg}");
    }
}

#[test]
fn all_text_records_follow_their_graphics_mode() {
    const ETO_NO_RECT: i32 = 0x0100;
    /// The bytes of iGraphicsMode, which all of the records have in common.
    const MODE: core::ops::Range<usize> = 24..28;

    let hi = utf16("Hi");
    let records = [
        (
            "EMR_EXTTEXTOUTA",
            record(
                EMR_EXTTEXTOUTA,
                &[&[0, 0, 0, 0, GM_COMPATIBLE, 0, 0, 7, 9, 1, 76][..], &[
                    0,
                    0,
                    0,
                    0,
                    0,
                    80,
                    i32::from(b'H'),
                    5,
                ]]
                .concat(),
            ),
        ),
        ("EMR_POLYTEXTOUTA", poly_text(EMR_POLYTEXTOUTA, &[(7, 9, 2, b"Hi")])),
        ("EMR_POLYTEXTOUTW", poly_text(EMR_POLYTEXTOUTW, &[(7, 9, 2, &hi)])),
        (
            "EMR_SMALLTEXTOUT",
            record(
                EMR_SMALLTEXTOUT,
                &[
                    &[7, 9, 2, ETO_NO_RECT, GM_COMPATIBLE, 0, 0][..],
                    &packed(&hi),
                ]
                .concat(),
            ),
        ),
    ];

    for (desc, text) in records {
        // Only the advanced mode mirrors text on a y axis pointing up.
        for (mode, count) in [(GM_COMPATIBLE, 0), (GM_ADVANCED, 1)] {
            let mut text = text.clone();
            text[MODE].copy_from_slice(&mode.to_le_bytes());
            let svg = draw(vec![
                record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
                record(EMR_SETWINDOWEXTEX, &[100, -100]),
                record(EMR_SETVIEWPORTEXTEX, &[100, 100]),
                text,
            ]);

            assert_eq!(texts(&svg).len(), 1, "{desc}, {mode}: {svg}");
            assert_eq!(
                attributes(&svg, "transform").len(),
                count,
                "{desc}, {mode}: {svg}",
            );
        }
    }
}

#[test]
fn lines_and_curves_are_drawn_in_and_outside_of_a_path() {
    let cases = [
        ("EMR_LINETO", record(EMR_LINETO, &[3, 4]), "M 1 2 L 3 4"),
        (
            "EMR_POLYLINETO",
            points(EMR_POLYLINETO, &[(3, 4), (5, 6)]),
            "M 1 2 L 3 4 L 5 6",
        ),
        (
            "EMR_POLYLINETO16",
            points_16(EMR_POLYLINETO16, &[(3, 4), (5, 6)]),
            "M 1 2 L 3 4 L 5 6",
        ),
        (
            "EMR_POLYBEZIERTO",
            points(EMR_POLYBEZIERTO, &[(3, 4), (5, 6), (7, 8)]),
            "M 1 2 C 3 4 5 6 7 8",
        ),
        (
            "EMR_POLYBEZIERTO16",
            points_16(EMR_POLYBEZIERTO16, &[(3, 4), (5, 6), (7, 8)]),
            "M 1 2 C 3 4 5 6 7 8",
        ),
        (
            "EMR_POLYLINE",
            points(EMR_POLYLINE, &[(3, 4), (5, 6)]),
            "M 3 4 L 5 6",
        ),
        (
            "EMR_POLYLINE16",
            points_16(EMR_POLYLINE16, &[(3, 4), (5, 6)]),
            "M 3 4 L 5 6",
        ),
        (
            "EMR_POLYBEZIER",
            points(EMR_POLYBEZIER, &[(1, 1), (3, 4), (5, 6), (7, 8)]),
            "M 1 1 C 3 4 5 6 7 8",
        ),
        (
            "EMR_POLYBEZIER16",
            points_16(EMR_POLYBEZIER16, &[(1, 1), (3, 4), (5, 6), (7, 8)]),
            "M 1 1 C 3 4 5 6 7 8",
        ),
    ];

    for (desc, drawing, expected) in cases {
        let start = record(EMR_MOVETOEX, &[1, 2]);

        assert_eq!(
            path_data(vec![start.clone(), drawing.clone()]),
            [expected],
            "{desc} outside of a path",
        );

        let mut records = vec![start];
        records.extend(stroked_path(&[drawing]));
        assert_eq!(path_data(records), [expected], "{desc} in a path");
    }
}

#[test]
fn polylines_are_separate_elements_only_outside_of_a_path() {
    let cases = [
        (
            "EMR_POLYPOLYLINE",
            record(EMR_POLYPOLYLINE, &[
                0, 0, 100, 100, 2, 4, 2, 2, 1, 2, 3, 4, 5, 6, 7, 8,
            ]),
        ),
        (
            "EMR_POLYPOLYLINE16",
            record(EMR_POLYPOLYLINE16, &[
                0,
                0,
                100,
                100,
                2,
                4,
                2,
                2,
                point_s(1, 2),
                point_s(3, 4),
                point_s(5, 6),
                point_s(7, 8),
            ]),
        ),
    ];

    for (desc, drawing) in cases {
        assert_eq!(
            path_data(vec![drawing.clone()]),
            ["M 1 2 L 3 4", "M 5 6 L 7 8"],
            "{desc} outside of a path",
        );
        assert_eq!(
            path_data(stroked_path(&[drawing])),
            ["M 1 2 L 3 4 M 5 6 L 7 8"],
            "{desc} in a path",
        );
    }
}

#[test]
fn path_records_depend_on_the_path_bracket() {
    let line = || {
        [record(EMR_MOVETOEX, &[1, 2]), record(EMR_LINETO, &[3, 4])].concat()
    };
    let begin = || record(EMR_BEGINPATH, &[]);
    let end = || record(EMR_ENDPATH, &[]);
    let close = || record(EMR_CLOSEFIGURE, &[]);
    let stroke = || record(EMR_STROKEPATH, &[0, 0, 100, 100]);

    for (desc, records, expected) in [
        (
            "a figure is closed in the bracket",
            vec![begin(), line(), close(), end(), stroke()],
            "M 1 2 L 3 4 Z",
        ),
        (
            "a figure is not closed behind the bracket",
            vec![begin(), line(), end(), close(), stroke()],
            "M 1 2 L 3 4",
        ),
    ] {
        assert_eq!(path_data(records), [expected], "{desc}");
    }

    for (desc, record_type) in [
        ("EMR_FILLPATH", EMR_FILLPATH),
        ("EMR_STROKEANDFILLPATH", EMR_STROKEANDFILLPATH),
        ("EMR_STROKEPATH", EMR_STROKEPATH),
    ] {
        let early = record(record_type, &[0, 0, 100, 100]);

        assert_eq!(
            path_data(vec![begin(), line(), early, end(), stroke()]),
            ["M 1 2 L 3 4"],
            "{desc} leaves an unfinished path alone",
        );
    }

    let svg = draw(vec![
        begin(),
        line(),
        record(EMR_SELECTCLIPPATH, &[5]),
        end(),
        stroke(),
    ]);
    assert!(!svg.contains("clip-path"), "{svg}");
    assert_eq!(attributes(&svg, "d"), ["M 1 2 L 3 4"], "{svg}");

    let svg = draw(vec![
        record(EMR_INTERSECTCLIPRECT, &[10, 10, 30, 30]),
        begin(),
        line(),
        record(EMR_SELECTCLIPPATH, &[5]),
        end(),
        stroke(),
    ]);
    let elements = svg.split("</defs>").last().unwrap();
    assert_eq!(clip_path(&svg, elements), simple("10 10 20 20"), "{svg}");

    // The bracket stays open for the line that follows.
    for (desc, early) in [
        ("EMR_FILLPATH", record(EMR_FILLPATH, &[0, 0, 100, 100])),
        (
            "EMR_STROKEANDFILLPATH",
            record(EMR_STROKEANDFILLPATH, &[0, 0, 100, 100]),
        ),
        ("EMR_STROKEPATH", stroke()),
        ("EMR_SELECTCLIPPATH", record(EMR_SELECTCLIPPATH, &[5])),
    ] {
        assert_eq!(
            path_data(vec![
                begin(),
                record(EMR_MOVETOEX, &[1, 2]),
                early,
                record(EMR_LINETO, &[3, 4]),
                end(),
                stroke(),
            ]),
            ["M 1 2 L 3 4"],
            "{desc} does not end the bracket",
        );
    }
}

/// Wraps an EMF+ record in an EMR_COMMENT record.
fn emf_plus_comment(record_type: u16, flags: u16, data: &[u32]) -> Vec<u8> {
    const EMR_COMMENT: u32 = 0x0000_0046;

    let data_size = i32::try_from(4 * data.len()).expect("too long");
    let mut params = vec![
        16 + data_size,
        i32::from_le_bytes(*b"EMF+"),
        i32::from(flags) << 16 | i32::from(record_type),
        12 + data_size,
        data_size,
    ];
    params.extend(data.iter().map(|v| v.cast_signed()));
    record(EMR_COMMENT, &params)
}

#[test]
fn a_negative_size_mirrors_an_emf_plus_image() {
    const VERSION: u32 = 0xDBC0_1002;
    const UNIT_TYPE_PIXEL: u32 = 2;

    let draw_to = |destination: [f32; 4]| {
        let mut params = vec![u32::MAX, UNIT_TYPE_PIXEL];
        params.extend([0.0, 0.0, 2.0, 1.0].map(f32::to_bits));
        params.extend(destination.map(f32::to_bits));

        draw(vec![
            emf_plus_comment(0x4001, 0, &[VERSION, 0, 96, 96]),
            // A bitmap of 2 x 1 pixels in PixelFormat32bppARGB
            emf_plus_comment(0x4008, 5 << 8, &[
                VERSION,
                1,
                2,
                1,
                8,
                0x0026_200A,
                0,
                0xFFFF_0000,
                0xFF00_FF00,
            ]),
            emf_plus_comment(0x401A, 0, &params),
        ])
    };
    let upright = draw_to([10.0, 20.0, 40.0, 30.0]);
    let (start, picture) = upright
        .split_once(r#"<svg height="30" id="elem3""#)
        .expect("the picture is missing");

    // The opposite corner comes first.
    let mirrored = draw_to([50.0, 50.0, -40.0, -30.0]);
    let picture = picture.strip_suffix("</svg>").expect("no root element");
    let expected = format!(
        "{start}<g id=\"elem3\" transform=\"matrix(-1 0 0 -1 60 70)\"><svg \
         height=\"30\"{picture}</g></svg>",
    );

    assert_eq!(mirrored, expected);
}

#[test]
fn emf_records_of_an_emf_plus_only_file_need_to_be_announced() {
    const DUAL: u16 = 1;

    let header =
        |flags| emf_plus_comment(0x4001, flags, &[0xDBC0_1002, 0, 96, 96]);
    let get_dc = || emf_plus_comment(0x4004, 0, &[]);
    let clear = || emf_plus_comment(0x4009, 0, &[0]);
    let end = || emf_plus_comment(0x4002, 0, &[]);

    // (description, records, whether what follows is drawn)
    let cases = [
        ("EMF", vec![], true),
        ("EMF+ Dual", vec![header(DUAL)], true),
        ("EMF+ Only", vec![header(0)], false),
        ("EMF+ Only with EmfPlusGetDC", vec![header(0), get_dc()], true),
        (
            "EMF+ Only behind a later record",
            vec![header(0), get_dc(), clear()],
            false,
        ),
        ("EMF+ Only after the end", vec![header(0), end()], false),
        // Only the first header counts.
        ("Two headers", vec![header(DUAL), header(0)], true),
    ];

    let drawings = [
        ("a rectangle", record(EMR_RECTANGLE, &[10, 20, 40, 60])),
        // Blended with white paper, which must not show on its own.
        ("an inversion", draw_region(EMR_INVERTRGN, &[], &[[10, 20, 40, 60]])),
    ];

    for (desc, records, is_drawn) in cases {
        for (drawing_desc, drawing) in &drawings {
            let svg = draw([&records[..], &[drawing.clone()]].concat());

            assert_eq!(
                svg.contains("fill="),
                is_drawn,
                "{desc}, {drawing_desc}: {svg}",
            );
        }
    }
}

#[test]
fn emf_records_that_are_not_drawn_define_nothing() {
    const BLACK_BRUSH: i32 = i32::MIN + 4;
    const NOTSRCCOPY: i32 = 0x0033_0008;

    let bmi = [40, 2, 1, 1 | (32 << 16), 0, 0, 0, 0, 0, 0];
    let bits = [0x0001_0203, 0x00FF_0000];
    // Each of them refers to a filter, a mask or a clip path.
    let drawings = [
        ("EMR_BITBLT", bit_blt(NOTSRCCOPY)),
        (
            "EMR_FRAMERGN",
            draw_region(EMR_FRAMERGN, &[BLACK_BRUSH, 2, 3], &[[
                10, 20, 40, 60,
            ]]),
        ),
        ("EMR_TRANSPARENTBLT", transparent(&bmi, &bits, [0, 0, 2, 1])),
    ];

    for (desc, drawing) in drawings {
        let svg = draw(vec![drawing.clone()]);
        assert!(!attributes(&svg, "id").is_empty(), "{desc}: {svg}");

        let header = emf_plus_comment(0x4001, 0, &[0xDBC0_1002, 0, 96, 96]);
        let svg = draw(vec![header, drawing]);
        assert!(attributes(&svg, "id").is_empty(), "{desc}: {svg}");
    }
}

#[test]
fn emf_records_that_are_not_announced_do_not_change_the_state() {
    const GRAY_BRUSH: i32 = i32::MIN + 2;

    let header = || emf_plus_comment(0x4001, 0, &[0xDBC0_1002, 0, 96, 96]);
    let get_dc = || emf_plus_comment(0x4004, 0, &[]);
    let clear = || emf_plus_comment(0x4009, 0, &[0]);
    let rectangle = || record(EMR_RECTANGLE, &[10, 20, 40, 60]);
    // Draws with `ignored` in front of the first announced record, and between
    // two announced ones.
    let draw_with = |ignored: &[Vec<u8>]| {
        let announced = [get_dc(), rectangle()];
        let svg = draw(
            [&[header()], ignored, &announced, &[clear()], ignored, &announced]
                .concat(),
        );

        // The id of an element is the number of its record.
        svg.split(r#" id="elem"#)
            .map(|part| part.trim_start_matches(|c: char| c.is_ascii_digit()))
            .collect::<String>()
    };
    let expected = draw_with(&[]);
    assert_eq!(expected.matches("<rect").count(), 2, "{expected}");

    for (desc, ignored) in [
        ("A brush", vec![record(EMR_SELECTOBJECT, &[GRAY_BRUSH])]),
        ("An object that is missing", vec![record(EMR_SELECTOBJECT, &[1])]),
        ("A transform", vec![set_world([2.0, 0.0, 0.0, 2.0, 0.0, 0.0])]),
        ("An origin", vec![record(EMR_SETWINDOWORGEX, &[5, 5])]),
        ("A clipping region", vec![record(EMR_INTERSECTCLIPRECT, &[
            0, 0, 20, 30,
        ])]),
        ("A path", vec![record(EMR_BEGINPATH, &[])]),
        ("A record without its fields", vec![record(EMR_SETWINDOWORGEX, &[])]),
    ] {
        assert_eq!(draw_with(&ignored), expected, "{desc}");
    }
}

#[test]
fn a_context_that_is_saved_by_a_skipped_record_is_not_restored() {
    const GRAY_BRUSH: i32 = i32::MIN + 2;

    let save = || record(EMR_SAVEDC, &[]);

    // (description, skipped records, announced records, restored context,
    // color of the brush)
    let cases = [
        ("Skipped", vec![save()], vec![], -1, "#808080"),
        ("One of two", vec![save()], vec![save()], -2, "#808080"),
        ("Announced", vec![], vec![save()], -1, "#FFFFFF"),
    ];

    for (desc, skipped, announced, saved_dc, expected) in cases {
        let svg = draw(
            [
                vec![emf_plus_comment(0x4001, 0, &[0xDBC0_1002, 0, 96, 96])],
                skipped,
                vec![emf_plus_comment(0x4004, 0, &[])],
                announced,
                vec![
                    record(EMR_SELECTOBJECT, &[GRAY_BRUSH]),
                    record(EMR_RESTOREDC, &[saved_dc]),
                    record(EMR_RECTANGLE, &[10, 20, 40, 60]),
                ],
            ]
            .concat(),
        );

        assert_eq!(attributes(&svg, "fill"), [expected], "{desc}: {svg}");
    }
}

#[test]
fn a_saved_device_context_keeps_its_path() {
    let start = || {
        vec![
            record(EMR_BEGINPATH, &[]),
            record(EMR_MOVETOEX, &[1, 0]),
            record(EMR_LINETO, &[1, 9]),
        ]
    };
    let line = |x: i32| record(EMR_LINETO, &[x, 5]);
    let end = || record(EMR_ENDPATH, &[]);
    let stroke = || record(EMR_STROKEPATH, &[0, 0, 9, 9]);
    let save = || record(EMR_SAVEDC, &[]);
    let restore = |count: i32| record(EMR_RESTOREDC, &[-count]);

    // (description, records, the path of each element)
    let cases = [
        (
            "Drawn before and after",
            [start(), vec![end(), save(), stroke(), restore(1), stroke()]]
                .concat(),
            vec!["M 1 0 L 1 9"; 2],
        ),
        (
            "Drawn once",
            [start(), vec![end(), save(), stroke(), stroke()]].concat(),
            vec!["M 1 0 L 1 9"],
        ),
        (
            "Without a path",
            [vec![save()], start(), vec![end(), restore(1), stroke()]].concat(),
            vec![],
        ),
        (
            "Path that is under construction",
            [start(), vec![
                save(),
                line(2),
                restore(1),
                line(3),
                end(),
                stroke(),
            ]]
            .concat(),
            vec!["M 1 0 L 1 9 L 3 5"],
        ),
        (
            "Path that is ended in between",
            [start(), vec![save(), end(), stroke(), restore(1), line(3)]]
                .concat()
                .into_iter()
                .chain([end(), stroke()])
                .collect(),
            vec!["M 1 0 L 1 9", "M 1 0 L 1 9 L 3 5"],
        ),
        (
            "Several contexts",
            [
                start(),
                vec![save(), line(2), save(), line(3), restore(2)],
                vec![end(), stroke()],
            ]
            .concat(),
            vec!["M 1 0 L 1 9"],
        ),
    ];

    for (desc, records, expected) in cases {
        let svg = draw(records);

        assert_eq!(attributes(&svg, "d"), expected, "{desc}: {svg}");
    }
}

#[test]
fn points_are_rounded_to_the_nearest_pixel() {
    // (scale, logical coordinate, device coordinate)
    let cases = [
        // The nearest number of 32 bits is less than 0.7.
        (0.7, 10, 7),
        // The product is less than 3.5, but not when it has 32 bits only.
        (0.7, 5, 3),
        (0.7, 9, 6),
        (0.3, 9, 3),
        // Halves are rounded up, also negative ones.
        (0.5, 5, 3),
        (0.5, -5, -2),
        (0.25, -7, -2),
        (0.25, -5, -1),
        (1.0, i16::MIN, -32768),
        (1.0, i16::MAX, 32767),
    ];

    for (scale, logical, device) in cases {
        let wide = (logical.into(), 0);
        let lines = [
            points(EMR_POLYLINE, &[(0, 0), wide]),
            points_16(EMR_POLYLINE16, &[(0, 0), (logical, 0)]),
        ];

        for line in lines {
            let data = path_data(vec![
                set_world([scale, 0.0, 0.0, scale, 0.0, 0.0]),
                line,
            ]);

            assert_eq!(
                data,
                [format!("M 0 0 L {device} 0")],
                "{logical} times {scale}",
            );
        }
    }
}

#[test]
fn closed_shapes_are_rounded_like_points() {
    // (scale, left and top, right and bottom, the same on the device)
    let cases = [
        (0.7, 10, 30, 7, 21),
        (0.999, 10, 110, 10, 110),
        (0.25, -39, 39, -10, 10),
        (0.5, -45, 45, -22, 23),
    ];

    for (scale, from, to, left, right) in cases {
        let bounds = [from, from, to, to];
        let mut round_rect = bounds.to_vec();
        round_rect.extend([2, 2]);

        for (shape, points) in [
            (record(EMR_RECTANGLE, &bounds), 4),
            (record(EMR_ELLIPSE, &bounds), 13),
            (record(EMR_ROUNDRECT, &round_rect), 16),
        ] {
            let data = path_data(vec![
                set_world([scale, 0.0, 0.0, scale, 0.0, 0.0]),
                record(EMR_BEGINPATH, &[]),
                shape,
                record(EMR_ENDPATH, &[]),
                record(EMR_STROKEPATH, &[0, 0, 100, 100]),
            ]);
            let coordinates: Vec<i32> =
                data[0].split(' ').filter_map(|v| v.parse().ok()).collect();

            assert_eq!(coordinates.len(), points * 2, "{data:?}");
            assert_eq!(coordinates.iter().min(), Some(&left), "{data:?}");
            assert_eq!(coordinates.iter().max(), Some(&right), "{data:?}");
        }
    }
}

#[test]
fn an_arc_starts_at_the_point_that_a_line_reaches() {
    // The start of the arc is at -11, which is -5.5 on the device.
    let data = path_data(vec![
        set_world([0.5, 0.0, 0.0, 0.5, 0.0, 0.0]),
        record(EMR_BEGINPATH, &[]),
        record(EMR_ARC, &[-11, -11, 11, 11, -11, 0, 11, 0]),
        record(EMR_MOVETOEX, &[-11, 0]),
        record(EMR_LINETO, &[11, 0]),
        record(EMR_ENDPATH, &[]),
        record(EMR_STROKEPATH, &[0, 0, 100, 100]),
    ]);

    assert!(data[0].starts_with("M -5 0 C "), "{data:?}");
    assert!(data[0].ends_with(" 6 0 M -5 0 L 6 0"), "{data:?}");
}

#[test]
fn a_line_starts_at_the_rounded_end_of_an_arc() {
    // The arcs end at (7.66, -6.43) and (6.43, -7.66).
    for (sweep, end) in [(40.0, "8 -6"), (50.0, "6 -8")] {
        let data = path_data(vec![
            angle_arc([0, 0], 10, 0.0, sweep),
            record(EMR_LINETO, &[50, 50]),
        ]);

        assert_eq!(data.len(), 2, "{data:?}");
        assert!(data[0].ends_with(&format!(" {end}")), "{data:?}");
        assert_eq!(data[1], format!("M {end} L 50 50"));
    }
}

#[test]
fn an_ellipse_fills_its_bounds() {
    const IDENTITY: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    const SCALE: [f32; 6] = [2.0, 0.0, 0.0, 3.0, 5.0, 7.0];
    // Less than half a pixel is left of the width.
    const FLATTEN: [f32; 6] = [0.01, 0.0, 0.0, 1.0, 0.0, 0.0];

    // (transform, bounds, cx, cy, rx and ry)
    let cases = [
        (IDENTITY, [10, 20, 30, 60], vec!["20", "40", "10", "20"]),
        (IDENTITY, [10, 20, 31, 61], vec!["20.5", "40.5", "10.5", "20.5"]),
        (IDENTITY, [-11, -3, 0, 0], vec!["-5.5", "-1.5", "5.5", "1.5"]),
        (IDENTITY, [4, 4, 5, 5], vec!["4.5", "4.5", "0.5", "0.5"]),
        (SCALE, [10, 20, 30, 60], vec!["45", "127", "20", "60"]),
        (FLATTEN, [10, 20, 30, 60], vec![]),
    ];

    for (transform, bounds, expected) in cases {
        let svg =
            draw(vec![set_world(transform), record(EMR_ELLIPSE, &bounds)]);
        let values: Vec<_> = ["cx", "cy", "rx", "ry"]
            .iter()
            .flat_map(|name| attributes(&svg, name))
            .collect();

        assert_eq!(values, expected, "{svg}");
    }
}

#[test]
fn text_in_a_path_is_painted_along_with_it() {
    const BRUSH: &str = "#0000FF";
    const PEN: &str = "#00FF00";

    let begin = || record(EMR_BEGINPATH, &[]);
    let end = || record(EMR_ENDPATH, &[]);
    let fill = || record(EMR_FILLPATH, &[0, 0, 100, 100]);
    let stroke = || record(EMR_STROKEPATH, &[0, 0, 100, 100]);
    let both = || record(EMR_STROKEANDFILLPATH, &[0, 0, 100, 100]);
    let triangle = || points(EMR_POLYGON, &[(0, 0), (50, 0), (0, 50)]);
    let figure = |fill, stroke| ("path", fill, stroke);
    let characters = |fill, stroke| ("g", fill, stroke);

    // (description, records, the fill and the stroke of each element)
    let cases = [
        ("Filled", vec![begin(), text(1, 2), end(), fill()], vec![characters(
            BRUSH, "",
        )]),
        ("Stroked", vec![begin(), text(1, 2), end(), stroke()], vec![
            characters("none", PEN),
        ]),
        // No fill covers the outline of another part of the path.
        ("Stroked and filled", vec![begin(), text(1, 2), end(), both()], vec![
            characters(BRUSH, ""),
            characters("none", PEN),
        ]),
        (
            "Along with a polygon",
            vec![begin(), text(1, 2), triangle(), end(), both()],
            vec![
                figure(BRUSH, ""),
                characters(BRUSH, ""),
                figure("none", PEN),
                characters("none", PEN),
            ],
        ),
        ("Not used", vec![begin(), text(1, 2), end()], vec![]),
        ("Under construction", vec![begin(), text(1, 2), fill()], vec![]),
        (
            "Aborted",
            vec![begin(), text(1, 2), record(EMR_ABORTPATH, &[]), fill()],
            vec![],
        ),
        (
            "Discarded",
            vec![begin(), text(1, 2), begin(), end(), fill()],
            vec![],
        ),
        (
            "Used twice",
            vec![begin(), text(1, 2), end(), fill(), stroke()],
            vec![characters(BRUSH, "")],
        ),
        (
            "Restored",
            vec![
                begin(),
                text(1, 2),
                end(),
                record(EMR_SAVEDC, &[]),
                fill(),
                record(EMR_RESTOREDC, &[-1]),
                stroke(),
            ],
            vec![characters(BRUSH, ""), characters("none", PEN)],
        ),
    ];

    for (desc, records, expected) in cases {
        let mut all = vec![
            // The color of the text does not matter.
            record(EMR_SETTEXTCOLOR, &[0x0000_00FF]),
            record(EMR_CREATEBRUSHINDIRECT, &[1, 0, 0x00FF_0000, 0]),
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_CREATEPEN, &[1, 0, 1, 0, 0x0000_FF00]),
            record(EMR_SELECTOBJECT, &[1]),
        ];
        all.extend(records);
        let svg = draw(all);
        let elements: Vec<_> = svg
            .split('<')
            .filter(|tag| tag.starts_with("path ") || tag.starts_with("g "))
            .map(|tag| {
                let value = |name| {
                    attributes(tag, name).first().copied().unwrap_or_default()
                };

                (
                    tag.split(' ').next().unwrap_or_default(),
                    value("fill"),
                    value("stroke"),
                )
            })
            .collect();
        let strings: Vec<_> = expected
            .iter()
            .filter(|(name, ..)| *name == "g")
            .map(|_| ("1", "2", "Hi"))
            .collect();

        assert_eq!(elements, expected, "{desc}: {svg}");
        assert_eq!(texts(&svg), strings, "{desc}: {svg}");
        assert!(!svg.contains("#FF0000"), "{desc}: {svg}");
    }
}

/// Text of two spaces
fn blank_text() -> Vec<u8> {
    with_param(text(1, 2), 13, 0x0020_0020)
}

const ETO_GLYPH_INDEX: i32 = 0x0010;

/// Text whose characters are the numbers of two glyphs in the font
fn glyphs(numbers: i32) -> Vec<u8> {
    with_param(with_param(text(1, 2), 11, ETO_GLYPH_INDEX), 13, numbers)
}

#[test]
fn text_in_a_path_ends_a_figure() {
    let close = || record(EMR_CLOSEFIGURE, &[]);
    let line = || record(EMR_LINETO, &[3, 9]);
    let shift = || set_world([1.0, 0.0, 0.0, 1.0, 5.0, 0.0]);

    // (description, records behind a line, path data)
    let cases = [
        ("A line", vec![line()], "M 1 0 L 1 9 L 3 9"),
        ("The end of the figure", vec![close()], "M 1 0 L 1 9 Z"),
        (
            "Text and a line",
            vec![text(1, 2), line()],
            "M 1 0 L 1 9 M 1 9 L 3 9",
        ),
        // The outlines of the characters are closed, but not the line.
        ("The end of the text", vec![text(1, 2), close()], "M 1 0 L 1 9"),
        (
            "The end of the figure behind spaces",
            vec![blank_text(), close()],
            "M 1 0 L 1 9 Z",
        ),
        (
            "A line behind spaces",
            vec![blank_text(), line()],
            "M 1 0 L 1 9 L 3 9",
        ),
        // The glyphs with these numbers are no spaces.
        (
            "The end of glyphs",
            vec![glyphs(0x0020_0020), close()],
            "M 1 0 L 1 9",
        ),
        (
            "The end of the figure behind a position",
            vec![line(), record(EMR_MOVETOEX, &[7, 7]), close()],
            "M 1 0 L 1 9 L 3 9 Z",
        ),
        (
            "The end of the text behind a position",
            vec![text(1, 2), record(EMR_MOVETOEX, &[7, 7]), close()],
            "M 1 0 L 1 9",
        ),
        (
            "A line from a position behind the end of the figure",
            vec![record(EMR_MOVETOEX, &[7, 7]), close(), line()],
            "M 1 0 L 1 9 Z M 7 7 L 3 9",
        ),
        (
            "A line from a position ahead of text",
            vec![record(EMR_MOVETOEX, &[7, 7]), text(1, 2), line()],
            "M 1 0 L 1 9 M 7 7 L 3 9",
        ),
        (
            "A line from the last of two positions",
            vec![
                record(EMR_MOVETOEX, &[7, 7]),
                record(EMR_MOVETOEX, &[8, 8]),
                line(),
            ],
            "M 1 0 L 1 9 M 8 8 L 3 9",
        ),
        (
            "A line from a position ahead of a transform",
            vec![record(EMR_MOVETOEX, &[7, 7]), shift(), line()],
            "M 1 0 L 1 9 M 7 7 L 8 9",
        ),
        (
            "A line from a position ahead of text and a transform",
            vec![record(EMR_MOVETOEX, &[7, 7]), text(1, 2), shift(), line()],
            "M 1 0 L 1 9 M 7 7 L 8 9",
        ),
        (
            "A line from a position ahead of the end and a transform",
            vec![record(EMR_MOVETOEX, &[7, 7]), close(), shift(), line()],
            "M 1 0 L 1 9 Z M 7 7 L 8 9",
        ),
        (
            "The end of a figure behind text",
            vec![text(1, 2), line(), close()],
            "M 1 0 L 1 9 M 1 9 L 3 9 Z",
        ),
    ];

    for (desc, records, expected) in cases {
        let mut all = vec![
            record(EMR_BEGINPATH, &[]),
            record(EMR_MOVETOEX, &[1, 0]),
            record(EMR_LINETO, &[1, 9]),
        ];
        all.extend(records);
        all.push(record(EMR_ENDPATH, &[]));
        all.push(record(EMR_STROKEPATH, &[0, 0, 100, 100]));

        assert_eq!(path_data(all), [expected], "{desc}");
    }
}

#[test]
fn a_line_ignores_the_figures_that_leave_the_current_position() {
    let line = |x, y| record(EMR_LINETO, &[x, y]);
    let move_to = |x, y| record(EMR_MOVETOEX, &[x, y]);
    let triangle = || points(EMR_POLYGON, &[(1, 1), (2, 1), (2, 2)]);
    let shift = || set_world([1.0, 0.0, 0.0, 1.0, 100.0, 0.0]);
    let polyline = |corners| points(EMR_POLYLINE, corners);
    let polyline_16 = |corners| points_16(EMR_POLYLINE16, corners);
    let [closing, _] = poly_draw(&[(10, 10, LINE | CLOSE)]);
    let [closed_triangle, _] =
        poly_draw(&[(90, 20, LINE), (90, 90, LINE | CLOSE)]);

    // (description, records, path data)
    let cases = [
        (
            "A polygon behind a closed figure",
            vec![line(10, 0), closing, triangle(), line(5, 5)],
            "M 0 0 L 10 0 L 10 10 Z M 1 1 L 2 1 L 2 2 Z M 0 0 L 5 5",
        ),
        (
            "A polygon and a transform behind a position",
            vec![move_to(7, 7), triangle(), shift(), line(3, 9)],
            "M 1 1 L 2 1 L 2 2 Z M 7 7 L 103 9",
        ),
        (
            "A polyline with a single point",
            vec![line(10, 0), polyline(&[(5, 5)]), line(10, 10)],
            "M 0 0 L 10 0 L 10 10",
        ),
        (
            "A polyline with a single point behind text",
            vec![
                line(10, 0),
                text(1, 2),
                polyline(&[(5, 5)]),
                record(EMR_CLOSEFIGURE, &[]),
            ],
            "M 0 0 L 10 0",
        ),
        (
            "A polyline to the position that the next figure starts at",
            vec![
                move_to(60, 60),
                polyline(&[(30, 20), (60, 60)]),
                line(10, 60),
                record(EMR_CLOSEFIGURE, &[]),
            ],
            "M 30 20 L 60 60 M 60 60 L 10 60 Z",
        ),
        (
            "A polyline of 16 bits to that position",
            vec![
                move_to(60, 60),
                polyline_16(&[(30, 20), (60, 60)]),
                line(10, 60),
            ],
            "M 30 20 L 60 60 M 60 60 L 10 60",
        ),
        (
            "A polyline to the end of the last figure",
            vec![line(60, 60), polyline(&[(30, 20), (60, 60)]), line(10, 60)],
            "M 0 0 L 60 60 M 30 20 L 60 60 L 10 60",
        ),
        (
            "A polyline to the position ahead of the path",
            vec![polyline(&[(30, 20), (0, 0)]), line(10, 60)],
            "M 30 20 L 0 0 M 0 0 L 10 60",
        ),
        // Closing a figure does not move the position like EMR_MOVETOEX.
        (
            "A polyline to the start of a closed figure",
            vec![
                move_to(50, 20),
                closed_triangle,
                polyline(&[(20, 30), (50, 20)]),
                line(40, 80),
            ],
            "M 50 20 L 90 20 L 90 90 Z M 20 30 L 50 20 L 40 80",
        ),
        (
            "A transform behind the end of a figure",
            vec![
                line(10, 0),
                line(10, 10),
                record(EMR_CLOSEFIGURE, &[]),
                shift(),
                line(3, 9),
            ],
            "M 0 0 L 10 0 L 10 10 Z M 10 10 L 103 9",
        ),
        (
            "A transform behind text",
            vec![line(10, 0), text(1, 2), shift(), line(3, 9)],
            "M 0 0 L 10 0 M 10 0 L 103 9",
        ),
        (
            "A curve without enough points",
            vec![
                line(10, 0),
                points(EMR_POLYBEZIERTO, &[(20, 20), (30, 30)]),
                line(3, 9),
            ],
            "M 0 0 L 10 0 L 3 9",
        ),
        (
            "A transform behind the start of the path",
            vec![shift(), line(3, 9)],
            "M 0 0 L 103 9",
        ),
        (
            "A figure without points",
            vec![record(EMR_POLYDRAW, &[0, 0, 9, 9, 0]), line(3, 4)],
            "M 0 0 L 3 4",
        ),
    ];

    for (desc, records, expected) in cases {
        assert_eq!(path_data(stroked_path(&records)), [expected], "{desc}");
    }
}

#[test]
fn a_position_without_lines_adds_nothing_to_a_path() {
    for start in
        [record(EMR_MOVETOEX, &[5, 5]), points(EMR_POLYLINE, &[(5, 5)])]
    {
        let svg = draw(stroked_path(&[start, text(1, 2)]));

        assert!(!svg.contains("<path"), "{svg}");
        assert_eq!(texts(&svg), [("1", "2", "Hi")], "{svg}");
    }
}

#[test]
fn a_pattern_does_not_turn_with_the_text_of_a_path() {
    let draw_path = |record_type| {
        draw(vec![
            record(EMR_CREATEBRUSHINDIRECT, &[1, 2, 0x0000_00FF, 0]),
            record(EMR_SELECTOBJECT, &[1]),
            set_world(ROTATION),
            record(EMR_BEGINPATH, &[]),
            text(1, 2),
            points(EMR_POLYGON, &[(0, 0), (50, 0), (0, 50)]),
            record(EMR_ENDPATH, &[]),
            record(record_type, &[0, 0, 100, 100]),
        ])
    };

    for (record_type, strings) in
        [(EMR_FILLPATH, 1), (EMR_STROKEANDFILLPATH, 2)]
    {
        let svg = draw_path(record_type);
        let (definitions, drawing) = svg.split_once("</defs>").unwrap();
        let filled: Vec<_> = drawing
            .split('<')
            .filter(|tag| tag.contains(r#" fill="url("#))
            .map(|tag| tag.split(' ').next().unwrap_or_default())
            .collect();

        assert_eq!(filled, ["rect", "path"], "{svg}");
        assert!(definitions.contains("<clipPath"), "{svg}");
        assert_eq!(texts(&svg).len(), strings, "{svg}");
        assert_eq!(texts(definitions).len(), 1, "{svg}");
        assert_eq!(texts(drawing).len(), strings - 1, "{svg}");
    }
}

#[test]
fn a_pattern_covers_only_the_outlines_of_the_text_of_a_path() {
    let svg = draw(vec![
        record(EMR_CREATEBRUSHINDIRECT, &[1, 2, 0x0000_00FF, 0]),
        record(EMR_SELECTOBJECT, &[1]),
        record(EMR_BEGINPATH, &[]),
        text(1, 2),
        record(EMR_ENDPATH, &[]),
        record(EMR_FILLPATH, &[0, 0, 100, 100]),
    ]);
    let (_, drawing) = svg.split_once("</defs>").unwrap();

    assert_eq!(clip_path(&svg, drawing), simple("text 1 6 2"), "{svg}");
    assert_eq!(area(drawing), ["-100", "-100", "300", "300"], "{svg}");
}

#[test]
fn a_pattern_fills_a_path_without_text_in_place() {
    for record_type in [EMR_FILLPATH, EMR_STROKEANDFILLPATH] {
        let svg = draw(vec![
            record(EMR_CREATEBRUSHINDIRECT, &[1, 2, 0x0000_00FF, 0]),
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_BEGINPATH, &[]),
            points(EMR_POLYGON, &[(0, 0), (50, 0), (0, 50)]),
            record(EMR_ENDPATH, &[]),
            record(record_type, &[0, 0, 100, 100]),
        ]);
        let (definitions, drawing) = svg.split_once("</defs>").unwrap();

        assert!(!definitions.contains("<clipPath"), "{svg}");
        assert!(!drawing.contains("<rect"), "{svg}");
        assert_eq!(drawing.matches("<path").count(), 1, "{svg}");
    }
}

#[test]
fn only_text_outside_of_a_path_has_the_color_for_text() {
    let svg = draw(vec![
        record(EMR_SETTEXTCOLOR, &[0x0000_00FF]),
        text(1, 2),
        record(EMR_BEGINPATH, &[]),
        text(3, 4),
        record(EMR_ENDPATH, &[]),
        record(EMR_FILLPATH, &[0, 0, 100, 100]),
    ]);
    let is_red: Vec<_> = svg
        .split("<text")
        .skip(1)
        .map(|text| {
            let tag = text.split('>').next().unwrap_or_default();

            attributes(tag, "fill") == ["#FF0000"]
        })
        .collect();

    assert_eq!(is_red, [true, false], "{svg}");
}

#[test]
fn a_path_whose_end_is_skipped_starts_over() {
    let get_dc = || emf_plus_comment(0x4004, 0, &[]);
    let path = |x| {
        vec![
            record(EMR_BEGINPATH, &[]),
            record(EMR_MOVETOEX, &[x, 0]),
            record(EMR_LINETO, &[x, 9]),
        ]
    };

    for (desc, skipped) in [
        ("EMR_ENDPATH", record(EMR_ENDPATH, &[])),
        ("EMR_ABORTPATH", record(EMR_ABORTPATH, &[])),
        ("EMR_RESTOREDC", record(EMR_RESTOREDC, &[-1])),
    ] {
        let svg = draw(
            [
                vec![
                    emf_plus_comment(0x4001, 0, &[0xDBC0_1002, 0, 96, 96]),
                    get_dc(),
                    record(EMR_SAVEDC, &[]),
                ],
                path(1),
                vec![emf_plus_comment(0x4009, 0, &[0]), skipped, get_dc()],
                path(2),
                vec![
                    record(EMR_ENDPATH, &[]),
                    record(EMR_STROKEPATH, &[0, 0, 9, 9]),
                ],
            ]
            .concat(),
        );

        assert_eq!(attributes(&svg, "d"), ["M 2 0 L 2 9"], "{desc}: {svg}");
    }

    // The end can also be missing.
    let end = [record(EMR_ENDPATH, &[]), record(EMR_STROKEPATH, &[0, 0, 9, 9])];
    let svg = draw([&path(1)[..], &path(2), &end].concat());
    assert_eq!(attributes(&svg, "d"), ["M 2 0 L 2 9"], "{svg}");
}

#[test]
fn objects_do_not_depend_on_where_an_emf_plus_only_file_creates_them() {
    let header = || emf_plus_comment(0x4001, 0, &[0xDBC0_1002, 0, 96, 96]);
    let get_dc = || emf_plus_comment(0x4004, 0, &[]);
    let clear = || emf_plus_comment(0x4009, 0, &[0]);
    let brush = |color| record(EMR_CREATEBRUSHINDIRECT, &[1, 0, color, 0]);
    let fill = || {
        [
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_RECTANGLE, &[10, 20, 40, 60]),
        ]
        .concat()
    };
    let svg = draw(vec![
        header(),
        brush(0x0000_00FF),
        get_dc(),
        fill(),
        clear(),
        record(EMR_DELETEOBJECT, &[1]),
        brush(0x0000_FF00),
        get_dc(),
        fill(),
    ]);

    assert_eq!(attributes(&svg, "fill"), ["#FF0000", "#00FF00"], "{svg}");
}

#[test]
fn a_nested_emf_plus_only_file_does_not_hide_the_emf_records() {
    let rectangle = |x| record(EMR_RECTANGLE, &[x, 0, 90, 90]);
    let svg = draw(vec![
        rectangle(10),
        emf_plus_comment(0x4001, 0, &[0xDBC0_1002, 0, 96, 96]),
        rectangle(20),
        emf_plus_comment(0x4002, 0, &[]),
        rectangle(30),
    ]);

    assert_eq!(attributes(&svg, "x"), ["10", "20", "30"], "{svg}");
}

#[test]
fn a_finished_path_is_not_extended() {
    let records = vec![
        record(EMR_BEGINPATH, &[]),
        record(EMR_MOVETOEX, &[1, 2]),
        record(EMR_LINETO, &[3, 4]),
        record(EMR_ENDPATH, &[]),
        points(EMR_POLYLINE, &[(5, 6), (7, 8)]),
        points(EMR_POLYLINETO, &[(9, 9)]),
        record(EMR_STROKEPATH, &[0, 0, 100, 100]),
    ];

    assert_eq!(path_data(records), [
        "M 5 6 L 7 8",
        "M 3 4 L 9 9",
        "M 1 2 L 3 4",
    ]);
}

#[test]
fn a_path_continues_only_from_the_current_position() {
    let polylines =
        record(EMR_POLYPOLYLINE, &[0, 0, 100, 100, 1, 2, 2, 10, 10, 20, 20]);
    let polylines_16 = record(EMR_POLYPOLYLINE16, &[
        0,
        0,
        100,
        100,
        1,
        2,
        2,
        point_s(10, 10),
        point_s(20, 20),
    ]);
    // These records do not move the current position.
    let cases = [
        ("EMR_POLYLINE", points(EMR_POLYLINE, &[(10, 10), (20, 20)])),
        ("EMR_POLYLINE16", points_16(EMR_POLYLINE16, &[(10, 10), (20, 20)])),
        ("EMR_POLYPOLYLINE", polylines),
        ("EMR_POLYPOLYLINE16", polylines_16),
    ];

    for (desc, polyline) in cases {
        let records = stroked_path(&[
            record(EMR_MOVETOEX, &[1, 2]),
            polyline,
            record(EMR_LINETO, &[30, 0]),
            record(EMR_LINETO, &[40, 0]),
        ]);

        assert_eq!(
            path_data(records),
            ["M 10 10 L 20 20 M 1 2 L 30 0 L 40 0"],
            "{desc}",
        );
    }

    let records = stroked_path(&[
        record(EMR_MOVETOEX, &[0, 0]),
        record(EMR_LINETO, &[10, 0]),
        record(EMR_LINETO, &[10, 10]),
        record(EMR_CLOSEFIGURE, &[]),
        record(EMR_LINETO, &[50, 50]),
    ]);
    let expected = "M 0 0 L 10 0 L 10 10 Z M 10 10 L 50 50";
    assert_eq!(path_data(records), [expected]);

    // Curves and polygons leave the current position alone as well.
    let corners = [(60, 60), (90, 60), (90, 90)];
    let corners_16 = corners.map(|(x, y)| point_s(x, y));
    let mut polygons_16 = vec![0, 0, 100, 100, 1, 3, 3];
    polygons_16.extend(corners_16);
    let polygon = corners.map(|(x, y)| (i32::from(x), i32::from(y)));
    let triangle = " M 60 60 L 90 60 L 90 90 Z M 10 0";

    for (desc, shape, figure) in [
        ("EMR_POLYGON", points(EMR_POLYGON, &polygon), triangle),
        ("EMR_POLYGON16", points_16(EMR_POLYGON16, &corners), triangle),
        (
            "EMR_POLYPOLYGON16",
            record(EMR_POLYPOLYGON16, &polygons_16),
            triangle,
        ),
        (
            "EMR_POLYBEZIER",
            points(EMR_POLYBEZIER, &[(1, 1), (2, 2), (3, 3), (4, 4)]),
            " M 1 1 C 2 2 3 3 4 4 M 10 0",
        ),
        (
            "EMR_POLYBEZIER16",
            points_16(EMR_POLYBEZIER16, &[(1, 1), (2, 2), (3, 3), (4, 4)]),
            " M 1 1 C 2 2 3 3 4 4 M 10 0",
        ),
    ] {
        let records = stroked_path(&[
            record(EMR_MOVETOEX, &[0, 0]),
            record(EMR_LINETO, &[10, 0]),
            shape,
            record(EMR_LINETO, &[10, 10]),
        ]);

        assert_eq!(
            path_data(records),
            [format!("M 0 0 L 10 0{figure} L 10 10")],
            "{desc}",
        );
    }
}

#[test]
fn closed_shapes_extend_a_path() {
    const AD_COUNTERCLOCKWISE: i32 = 1;
    const AD_CLOCKWISE: i32 = 2;

    let direction = |v: i32| record(EMR_SETARCDIRECTION, &[v]);
    let rectangle = || record(EMR_RECTANGLE, &[10, 20, 30, 50]);
    let ellipse = || record(EMR_ELLIPSE, &[0, 0, 200, 400]);
    let counterclockwise = "M 30 20 L 10 20 L 10 50 L 30 50 Z";
    let clockwise = "M 30 50 L 10 50 L 10 20 L 30 20 Z";

    // (description, records, path data)
    let cases = [
        ("Rectangle", vec![rectangle()], counterclockwise),
        (
            "Rectangle with swapped edges",
            vec![record(EMR_RECTANGLE, &[30, 50, 10, 20])],
            counterclockwise,
        ),
        (
            "Clockwise rectangle",
            vec![direction(AD_CLOCKWISE), rectangle()],
            clockwise,
        ),
        (
            "Counterclockwise rectangle",
            vec![
                direction(AD_CLOCKWISE),
                direction(AD_COUNTERCLOCKWISE),
                rectangle(),
            ],
            counterclockwise,
        ),
        (
            "Rotated rectangle",
            vec![set_world(ROTATION), record(EMR_RECTANGLE, &[0, 0, 50, 100])],
            "M 30 40 L 0 0 L -80 60 L -50 100 Z",
        ),
        (
            "Ellipse",
            vec![ellipse()],
            concat!(
                "M 200 200 C 200 90 155 0 100 0 C 45 0 0 90 0 200",
                " C 0 310 45 400 100 400 C 155 400 200 310 200 200 Z",
            ),
        ),
        (
            "Clockwise ellipse",
            vec![direction(AD_CLOCKWISE), ellipse()],
            concat!(
                "M 200 200 C 200 310 155 400 100 400 C 45 400 0 310 0 200",
                " C 0 90 45 0 100 0 C 155 0 200 90 200 200 Z",
            ),
        ),
        (
            "Polygons, of which one has a single corner and one has none",
            vec![record(EMR_POLYPOLYGON16, &[
                0,
                0,
                100,
                100,
                4,
                6,
                2,
                1,
                0,
                3,
                point_s(1, 1),
                point_s(2, 2),
                point_s(3, 3),
                point_s(4, 4),
                point_s(5, 5),
                point_s(6, 4),
            ])],
            "M 1 1 L 2 2 Z M 4 4 L 5 5 L 6 4 Z",
        ),
        (
            "Rectangle between lines",
            vec![
                record(EMR_MOVETOEX, &[1, 2]),
                record(EMR_LINETO, &[3, 4]),
                rectangle(),
                record(EMR_LINETO, &[5, 6]),
            ],
            concat!(
                "M 1 2 L 3 4 M 30 20 L 10 20 L 10 50 L 30 50 Z",
                " M 3 4 L 5 6",
            ),
        ),
        (
            "Shapes without an outline between lines",
            vec![
                record(EMR_MOVETOEX, &[1, 2]),
                record(EMR_LINETO, &[3, 4]),
                record(EMR_ELLIPSE, &[5, 5, 5, 9]),
                points(EMR_POLYGON, &[(7, 7)]),
                record(EMR_LINETO, &[5, 6]),
            ],
            "M 1 2 L 3 4 L 5 6",
        ),
    ];

    for (desc, shapes, expected) in cases {
        for draw_path in [EMR_FILLPATH, EMR_STROKEPATH, EMR_STROKEANDFILLPATH] {
            let mut records = vec![record(EMR_BEGINPATH, &[])];
            records.extend_from_slice(&shapes);
            records.push(record(EMR_ENDPATH, &[]));
            records.push(record(draw_path, &[0, 0, 100, 100]));
            let svg = draw(records);

            // The figures that lines leave open are closed for the fill.
            let expected = if draw_path == EMR_STROKEANDFILLPATH {
                match desc {
                    "Rectangle between lines" => concat!(
                        "M 1 2 L 3 4 Z M 30 20 L 10 20 L 10 50 L 30 50 Z",
                        " M 3 4 L 5 6 Z",
                    )
                    .to_owned(),
                    "Shapes without an outline between lines" => {
                        format!("{expected} Z")
                    }
                    _ => expected.to_owned(),
                }
            } else {
                expected.to_owned()
            };

            assert_eq!(attributes(&svg, "d"), [expected], "{desc}: {svg}");
            // The shapes are part of the path only.
            assert_eq!(attributes(&svg, "id").len(), 1, "{desc}: {svg}");
        }
    }
}

#[test]
fn an_aborted_path_drops_its_closed_shapes() {
    let svg = draw(vec![
        record(EMR_BEGINPATH, &[]),
        record(EMR_RECTANGLE, &[10, 20, 30, 50]),
        record(EMR_ABORTPATH, &[]),
        record(EMR_STROKEPATH, &[0, 0, 100, 100]),
    ]);

    assert!(attributes(&svg, "id").is_empty(), "{svg}");
}

#[test]
fn open_figures_are_closed_when_a_path_is_stroked_and_filled() {
    let figures = [
        record(EMR_MOVETOEX, &[0, 0]),
        record(EMR_LINETO, &[10, 0]),
        record(EMR_LINETO, &[10, 10]),
        record(EMR_CLOSEFIGURE, &[]),
        record(EMR_MOVETOEX, &[20, 0]),
        record(EMR_LINETO, &[30, 0]),
        record(EMR_LINETO, &[30, 10]),
        record(EMR_MOVETOEX, &[40, 40]),
    ];
    let path = |draw: u32| {
        let mut records = vec![record(EMR_BEGINPATH, &[])];
        records.extend_from_slice(&figures);
        records.push(record(EMR_ENDPATH, &[]));
        records.push(record(draw, &[0, 0, 100, 100]));
        records
    };

    // A position alone is no figure.
    let closed = "M 0 0 L 10 0 L 10 10 Z M 20 0 L 30 0 L 30 10 Z";
    assert_eq!(path_data(path(EMR_STROKEANDFILLPATH)), [closed]);
    let open = "M 0 0 L 10 0 L 10 10 Z M 20 0 L 30 0 L 30 10";
    assert_eq!(path_data(path(EMR_STROKEPATH)), [open]);

    let curve = points(EMR_POLYBEZIER, &[(1, 1), (3, 4), (5, 6), (7, 8)]);
    assert_eq!(
        path_data(vec![
            record(EMR_BEGINPATH, &[]),
            curve,
            record(EMR_ENDPATH, &[]),
            record(EMR_STROKEANDFILLPATH, &[0, 0, 100, 100]),
        ]),
        ["M 1 1 C 3 4 5 6 7 8 Z"],
    );
}

#[test]
fn closing_a_figure_of_an_empty_path_draws_nothing() {
    let svg = draw(stroked_path(&[record(EMR_CLOSEFIGURE, &[])]));

    assert!(!svg.contains("<path"), "{svg}");
}

/// Returns x, y, width and height of the only shape in `svg`.
fn area(svg: &str) -> [&str; 4] {
    ["x", "y", "width", "height"].map(|name| {
        let values = attributes(svg, name);
        assert_eq!(values.len(), 1, "{name}: {svg}");
        values[0]
    })
}

#[test]
fn mapping_records_place_a_rectangle() {
    let anisotropic = || record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]);
    // (description, records, expected x, y, width, height)
    let cases = [
        (
            "Window with the y axis pointing up",
            vec![
                anisotropic(),
                record(EMR_SETWINDOWEXTEX, &[100, -100]),
                record(EMR_SETVIEWPORTORGEX, &[0, 100]),
            ],
            ["10", "50", "20", "30"],
        ),
        (
            "Viewport with the x axis pointing left",
            vec![
                anisotropic(),
                record(EMR_SETVIEWPORTEXTEX, &[-100, 100]),
                record(EMR_SETVIEWPORTORGEX, &[100, 0]),
            ],
            ["70", "20", "20", "30"],
        ),
        (
            "Scaled viewport",
            vec![anisotropic(), record(EMR_SCALEVIEWPORTEXTEX, &[2, 1, 4, 1])],
            ["20", "80", "40", "120"],
        ),
        (
            "Scaled window",
            vec![anisotropic(), record(EMR_SCALEWINDOWEXTEX, &[2, 1, 10, 1])],
            ["5", "2", "10", "3"],
        ),
        (
            "Scaled window with the y axis pointing up",
            vec![
                anisotropic(),
                record(EMR_SETWINDOWEXTEX, &[100, -100]),
                record(EMR_SCALEWINDOWEXTEX, &[1, 1, 1, 10]),
                record(EMR_SETVIEWPORTORGEX, &[0, 500]),
            ],
            ["10", "0", "20", "300"],
        ),
        (
            "Scaled viewport of the isotropic mode",
            vec![
                record(EMR_SETMAPMODE, &[MM_ISOTROPIC]),
                record(EMR_SCALEVIEWPORTEXTEX, &[2, 1, 4, 1]),
            ],
            ["20", "80", "40", "120"],
        ),
        (
            "Window with an origin",
            vec![
                anisotropic(),
                record(EMR_SETVIEWPORTEXTEX, &[200, 300]),
                record(EMR_SETWINDOWORGEX, &[5, 6]),
            ],
            ["10", "42", "40", "90"],
        ),
        (
            "Window without an extent",
            vec![anisotropic(), record(EMR_SETWINDOWEXTEX, &[0, 0])],
            ["10", "20", "20", "30"],
        ),
        (
            "Extents are ignored in a fixed mapping mode",
            vec![
                record(EMR_SETMAPMODE, &[MM_TEXT]),
                record(EMR_SETWINDOWEXTEX, &[50, 50]),
                record(EMR_SETVIEWPORTEXTEX, &[300, 300]),
            ],
            ["10", "20", "20", "30"],
        ),
        (
            "Extents are reset by the text mode",
            vec![
                anisotropic(),
                record(EMR_SETVIEWPORTEXTEX, &[200, 200]),
                record(EMR_SETMAPMODE, &[MM_TEXT]),
            ],
            ["10", "20", "20", "30"],
        ),
        (
            "Scale records are ignored in a fixed mapping mode",
            vec![
                record(EMR_SETMAPMODE, &[MM_TEXT]),
                record(EMR_SCALEVIEWPORTEXTEX, &[2, 1, 4, 1]),
                record(EMR_SCALEWINDOWEXTEX, &[5, 1, 5, 1]),
            ],
            ["10", "20", "20", "30"],
        ),
    ];

    for (desc, mut records, expected) in cases {
        records.push(record(EMR_RECTANGLE, &[10, 20, 30, 50]));

        assert_eq!(area(&draw(records)), expected, "{desc}");
    }
}

#[test]
fn a_flipped_axis_keeps_the_size_of_pens_and_fonts() {
    let svg = draw(vec![
        record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
        record(EMR_SETWINDOWEXTEX, &[50, -50]),
        record(EMR_SETVIEWPORTORGEX, &[0, 100]),
        record(EMR_CREATEPEN, &[1, 0, 3, 0, 0]),
        record(EMR_SELECTOBJECT, &[1]),
        record(EMR_LINETO, &[10, 10]),
        create_font(-12, 0, 0),
        record(EMR_SELECTOBJECT, &[1]),
        text(10, 20),
    ]);

    assert_eq!(attributes(&svg, "stroke-width"), ["6"], "{svg}");
    assert_eq!(attributes(&svg, "font-size"), ["24"], "{svg}");
    assert_eq!(attributes(&svg, "y"), ["60"], "{svg}");
}

#[test]
fn world_transforms_are_combined_with_the_mapping() {
    const MWT_IDENTITY: i32 = 1;
    const MWT_LEFTMULTIPLY: i32 = 2;
    const MWT_SET: i32 = 4;
    // Moves by (5, 7).
    const MOVE: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 5.0, 7.0];
    // X' = X, Y' = 2X + Y
    const SHEAR: [f32; 6] = [1.0, 2.0, 0.0, 1.0, 0.0, 0.0];
    // X' = X + 3Y, Y' = Y
    const SHEAR_X: [f32; 6] = [1.0, 0.0, 3.0, 1.0, 0.0, 0.0];

    let twice = || {
        vec![
            record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
            record(EMR_SETVIEWPORTEXTEX, &[200, 200]),
        ]
    };
    let stretched = || {
        vec![
            record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
            record(EMR_SETVIEWPORTEXTEX, &[200, 300]),
        ]
    };
    let with = |mut records: Vec<Vec<u8>>, more: Vec<Vec<u8>>| {
        records.extend(more);
        records
    };

    // Each case draws a line from (0, 0) to (1, 2).
    let cases = [
        ("Set", vec![set_world(MOVE)], "M 5 7 L 6 9"),
        (
            "Moved, then sheared along y",
            vec![set_world(MOVE), modify_world(SHEAR, MWT_RIGHTMULTIPLY)],
            "M 5 17 L 6 21",
        ),
        (
            "Moved, then sheared along x",
            vec![set_world(MOVE), modify_world(SHEAR_X, MWT_RIGHTMULTIPLY)],
            "M 26 7 L 33 9",
        ),
        (
            "Sheared along y, then along x",
            vec![set_world(SHEAR), modify_world(SHEAR_X, MWT_RIGHTMULTIPLY)],
            "M 0 0 L 13 4",
        ),
        (
            "Sheared along x, then along y",
            vec![set_world(SHEAR_X), modify_world(SHEAR, MWT_RIGHTMULTIPLY)],
            "M 0 0 L 7 16",
        ),
        (
            "Sheared along y ahead of a mapping",
            with(vec![set_world(SHEAR)], stretched()),
            "M 0 0 L 2 12",
        ),
        (
            "Sheared along x ahead of a mapping",
            with(vec![set_world(SHEAR_X)], stretched()),
            "M 0 0 L 14 6",
        ),
        (
            "Sheared, then moved",
            vec![set_world(MOVE), modify_world(SHEAR, MWT_LEFTMULTIPLY)],
            "M 5 7 L 6 11",
        ),
        (
            "Replaced",
            vec![set_world(SHEAR), modify_world(MOVE, MWT_SET)],
            "M 5 7 L 6 9",
        ),
        (
            "Reset",
            vec![set_world(MOVE), modify_world(SHEAR, MWT_IDENTITY)],
            "M 0 0 L 1 2",
        ),
        (
            "Set after a mapping",
            with(twice(), vec![set_world(MOVE)]),
            "M 10 14 L 12 18",
        ),
        (
            "Set ahead of a mapping",
            with(vec![set_world(MOVE)], twice()),
            "M 10 14 L 12 18",
        ),
        (
            "Moved after a mapping, in world coordinates",
            with(twice(), vec![modify_world(MOVE, MWT_RIGHTMULTIPLY)]),
            "M 10 14 L 12 18",
        ),
        (
            "Reset after a mapping",
            with(twice(), vec![
                set_world(MOVE),
                modify_world(SHEAR, MWT_IDENTITY),
            ]),
            "M 0 0 L 2 4",
        ),
    ];

    for (desc, mut records, expected) in cases {
        records.push(record(EMR_LINETO, &[1, 2]));

        assert_eq!(path_data(records), [expected], "{desc}");
    }
}

#[test]
fn restoring_a_device_context_restores_the_selected_objects() {
    const RED: i32 = 0x0000_00FF;
    const BLUE: i32 = 0x00FF_0000;

    let select = |color: i32| {
        vec![
            record(EMR_CREATEPEN, &[1, 0, 3, 0, color]),
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_CREATEBRUSHINDIRECT, &[1, 0, color, 0]),
            record(EMR_SELECTOBJECT, &[1]),
        ]
    };
    let nested = || {
        let mut records = vec![record(EMR_SAVEDC, &[])];
        records.extend(select(RED));
        records.push(record(EMR_SAVEDC, &[]));
        records.extend(select(BLUE));
        records
    };

    // (SavedDC of each record, color of the pen and the brush)
    let cases: [(&[i32], [&str; 2]); 7] = [
        (&[], ["#0000FF", "#0000FF"]),
        (&[-1], ["#FF0000", "#FF0000"]),
        (&[-2], ["#000000", "#FFFFFF"]),
        // The contexts that were saved before stay available.
        (&[-1, -1], ["#000000", "#FFFFFF"]),
        // GDI restores nothing when fewer contexts are saved, and keeps them.
        (&[-3], ["#0000FF", "#0000FF"]),
        (&[i32::MIN], ["#0000FF", "#0000FF"]),
        (&[-3, -1], ["#FF0000", "#FF0000"]),
    ];

    for (saved_dc, expected) in cases {
        let mut records = nested();
        records.extend(saved_dc.iter().map(|v| record(EMR_RESTOREDC, &[*v])));
        records.push(record(EMR_RECTANGLE, &[1, 2, 3, 4]));
        let svg = draw(records);

        assert_eq!(
            [attributes(&svg, "stroke"), attributes(&svg, "fill")].concat(),
            expected,
            "SavedDC {saved_dc:?}: {svg}",
        );
    }

    // Restoring a context discards the ones that were saved after it.
    let mut records = nested();
    records.push(record(EMR_RESTOREDC, &[-2]));
    records.extend(select(BLUE));
    records.push(record(EMR_RESTOREDC, &[-1]));
    records.push(record(EMR_RECTANGLE, &[1, 2, 3, 4]));
    let svg = draw(records);
    assert_eq!(attributes(&svg, "fill"), ["#0000FF"], "{svg}");
}

#[test]
fn restoring_a_device_context_restores_its_transform() {
    let moved = |x: f32| set_world([1.0, 0.0, 0.0, 1.0, x, 0.0]);

    // (SavedDC of each record, left edge of the rectangle)
    let cases: [(&[i32], &str); 5] = [
        (&[], "21"),
        (&[-1], "11"),
        (&[-2], "1"),
        (&[-1, -1], "1"),
        (&[-3], "21"),
    ];

    for (saved_dc, expected) in cases {
        let mut records = vec![
            record(EMR_SAVEDC, &[]),
            moved(10.0),
            record(EMR_SAVEDC, &[]),
            moved(20.0),
        ];
        records.extend(saved_dc.iter().map(|v| record(EMR_RESTOREDC, &[*v])));
        records.push(record(EMR_RECTANGLE, &[1, 2, 3, 4]));
        let svg = draw(records);

        assert_eq!(attributes(&svg, "x"), [expected], "{saved_dc:?}: {svg}");
    }
}

#[test]
fn the_font_that_was_selected_last_draws_the_text() {
    let created = [create_font(-20, 0, 0), record(EMR_SELECTOBJECT, &[1])];
    let stock = [record(EMR_SELECTOBJECT, &[SYSTEM_FONT])];
    let save = [record(EMR_SAVEDC, &[])];
    let restore = [record(EMR_RESTOREDC, &[-1])];
    // A LogFontExDv object, which more than 320 bytes stand for.
    let font_with_design_vector = {
        let mut params = vec![1, -30, 0, 0, 0, 400, 0, 0, i32::from(b'B')];
        params.resize(88, 0);
        params.extend([0x0800_7664, 0]); // Signature, NumAxes
        record(EMR_EXTCREATEFONTINDIRECTW, &params)
    };
    // A LogFont object alone, like in the metafiles of Windows NT.
    let short_font = {
        let mut params = vec![1, -40, 0, 0, 0, 400, 0, 0, i32::from(b'C')];
        params.resize(24, 0);
        record(EMR_EXTCREATEFONTINDIRECTW, &params)
    };

    // A stock font has no height of its own, which selects the default.
    let cases = [
        ("No font", vec![], "Tahoma", "16"),
        ("Created font", [&stock[..], &created[..]].concat(), "A", "20"),
        ("Stock font", [&created[..], &stock[..]].concat(), "Tahoma", "16"),
        (
            "Font with a design vector",
            vec![font_with_design_vector, record(EMR_SELECTOBJECT, &[1])],
            "B",
            "30",
        ),
        (
            "Font without the extended attributes",
            vec![short_font, record(EMR_SELECTOBJECT, &[1])],
            "C",
            "40",
        ),
        (
            "Restored font",
            [&created[..], &save, &stock[..], &restore].concat(),
            "A",
            "20",
        ),
        (
            "Restored to no font",
            [&save[..], &created[..], &restore].concat(),
            "Tahoma",
            "16",
        ),
    ];

    for (desc, mut records, family, size) in cases {
        records.push(text(1, 2));
        let svg = draw(records);

        assert_eq!(attributes(&svg, "font-family"), [family], "{desc}: {svg}");
        assert_eq!(attributes(&svg, "font-size"), [size], "{desc}: {svg}");
    }
}

#[test]
fn stock_fonts_are_drawn_with_their_pitch() {
    // (index of the stock object, font-family)
    let cases = [
        (0x0A, "monospace"),
        (0x0B, "Courier, monospace"),
        (0x0C, "MS Sans Serif, sans-serif"),
        (0x0D, "Tahoma"),
        (0x0E, "Tahoma"),
        (0x10, "monospace"),
        (0x11, "Tahoma"),
    ];

    for (index, family) in cases {
        let svg = draw(vec![
            create_font(-20, 0, 0),
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_SELECTOBJECT, &[i32::MIN + index]),
            text(1, 2),
        ]);

        assert_eq!(attributes(&svg, "font-family"), [family], "{index:#X}");
        assert_eq!(attributes(&svg, "font-size"), ["16"], "{index:#X}");
    }
}

#[test]
fn stock_brushes_determine_the_fill() {
    // (description, index of the stock object, fill)
    let cases = [
        ("WHITE_BRUSH", 0x00, "#FFFFFF"),
        ("LTGRAY_BRUSH", 0x01, "#C0C0C0"),
        ("GRAY_BRUSH", 0x02, "#808080"),
        ("DKGRAY_BRUSH", 0x03, "#404040"),
        ("BLACK_BRUSH", 0x04, "#000000"),
        ("NULL_BRUSH", 0x05, "none"),
        ("DC_BRUSH", 0x12, "#FFFFFF"),
    ];

    for (desc, index, fill) in cases {
        let svg = draw(vec![
            record(EMR_CREATEBRUSHINDIRECT, &[1, 0, 0x00FF_0000, 0]),
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_SELECTOBJECT, &[i32::MIN + index]),
            record(EMR_RECTANGLE, &[1, 2, 3, 4]),
        ]);

        assert_eq!(attributes(&svg, "fill"), [fill], "{desc}: {svg}");
    }
}

#[test]
fn a_dib_is_stretched_over_its_destination() {
    const SRCCOPY: i32 = 0x00CC_0020;
    // A 2 x 1 DIB with 32 bits per pixel.
    const DIB: [i32; 12] =
        [40, 2, 1, 1 | (32 << 16), 0, 0, 0, 0, 0, 0, 0x00FF_0000, 0x0000_00FF];

    let stretch = |cx: i32, cy: i32| {
        let mut params = vec![0, 0, 100, 100, 5, 90, 0, 0, 2, 1];
        params.extend([80, 40, 120, 8, 0, SRCCOPY, cx, cy]);
        params.extend(DIB);
        record(EMR_STRETCHDIBITS, &params)
    };
    let blend = |cx: i32, cy: i32| {
        let mut params = vec![0, 0, 100, 100, 5, 90, cx, cy, 0x00FF_0000];
        params.extend([0; 10]); // xSrc to UsageSrc
        params.extend([108, 40, 148, 8, 2, 1]);
        params.extend(DIB);
        record(EMR_ALPHABLEND, &params)
    };
    let y_up = || {
        vec![
            record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
            record(EMR_SETWINDOWEXTEX, &[100, -100]),
            record(EMR_SETVIEWPORTORGEX, &[0, 100]),
        ]
    };

    // (description, records, image, expected)
    let cases = [
        ("Enlarged", vec![], stretch(80, 60), ["5", "90", "80", "60"]),
        ("y axis pointing up", y_up(), stretch(80, -60), [
            "5", "10", "80", "60",
        ]),
        ("Blended", vec![], blend(80, 60), ["5", "90", "80", "60"]),
        // Unlike EMR_STRETCHBLT, this record merges both columns.
        ("Blended into one column", vec![], blend(1, 60), [
            "5", "90", "1", "60",
        ]),
    ];

    for (desc, mut records, image, expected) in cases {
        records.push(image);
        let svg = draw(records);

        assert_eq!(area(&svg), expected, "{desc}: {svg}");
        // SVG keeps the aspect ratio of an image by default.
        assert_eq!(attributes(&svg, "preserveAspectRatio"), ["none"], "{desc}");
    }

    for (cx, cy) in [(0, 60), (80, 0)] {
        let svg = draw(vec![stretch(cx, cy)]);

        assert!(!svg.contains("<image"), "{cx} x {cy}: {svg}");
    }

    // (description, records, image, transform)
    let cases = [
        // The pixel at the position belongs to the area.
        ("Mirrored", vec![], stretch(-4, -30), "-1 0 0 -1 6 91"),
        ("Mirrored along x", vec![], stretch(-4, 30), "-1 0 0 1 6 90"),
        (
            "Mirrored by the y axis pointing up",
            y_up(),
            stretch(4, 30),
            "1 0 0 -1 5 11",
        ),
        (
            "Mirrored by the y axis pointing up, blended",
            y_up(),
            blend(4, 30),
            "1 0 0 -1 5 11",
        ),
        (
            "Quarter turn",
            vec![set_world([0.0, 1.0, -1.0, 0.0, 0.0, 0.0])],
            stretch(4, 30),
            "0 1 -1 0 -90 5",
        ),
        (
            "Half turn",
            vec![set_world([-1.0, 0.0, 0.0, -1.0, 100.0, 100.0])],
            stretch(4, 30),
            "-1 0 0 -1 96 11",
        ),
        (
            "Upright on a y axis pointing up, then turned",
            [y_up(), vec![set_world([0.0, 1.0, -1.0, 0.0, 0.0, 0.0])]].concat(),
            stretch(4, -30),
            "0 -1 1 0 -90 95",
        ),
    ];

    for (desc, mut records, image, transform) in cases {
        records.push(image);
        let svg = draw(records);

        assert_eq!(
            attributes(&svg, "transform"),
            [format!("matrix({transform})")],
            "{desc}: {svg}",
        );
        assert_eq!(attributes(&svg, "width"), ["4"], "{desc}: {svg}");
        assert_eq!(attributes(&svg, "height"), ["30"], "{desc}: {svg}");
        assert!(attributes(&svg, "x").is_empty(), "{desc}: {svg}");
    }

    // The bitmap is upright again when the source is mirrored as well.
    let mut params = vec![0, 0, 100, 100, 5, 90, 1, 2, -2, -1];
    params.extend([80, 40, 120, 8, 0, SRCCOPY, -4, -30]);
    params.extend(DIB);
    let svg = draw(vec![record(EMR_STRETCHDIBITS, &params)]);
    assert_eq!(area(&svg), ["2", "61", "4", "30"], "{svg}");
}

#[test]
fn shapes_follow_a_rotation() {
    const PATCOPY: i32 = 0x00F0_0021;
    const QUARTER_TURN: [f32; 6] = [0.0, 1.0, -1.0, 0.0, 0.0, 0.0];

    let mut bit_blt = vec![0, 0, 100, 100, 0, 0, 50, 100, PATCOPY];
    bit_blt.resize(23, 0);

    for shape in
        [record(EMR_RECTANGLE, &[0, 0, 50, 100]), record(EMR_BITBLT, &bit_blt)]
    {
        let svg = draw(vec![set_world(ROTATION), shape.clone()]);
        assert_eq!(
            attributes(&svg, "points"),
            ["0,0 30,40 -50,100 -80,60"],
            "{svg}",
        );

        let svg = draw(vec![set_world(QUARTER_TURN), shape]);
        assert_eq!(area(&svg), ["-100", "0", "100", "50"], "{svg}");
    }

    let circle = record(EMR_ELLIPSE, &[-100, -100, 100, 100]);
    let outline = concat!(
        "M 60 80 C 16 113 -47 104 -80 60 C -113 16 -104 -47 -60 -80",
        " C -16 -113 47 -104 80 -60 C 113 -16 104 47 60 80 Z",
    );
    assert_eq!(path_data(vec![set_world(ROTATION), circle]), [outline]);

    // Enlarged by 100, so that an ellipse of a single unit is visible.
    let svg = draw(vec![
        set_world(ROTATION.map(|v| v * 100.0)),
        record(EMR_ELLIPSE, &[0, 0, 1, 1]),
    ]);
    assert!(svg.contains(r#"d="M 20 110 C "#), "{svg}");

    for flat in [[0, 0, 0, 100], [0, 0, 100, 0]] {
        let svg = draw(vec![set_world(ROTATION), record(EMR_ELLIPSE, &flat)]);
        assert!(!svg.contains("<path"), "{svg}");
    }
}

#[test]
fn hatched_brushes_draw_their_lines() {
    let cases = [
        ("HS_HORIZONTAL", 0, "M 0 0 L 10 0"),
        ("HS_VERTICAL", 1, "M 0 0 L 0 10"),
        ("HS_FDIAGONAL", 2, "M 0 0 L 10 10"),
        ("HS_BDIAGONAL", 3, "M 0 10 L 10 0"),
        ("HS_CROSS", 4, "M 0 0 L 10 0 M 0 0 L 0 10"),
        ("HS_DIAGCROSS", 5, "M 0 0 L 10 10 M 0 10 L 10 0"),
    ];

    for (desc, hatch, expected) in cases {
        let svg = draw(vec![
            record(EMR_CREATEBRUSHINDIRECT, &[1, 2, 0x0000_00FF, hatch]),
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_RECTANGLE, &[1, 2, 3, 4]),
        ]);

        assert_eq!(attributes(&svg, "d"), [expected], "{desc}: {svg}");
        assert_eq!(attributes(&svg, "stroke")[0], "#FF0000", "{desc}: {svg}");
    }
}

#[test]
fn a_hatch_is_visible_at_a_small_scale() {
    let svg = draw(vec![
        record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
        record(EMR_SETWINDOWEXTEX, &[10_000, 10_000]),
        record(EMR_CREATEBRUSHINDIRECT, &[1, 2, 0, 0]),
        record(EMR_SELECTOBJECT, &[1]),
        record(EMR_RECTANGLE, &[0, 0, 5000, 5000]),
    ]);

    // A pattern without a size disables the fill.
    assert_eq!(attributes(&svg, "width")[0], "1", "{svg}");
}

#[test]
fn pen_styles_determine_the_line() {
    const PS_SOLID: i32 = 0;
    const PS_DASH: i32 = 1;
    const PS_DOT: i32 = 2;
    const PS_DASHDOT: i32 = 3;
    const PS_DASHDOTDOT: i32 = 4;
    const PS_INSIDEFRAME: i32 = 6;

    const PS_GEOMETRIC: i32 = 0x0001_0000;

    // (description, style, width, stroke-linecap, stroke-dasharray of
    // EMR_CREATEPEN, stroke-dasharray of EMR_EXTCREATEPEN)
    let cases = [
        ("Solid", PS_SOLID, 3, "round", "none", "none"),
        ("Inside of the frame", PS_INSIDEFRAME, 3, "round", "none", "none"),
        ("Dash of the thinnest pen", PS_DASH, 0, "butt", "10 10", "10 10"),
        ("Dash", PS_DASH, 1, "butt", "10 10", "10 10"),
        ("Dot", PS_DOT, 1, "butt", "1 10", "1 10"),
        ("Dash dot", PS_DASHDOT, 1, "butt", "10 2 1 2", "10 2 1 2"),
        (
            "Dash dot dot",
            PS_DASHDOTDOT,
            1,
            "butt",
            "10 2 1 2 1 2",
            "10 2 1 2 1 2",
        ),
        ("Dash of two pixels", PS_DASH, 2, "round", "none", "18 22"),
        ("Dash of three pixels", PS_DASH, 3, "round", "none", "27 33"),
        ("Wide dash", PS_DASH, 4000, "round", "none", "36000 44000"),
        ("Wide dot", PS_DOT, 4000, "round", "none", "0 44000"),
        (
            "Wide dash dot",
            PS_DASHDOT,
            4000,
            "round",
            "none",
            "36000 12000 0 12000",
        ),
        (
            "Wide dash dot dot",
            PS_DASHDOTDOT,
            20_000,
            "round",
            "none",
            "180000 60000 0 60000 0 60000",
        ),
    ];

    for (desc, style, width, line_cap, created, extended) in cases {
        let pens = [
            (record(EMR_CREATEPEN, &[1, style, width, 0, 0]), created),
            (
                record(EMR_EXTCREATEPEN, &[
                    1,
                    0,
                    0,
                    0,
                    0,
                    PS_GEOMETRIC | style,
                    width,
                    0,
                    0,
                    0,
                    0,
                ]),
                extended,
            ),
        ];

        for (pen, dash_array) in pens {
            let svg = draw(vec![
                pen,
                record(EMR_SELECTOBJECT, &[1]),
                record(EMR_LINETO, &[3, 4]),
            ]);

            for (name, expected) in
                [("stroke-linecap", line_cap), ("stroke-dasharray", dash_array)]
            {
                assert_eq!(attributes(&svg, name), [expected], "{desc}: {svg}");
            }
        }
    }
}

#[test]
fn a_created_pen_of_another_style_is_solid() {
    let draw_in_style = |style: i32, width: i32| {
        draw(vec![
            record(EMR_CREATEPEN, &[1, style, width, 0, 0x00FF_0000]),
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_LINETO, &[3, 4]),
        ])
    };

    // Only thin lines show dashes, and only wide ones show caps.
    for width in [1, 3] {
        let expected = draw_in_style(0, width);

        // PS_USERSTYLE, PS_ALTERNATE, no style at all, PS_ENDCAP_SQUARE,
        // PS_GEOMETRIC with PS_DASH, and a negative number
        for style in [7, 8, 9, 0x0100, 0x0001_0001, -1] {
            assert_eq!(
                draw_in_style(style, width),
                expected,
                "{style:#X}, {width}",
            );
        }
    }
}

#[test]
fn a_pen_that_draws_nothing_does_not_need_a_valid_brush() {
    // BS_SOLID, BS_HATCHED without PS_GEOMETRIC, BS_PATTERN8X8, an unknown
    // style, and one of 4 bytes
    for brush_style in [0, 2, 7, 12, 0x0001_0000] {
        let svg = draw(vec![
            record(EMR_CREATEPEN, &[1, 0, 1, 0, 0x0000_00FF]),
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_EXTCREATEPEN, &[
                1,
                0,
                0,
                0,
                0,
                5,
                1,
                brush_style,
                0,
                12,
                0,
            ]),
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_RECTANGLE, &[10, 10, 50, 50]),
        ]);

        assert!(
            attributes(&svg, "stroke-opacity").iter().all(|v| *v == "0.00"),
            "{brush_style:#X}: {svg}",
        );
        assert!(!svg.contains("#FF0000"), "{brush_style:#X}: {svg}");
    }
}

#[test]
fn styles_of_a_geometric_pen_are_independent() {
    // (ExtLogPen style, stroke, stroke-dasharray, linecap, linejoin)
    let cases = [
        (0x0001_0000, "#0000FF", "none", "round", "round"),
        (0x0001_0200, "#0000FF", "none", "butt", "round"),
        (0x0001_2000, "#0000FF", "none", "round", "miter"),
        // The caps are a part of the length of a dash.
        (0x0001_1101, "#0000FF", "27 33", "square", "bevel"),
        (0x0001_2203, "#0000FF", "30 6 3 6", "butt", "miter"),
        (0x0001_0006, "#0000FF", "none", "round", "round"),
        (0x0001_0007, "#0000FF", "none", "round", "round"),
        (0x0001_0008, "#0000FF", "0 33", "round", "round"),
    ];

    for (style, stroke, dash_array, line_cap, line_join) in cases {
        let svg = draw(vec![
            record(EMR_EXTCREATEPEN, &[
                1,
                0,
                0,
                0,
                0,
                style,
                3,
                0,
                0x00FF_0000,
                0,
                0,
            ]),
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_LINETO, &[3, 4]),
        ]);

        for (name, expected) in [
            ("stroke", stroke),
            ("stroke-dasharray", dash_array),
            ("stroke-linecap", line_cap),
            ("stroke-linejoin", line_join),
        ] {
            assert_eq!(attributes(&svg, name), [expected], "{style:#X}: {svg}");
        }
    }
}

#[test]
fn lines_of_a_single_pixel_have_no_caps_and_no_round_joins() {
    // (ExtLogPen style, width, extent of the viewport, stroke-width, linecap,
    // linejoin)
    let cases = [
        (0x0001_0000, 1, 100, "1", "butt", "miter"),
        (0x0001_2200, 1, 100, "1", "butt", "miter"),
        (0x0001_1100, 1, 100, "1", "butt", "bevel"),
        (0x0001_1100, 4, 25, "1", "butt", "bevel"),
        (0x0001_0000, 2, 100, "2", "round", "round"),
        (0x0001_1100, 1, 200, "2", "square", "bevel"),
    ];

    for (style, width, extent, line_width, line_cap, line_join) in cases {
        let svg = draw(vec![
            record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
            record(EMR_SETVIEWPORTEXTEX, &[extent, extent]),
            record(EMR_EXTCREATEPEN, &[
                1, 0, 0, 0, 0, style, width, 0, 0, 0, 0,
            ]),
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_LINETO, &[3, 4]),
        ]);

        for (name, expected) in [
            ("stroke-width", line_width),
            ("stroke-linecap", line_cap),
            ("stroke-linejoin", line_join),
        ] {
            assert_eq!(attributes(&svg, name), [expected], "{style:#X}: {svg}");
        }
    }
}

#[test]
fn dashes_are_scaled_with_the_width_of_the_pen() {
    const PS_DASH: i32 = 1;
    const PS_GEOMETRIC: i32 = 0x0001_0000;

    // (extent of the viewport, stroke-width, stroke-dasharray of
    // EMR_CREATEPEN, stroke-dasharray of EMR_EXTCREATEPEN)
    let cases = [
        ([200, 200], "6", "none", "54 66"),
        ([100, 100], "3", "none", "27 33"),
        ([10, 10], "1", "10 10", "10 10"),
        // Only the horizontal scale matters.
        ([30, 300], "1", "10 10", "10 10"),
        ([300, 30], "9", "none", "81 99"),
    ];

    for (extent, width, created, extended) in cases {
        let pens = [
            (record(EMR_CREATEPEN, &[1, PS_DASH, 3, 0, 0]), created),
            (
                record(EMR_EXTCREATEPEN, &[
                    1,
                    0,
                    0,
                    0,
                    0,
                    PS_GEOMETRIC | PS_DASH,
                    3,
                    0,
                    0,
                    0,
                    0,
                ]),
                extended,
            ),
        ];

        for (pen, dash_array) in pens {
            let svg = draw(vec![
                record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
                record(EMR_SETVIEWPORTEXTEX, &extent),
                pen,
                record(EMR_SELECTOBJECT, &[1]),
                record(EMR_LINETO, &[3, 4]),
            ]);

            for (name, expected) in
                [("stroke-width", width), ("stroke-dasharray", dash_array)]
            {
                assert_eq!(attributes(&svg, name), [expected], "{svg}");
            }
        }
    }
}

#[test]
fn pens_are_as_wide_as_a_horizontal_line_is_long() {
    // (description, world transform, stroke-width)
    let cases = [
        ("Not transformed", [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], "3"),
        ("Wider", [4.0, 0.0, 0.0, 1.0, 0.0, 0.0], "12"),
        ("Taller", [1.0, 0.0, 0.0, 4.0, 0.0, 0.0], "3"),
        ("Wider and turned", [0.0, 4.0, -1.0, 0.0, 50.0, 0.0], "12"),
        ("Taller and turned", [0.0, 1.0, -4.0, 0.0, 50.0, 0.0], "3"),
        ("Turned by less", [3.0, 4.0, 0.0, 1.0, 0.0, 0.0], "15"),
        ("Sheared", [1.0, 0.0, 5.0, 1.0, 0.0, 0.0], "3"),
        ("Mirrored", [-2.0, 0.0, 0.0, 1.0, 50.0, 0.0], "6"),
        ("Without a width", [0.0, 0.0, 0.0, 1.0, 0.0, 0.0], "1"),
    ];

    for (desc, world, width) in cases {
        let svg = draw(vec![
            set_world(world),
            record(EMR_CREATEPEN, &[1, 0, 3, 0, 0]),
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_LINETO, &[3, 4]),
        ]);

        assert_eq!(attributes(&svg, "stroke-width"), [width], "{desc}: {svg}");
    }
}

/// The size of text grows with the mean of both scales, and its transform
/// applies to the outlines as well. Whether they show dashes, caps and joins
/// depends on the width that other lines have.
#[test]
fn the_outlines_of_text_grow_along_with_it() {
    const PS_DASH: i32 = 1;

    // (description, world transform, width of the pen, stroke-width of a line
    // and of the text, stroke-dasharray of both)
    let cases = [
        ("Wider", [4.0, 0.0, 0.0, 1.0, 0.0, 0.0], 3, ["12", "6"], [
            "none", "none",
        ]),
        (
            "Wider and mirrored",
            [-4.0, 0.0, 0.0, 1.0, 50.0, 0.0],
            3,
            ["12", "6"],
            ["none", "none"],
        ),
        (
            "Taller and mirrored",
            [-1.0, 0.0, 0.0, 4.0, 50.0, 0.0],
            3,
            ["3", "6"],
            ["none", "none"],
        ),
        (
            "Wider and turned",
            [0.0, 4.0, -1.0, 0.0, 50.0, 0.0],
            3,
            ["12", "6"],
            ["none", "none"],
        ),
        (
            "Larger and turned",
            [0.0, 2.0, -2.0, 0.0, 50.0, 0.0],
            3,
            ["6", "6"],
            ["none", "none"],
        ),
        (
            "Taller with a thin pen",
            [-1.0, 0.0, 0.0, 4.0, 50.0, 0.0],
            1,
            ["1", "2"],
            ["10 10", "20 20"],
        ),
        (
            "Wider and flat with a thin pen",
            [4.0, 0.0, 0.0, 0.05, 0.0, 0.0],
            1,
            ["4", "1"],
            ["none", "none"],
        ),
    ];

    for (desc, world, width, widths, dash_arrays) in cases {
        for draw_path in [EMR_STROKEPATH, EMR_STROKEANDFILLPATH] {
            let svg = draw(vec![
                set_world(world),
                record(EMR_CREATEPEN, &[1, PS_DASH, width, 0, 0]),
                record(EMR_SELECTOBJECT, &[1]),
                record(EMR_BEGINPATH, &[]),
                record(EMR_MOVETOEX, &[1, 2]),
                record(EMR_LINETO, &[3, 4]),
                text_in_mode(GM_ADVANCED, 5, 6),
                record(EMR_ENDPATH, &[]),
                record(draw_path, &[0, 0, 100, 100]),
            ]);

            for (name, expected) in
                [("stroke-width", widths), ("stroke-dasharray", dash_arrays)]
            {
                assert_eq!(attributes(&svg, name), expected, "{desc}: {svg}");
            }
        }
    }
}

#[test]
fn the_corners_of_text_have_a_limit_along_with_other_lines() {
    const PS_JOIN_MITER: i32 = 0x2000;
    const PS_GEOMETRIC: i32 = 0x0001_0000;
    const STYLE: i32 = PS_GEOMETRIC | PS_JOIN_MITER;

    // (description, world transform, stroke-width and stroke-miterlimit of a
    // line and of the text)
    let cases = [
        (
            "Only the line is wide",
            [4.0, 0.0, 0.0, 0.05, 0.0, 0.0],
            ["4", "1"],
            vec!["10", "10"],
        ),
        (
            "Only the outlines of the text are wide",
            [-1.0, 0.0, 0.0, 4.0, 50.0, 0.0],
            ["1", "2"],
            vec![],
        ),
    ];

    for (desc, world, widths, limits) in cases {
        let mut records = vec![
            set_world(world),
            record(EMR_EXTCREATEPEN, &[1, 0, 0, 0, 0, STYLE, 1, 0, 0, 0, 0]),
            record(EMR_SELECTOBJECT, &[1]),
        ];
        records.extend(stroked_path(&[
            record(EMR_MOVETOEX, &[1, 2]),
            record(EMR_LINETO, &[3, 4]),
            text_in_mode(GM_ADVANCED, 5, 6),
        ]));
        let svg = draw(records);

        assert_eq!(attributes(&svg, "stroke-width"), widths, "{desc}: {svg}");
        assert_eq!(
            attributes(&svg, "stroke-miterlimit"),
            limits,
            "{desc}: {svg}",
        );
    }
}

#[test]
fn a_created_pen_can_draw_nothing() {
    const PS_NULL: i32 = 5;

    let svg = draw(vec![
        record(EMR_CREATEPEN, &[1, PS_NULL, 3, 0, 0x00FF_0000]),
        record(EMR_SELECTOBJECT, &[1]),
        record(EMR_LINETO, &[3, 4]),
    ]);

    assert_eq!(attributes(&svg, "stroke"), ["none"], "{svg}");
    assert!(attributes(&svg, "stroke-width").is_empty(), "{svg}");
}

#[test]
fn only_some_pens_get_wider_along_with_the_page() {
    const PS_DASH: i32 = 1;
    const PS_GEOMETRIC: i32 = 0x0001_0000;
    const WHITE_PEN: i32 = i32::MIN + 6;
    const BLACK_PEN: i32 = i32::MIN + 7;

    let created = |width| record(EMR_CREATEPEN, &[1, 0, width, 0, 0]);
    let extended = |style, width| {
        record(EMR_EXTCREATEPEN, &[1, 0, 0, 0, 0, style, width, 0, 0, 0, 0])
    };
    let select = |index| record(EMR_SELECTOBJECT, &[index]);
    // (description, records, width of the line on a page that is ten times as
    // large)
    let cases = [
        ("EMR_CREATEPEN", vec![created(3), select(1)], "30"),
        ("EMR_CREATEPEN of a unit", vec![created(1), select(1)], "10"),
        ("EMR_CREATEPEN without a width", vec![created(0), select(1)], "1"),
        ("EMR_CREATEPEN below zero", vec![created(-3), select(1)], "30"),
        ("Geometric", vec![extended(PS_GEOMETRIC, 3), select(1)], "30"),
        ("Cosmetic", vec![extended(0, 1), select(1)], "1"),
        ("Cosmetic, dashed", vec![extended(PS_DASH, 1), select(1)], "1"),
        // The specification allows no other width than one, but GDI+ writes
        // such pens.
        ("Cosmetic, wide", vec![extended(0, 3), select(1)], "1"),
        ("WHITE_PEN", vec![select(WHITE_PEN)], "1"),
        ("BLACK_PEN", vec![created(3), select(1), select(BLACK_PEN)], "1"),
        ("No pen selected", vec![], "1"),
    ];

    for (desc, pen, expected) in cases {
        let mut records = vec![
            record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
            record(EMR_SETWINDOWEXTEX, &[100, 100]),
            record(EMR_SETVIEWPORTEXTEX, &[1000, 1000]),
        ];
        records.extend(pen);
        records.push(record(EMR_LINETO, &[3, 4]));
        let svg = draw(records);

        assert_eq!(
            attributes(&svg, "stroke-width"),
            [expected],
            "{desc}: {svg}",
        );
    }
}

#[test]
fn mitered_corners_have_a_limit() {
    const PS_JOIN_ROUND: i32 = 0;
    const PS_JOIN_BEVEL: i32 = 0x1000;
    const PS_JOIN_MITER: i32 = 0x2000;
    const PS_GEOMETRIC: i32 = 0x0001_0000;

    let limit = |limit| vec![record(EMR_SETMITERLIMIT, &[limit])];
    // (style and width of the pen, records, limit)
    let cases = [
        // The one that GDI starts with
        ((PS_JOIN_MITER, 3), vec![], Some("10")),
        ((PS_JOIN_MITER, 3), limit(3), Some("3")),
        ((PS_JOIN_MITER, 3), limit(1), Some("1")),
        ((PS_JOIN_MITER, 2), limit(3), Some("3")),
        // GDI rejects this value, and keeps the former one.
        ((PS_JOIN_MITER, 3), limit(0), Some("10")),
        ((PS_JOIN_MITER, 3), [limit(3), limit(0)].concat(), Some("3")),
        // The others have no such corners.
        ((PS_JOIN_MITER, 1), limit(3), None),
        ((PS_JOIN_BEVEL, 3), limit(3), None),
        ((PS_JOIN_ROUND, 3), limit(3), None),
    ];

    for ((join, width), mut records, expected) in cases {
        let style = PS_GEOMETRIC | join;
        records.extend([
            record(EMR_EXTCREATEPEN, &[
                1, 0, 0, 0, 0, style, width, 0, 0, 0, 0,
            ]),
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_RECTANGLE, &[10, 20, 30, 50]),
        ]);
        let svg = draw(records);

        assert_eq!(
            attributes(&svg, "stroke-miterlimit"),
            Vec::from_iter(expected),
            "{join:#X}, {width}: {svg}",
        );
    }
}

#[test]
fn wide_pens_keep_32bit_widths() {
    const PS_GEOMETRIC: i32 = 0x0001_0000;

    // (window extent, viewport extent, logical width, expected stroke-width)
    let cases = [
        (100, 100, 40_000_u32, "40000"),
        (10_000, 100, 40_000, "400"),
        (10_000, 100, 70_000, "700"),
        (100, 100, u32::MAX, "4294967295"),
        (100, 100, 0, "1"),
    ];

    for (window, viewport, width, expected) in cases {
        let svg = draw(vec![
            record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
            record(EMR_SETWINDOWEXTEX, &[window, window]),
            record(EMR_SETVIEWPORTEXTEX, &[viewport, viewport]),
            record(EMR_EXTCREATEPEN, &[
                1,
                0,
                0,
                0,
                0,
                PS_GEOMETRIC,
                width.cast_signed(),
                0,
                0x00FF_0000,
                0,
                0,
            ]),
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_LINETO, &[3, 4]),
        ]);

        assert_eq!(
            attributes(&svg, "stroke-width"),
            [expected],
            "window={window}, viewport={viewport}, width={width}: {svg}",
        );
    }

    // EMR_CREATEPEN also converts a 32-bit LogPen width through LogPenEx.
    let svg = draw(vec![
        record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
        record(EMR_SETWINDOWEXTEX, &[10_000, 10_000]),
        record(EMR_SETVIEWPORTEXTEX, &[100, 100]),
        record(EMR_CREATEPEN, &[1, 0, 40_000, 0, 0]),
        record(EMR_SELECTOBJECT, &[1]),
        record(EMR_LINETO, &[3, 4]),
    ]);
    assert_eq!(attributes(&svg, "stroke-width"), ["400"], "{svg}");
}

/// The parser does not return such a record, but a caller of the player can
/// build it.
#[test]
fn a_record_without_a_font_is_rejected() {
    use emf_core::{converter::Player, parser};

    let err = emf_core::converter::SVGPlayer::new()
        .ext_create_font_indirect_w(1, parser::EMR_EXTCREATEFONTINDIRECTW {
            record_type: parser::RecordType::EMR_EXTCREATEFONTINDIRECTW,
            size: parser::Size::from(12),
            ih_fonts: 1,
            elw: parser::ELW::LogFontExDv(vec![]),
        })
        .err()
        .expect("the record is accepted");

    // Without a header, the index of the font is invalid as well.
    assert!(err.to_string().contains("holds no font"), "{err}");
}

#[test]
fn a_font_turns_the_baseline_and_the_characters() {
    // (escapement, orientation, transform, rotate)
    let cases = [
        (0, 0, &[][..], &[][..]),
        (900, 900, &["rotate(-90, 1 2)"], &[]),
        (900, 0, &["rotate(-90, 1 2)"], &["90"]),
        (0, 900, &[], &["-90"]),
        (300, 450, &["rotate(-30, 1 2)"], &["-15"]),
        // The angles are in tenths of degrees.
        (905, 905, &["rotate(-90.5, 1 2)"], &[]),
        (-5, 0, &["rotate(0.5, 1 2)"], &["-0.5"]),
    ];

    for (escapement, orientation, transform, rotate) in cases {
        let svg = draw(vec![
            create_font(-20, escapement, orientation),
            record(EMR_SELECTOBJECT, &[1]),
            text_in_mode(GM_ADVANCED, 1, 2),
        ]);

        assert_eq!(attributes(&svg, "transform"), transform, "{svg}");
        assert_eq!(attributes(&svg, "rotate"), rotate, "{svg}");
    }
}

#[test]
fn characters_follow_the_baseline_in_the_compatible_graphics_mode() {
    // (extent of the window, escapement, orientation, transform)
    let cases = [
        ([100, 100], 0, 900, &[][..]),
        ([100, 100], 900, 0, &["rotate(-90, 10 20)"]),
        ([100, 100], 300, 450, &["rotate(-30, 10 20)"]),
        // Text is not mirrored along with one of the axes, but its angle is
        // reversed.
        ([100, -100], 0, 900, &[]),
        ([100, -100], 900, 900, &["rotate(90, 10 -20)"]),
        ([-100, 100], 900, 0, &["rotate(90, -10 20)"]),
        ([-100, -100], 900, 900, &["rotate(-90, -10 -20)"]),
    ];

    for (window, escapement, orientation, transform) in cases {
        let svg = draw(vec![
            record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
            record(EMR_SETWINDOWEXTEX, &window),
            record(EMR_SETVIEWPORTEXTEX, &[100, 100]),
            create_font(-20, escapement, orientation),
            record(EMR_SELECTOBJECT, &[1]),
            text(10, 20),
        ]);

        assert_eq!(attributes(&svg, "transform"), transform, "{svg}");
        assert!(attributes(&svg, "rotate").is_empty(), "{svg}");
    }
}

#[test]
fn a_font_sets_the_style_of_the_text() {
    // (Italic, Underline and StrikeOut, style of the text)
    let cases = [
        ([0, 0, 0], ""),
        ([1, 0, 0], "font-style: italic;"),
        ([0, 1, 0], "text-decoration: underline;"),
        ([0, 0, 1], "text-decoration: line-through;"),
        (
            [1, 1, 1],
            "font-style: italic;text-decoration: underline line-through;",
        ),
    ];

    for ([italic, underline, strike_out], style) in cases {
        let mut params = vec![1, -20, 0, 0, 0, 400];
        params.extend(packed(&[italic, underline, strike_out, 0]));
        params.resize(81, 0);
        let svg = draw(vec![
            record(EMR_EXTCREATEFONTINDIRECTW, &params),
            record(EMR_SELECTOBJECT, &[1]),
            text(1, 2),
        ]);

        assert_eq!(attributes(&svg, "style"), [style], "{svg}");
    }
}

#[test]
fn text_follows_the_transform() {
    const QUARTER_TURN: [f32; 6] = [0.0, 1.0, -1.0, 0.0, 0.0, 0.0];
    const MIRROR_Y: [f32; 6] = [1.0, 0.0, 0.0, -1.0, 0.0, 100.0];

    let y_up = || {
        vec![
            record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
            record(EMR_SETWINDOWEXTEX, &[100, -100]),
            record(EMR_SETVIEWPORTORGEX, &[0, 100]),
        ]
    };
    let with = |mut records: Vec<Vec<u8>>, world: [f32; 6]| {
        records.push(set_world(world));
        records
    };

    // Text at (10, 20) in a font of 20 units.
    // (description, records, transform in the compatible and in the
    // advanced graphics mode, font size, turn of a font with an escapement
    // of 90 degrees in the compatible mode)
    let cases = [
        (
            "Moved",
            vec![set_world([1.0, 0.0, 0.0, 1.0, 5.0, 7.0])],
            None,
            None,
            "20",
            -90,
        ),
        (
            "Scaled",
            vec![set_world([2.0, 0.0, 0.0, 2.0, 0.0, 0.0])],
            None,
            None,
            "40",
            -90,
        ),
        (
            "Rotated",
            vec![set_world(ROTATION)],
            Some("matrix(0.6 0.8 -0.8 0.6 -10 20)"),
            Some("matrix(0.6 0.8 -0.8 0.6 -10 20)"),
            "20",
            -90,
        ),
        (
            "Quarter turn, scaled",
            vec![set_world(QUARTER_TURN.map(|v| v * 2.0))],
            Some("matrix(0 1 -1 0 -40 20)"),
            Some("matrix(0 1 -1 0 -40 20)"),
            "40",
            -90,
        ),
        (
            "Mirrored",
            vec![set_world(MIRROR_Y)],
            Some("matrix(1 0 0 -1 10 80)"),
            Some("matrix(1 0 0 -1 10 80)"),
            "20",
            -90,
        ),
        // Only the advanced mode mirrors text along with the mapping.
        (
            "y axis pointing up",
            y_up(),
            None,
            Some("matrix(1 0 0 -1 10 80)"),
            "20",
            90,
        ),
        (
            "Rotated on a y axis pointing up",
            with(y_up(), ROTATION),
            Some("matrix(0.6 -0.8 0.8 0.6 -10 80)"),
            Some("matrix(0.6 -0.8 -0.8 -0.6 -10 80)"),
            "20",
            90,
        ),
        (
            "Mirrored back on a y axis pointing up",
            with(y_up(), MIRROR_Y),
            Some("matrix(1 0 0 -1 10 20)"),
            None,
            "20",
            90,
        ),
    ];

    for (desc, records, compatible, advanced, size, compatible_turn) in cases {
        for (mode, matrix, turn) in [
            (GM_COMPATIBLE, compatible, compatible_turn),
            (GM_ADVANCED, advanced, -90),
        ] {
            // (escapement, turn of the font)
            for (escapement, turn) in
                [(0, String::new()), (900, format!("rotate({turn}, 0 0)"))]
            {
                let mut records = records.clone();
                records.push(create_font(-20, escapement, escapement));
                records.push(record(EMR_SELECTOBJECT, &[1]));
                records.push(text_in_mode(mode, 10, 20));
                let svg = draw(records);
                let transform = attributes(&svg, "transform");
                let desc = format!("{desc}, mode {mode}: {svg}");

                assert_eq!(attributes(&svg, "font-size"), [size], "{desc}");

                let Some(matrix) = matrix else {
                    // The text keeps its position as attributes.
                    assert_eq!(
                        transform.len(),
                        usize::from(escapement != 0),
                        "{desc}",
                    );
                    assert!(!svg.contains("matrix"), "{desc}");
                    assert_ne!(texts(&svg)[0].0, "0", "{desc}");
                    continue;
                };

                assert_eq!(
                    transform,
                    [format!("{matrix} {turn}").trim_end()],
                    "{desc}",
                );
                assert_eq!(texts(&svg), [("0", "0", "Hi")], "{desc}");
            }
        }
    }

    // A transform without an area or out of range has no orientation.
    for world in [
        [0.0; 6],
        [1.0, 1.0, 1.0, 1.0, 0.0, 0.0],
        [f32::MAX, f32::MAX, -f32::MAX, f32::MAX, 0.0, 0.0],
        [f32::NAN, 0.0, 0.0, 1.0, 0.0, 0.0],
    ] {
        let svg = draw(vec![set_world(world), text(10, 20)]);

        assert!(attributes(&svg, "transform").is_empty(), "{world:?}: {svg}");
    }
}

#[test]
fn the_text_alignment_determines_the_anchor() {
    // (alignment, text-anchor, dominant-baseline)
    let cases = [
        (0x00, "start", "text-before-edge"),
        (0x01, "start", "text-before-edge"),
        (0x02, "end", "text-before-edge"),
        (0x03, "end", "text-before-edge"),
        (0x06, "middle", "text-before-edge"),
        (0x07, "middle", "text-before-edge"),
        (0x08, "start", "text-after-edge"),
        (0x0A, "end", "text-after-edge"),
        (0x18, "start", "alphabetic"),
        (0x1E, "middle", "alphabetic"),
    ];

    for (alignment, anchor, baseline) in cases {
        let svg = draw(vec![
            record(EMR_SETTEXTALIGN, &[alignment]),
            text_with_spacing(GM_COMPATIBLE, 0, &[]),
        ]);

        assert_eq!(attributes(&svg, "text-anchor"), [anchor], "{alignment}");
        assert_eq!(
            attributes(&svg, "dominant-baseline"),
            [baseline],
            "{alignment}",
        );

        let svg = draw(vec![
            record(EMR_SETTEXTALIGN, &[alignment]),
            text_with_spacing(GM_COMPATIBLE, 0, &[5, 6]),
        ]);

        assert_eq!(
            attributes(&svg, "dominant-baseline"),
            [baseline],
            "{alignment}, with spacing",
        );
    }
}

/// Draws "Hi" like `text_in_mode`, but with other options and spacing.
fn text_with_spacing(mode: i32, options: i32, spacing: &[i32]) -> Vec<u8> {
    let off_dx = if spacing.is_empty() { 0 } else { 64 };
    let mut params = vec![0, 0, 0, 0, mode, 0, 0, 7, 9, 2, 60, options];
    params.extend([off_dx, 0x0069_0048]);
    params.extend(spacing);
    record(EMR_EXTTEXTOUTW, &params)
}

#[test]
fn the_spacing_places_each_character() {
    const ETO_PDY: i32 = 0x2000;
    const TA_RIGHT: i32 = 0x02;
    const TA_CENTER: i32 = 0x06;
    const SPACING: &[i32] = &[5, 6];
    // Each character goes to the right, and then up.
    const SPACING_UP: &[i32] = &[5, 1, 6, 2];
    const BOTH: &[i32] = &[GM_COMPATIBLE, GM_ADVANCED];

    let aligned = |alignment| vec![record(EMR_SETTEXTALIGN, &[alignment])];
    let viewport = |x, y| {
        vec![
            record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
            record(EMR_SETVIEWPORTEXTEX, &[x, y]),
        ]
    };
    let x_left = || {
        vec![
            record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
            record(EMR_SETWINDOWEXTEX, &[-100, 100]),
            record(EMR_SETVIEWPORTORGEX, &[100, 0]),
        ]
    };
    let upside_down_and_wider = || {
        vec![
            record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
            record(EMR_SETWINDOWEXTEX, &[100, -100]),
            record(EMR_SETVIEWPORTORGEX, &[0, 100]),
            record(EMR_SETVIEWPORTEXTEX, &[200, 100]),
        ]
    };
    let turned = |mut records: Vec<Vec<u8>>, angle| {
        records.extend([
            create_font(-20, angle, angle),
            record(EMR_SELECTOBJECT, &[1]),
        ]);
        records
    };
    let doubled = ROTATION.map(|v| v * 2.0);

    // Text at (7, 9).
    // (description, records, graphics modes, options, spacing, x, y)
    let cases = [
        ("Left", vec![], BOTH, 0, SPACING, "7 12", "9"),
        ("Right", aligned(TA_RIGHT), BOTH, 0, SPACING, "-4 1", "9"),
        ("Center", aligned(TA_CENTER), BOTH, 0, SPACING, "1.5 6.5", "9"),
        ("Backwards", vec![], BOTH, 0, &[-5, 6], "7 2", "9"),
        ("Upwards", vec![], BOTH, ETO_PDY, SPACING_UP, "7 12", "9 8"),
        (
            "Right, upwards",
            aligned(TA_RIGHT),
            BOTH,
            ETO_PDY,
            SPACING_UP,
            "-4 1",
            "12 11",
        ),
        (
            "Center, upwards",
            aligned(TA_CENTER),
            BOTH,
            ETO_PDY,
            SPACING_UP,
            "1.5 6.5",
            "10.5 9.5",
        ),
        (
            "Enlarged",
            viewport(200, 300),
            BOTH,
            ETO_PDY,
            SPACING_UP,
            "14 24",
            "27 24",
        ),
        // The reference point is at (2.31, 2.97), and the second character
        // 1.65 behind it.
        ("Reduced", viewport(33, 33), BOTH, 0, SPACING, "2 3.65", "3"),
        // 1.666... behind the reference point
        (
            "Reduced to a third",
            vec![
                record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
                record(EMR_SETWINDOWEXTEX, &[300, 300]),
            ],
            BOTH,
            0,
            SPACING,
            "2 3.67",
            "3",
        ),
        // The transform of these has the position.
        ("Rotated", vec![set_world(ROTATION)], BOTH, 0, SPACING, "0 5", "0"),
        (
            "Rotated, enlarged",
            vec![set_world(doubled)],
            BOTH,
            ETO_PDY,
            SPACING_UP,
            "0 10",
            "0 -2",
        ),
        (
            "x axis to the left",
            x_left(),
            &[GM_COMPATIBLE],
            0,
            SPACING,
            "93 98",
            "9",
        ),
        (
            "x axis to the left, mirrored",
            x_left(),
            &[GM_ADVANCED],
            0,
            SPACING,
            "0 5",
            "0",
        ),
        (
            "Turned",
            turned(vec![], 900),
            BOTH,
            ETO_PDY,
            SPACING_UP,
            "7 12",
            "9 8",
        ),
        (
            "Turned on a page that is upside down",
            turned(
                vec![
                    record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
                    record(EMR_SETWINDOWEXTEX, &[100, -100]),
                    record(EMR_SETVIEWPORTORGEX, &[0, 100]),
                ],
                900,
            ),
            &[GM_COMPATIBLE],
            ETO_PDY,
            SPACING_UP,
            "7 12",
            "91 90",
        ),
        (
            "Upside down and wider",
            upside_down_and_wider(),
            &[GM_COMPATIBLE],
            ETO_PDY,
            SPACING_UP,
            "14 24",
            "91 90",
        ),
        // The transform mirrors the text, and has all but its scale, which is
        // the square root of two.
        (
            "Upside down and wider, mirrored",
            upside_down_and_wider(),
            &[GM_ADVANCED],
            ETO_PDY,
            SPACING_UP,
            "0 7.07",
            "0 -1.41",
        ),
        // The baseline points up, where a unit is one pixel. A unit to its
        // left is two pixels.
        (
            "Turned, wider",
            turned(viewport(200, 100), 900),
            BOTH,
            ETO_PDY,
            SPACING_UP,
            "14 19",
            "9 7",
        ),
        // On the wider page, the baseline leaves the 45 degrees at which the
        // characters are drawn.
        (
            "Turned halfway, wider",
            turned(viewport(200, 100), 450),
            BOTH,
            ETO_PDY,
            SPACING_UP,
            "14 21",
            "9 10",
        ),
        (
            "Too far",
            viewport(200, 200),
            BOTH,
            0,
            &[i32::MAX, 0],
            "14 2147483647",
            "18",
        ),
        (
            "Too far back",
            viewport(200, 200),
            BOTH,
            0,
            &[i32::MIN, 0],
            "14 -2147483648",
            "18",
        ),
    ];

    for (desc, records, modes, options, spacing, x, y) in cases {
        for mode in modes {
            let mut records = records.clone();
            records.push(text_with_spacing(*mode, options, spacing));
            let svg = draw(records);
            let desc = format!("{desc}, mode {mode}: {svg}");

            assert_eq!(attributes(&svg, "x"), [x], "{desc}");
            assert_eq!(attributes(&svg, "y"), [y], "{desc}");
            assert_eq!(attributes(&svg, "text-anchor"), ["start"], "{desc}");
        }
    }
}

#[test]
fn a_character_of_two_bytes_gets_a_single_place() {
    const SHIFTJIS_CHARSET: u8 = 0x80;

    let mut font = vec![1, -20, 0, 0, 0, 400];
    font.extend(packed(&[0, 0, 0, SHIFTJIS_CHARSET]));
    font.resize(81, 0);
    let svg = draw(vec![
        record(EMR_EXTCREATEFONTINDIRECTW, &font),
        record(EMR_SELECTOBJECT, &[1]),
        poly_text(EMR_POLYTEXTOUTA, &[(7, 9, 3, b"\x82\xA0A")]),
    ]);

    assert_eq!(attributes(&svg, "x"), ["7 17"], "{svg}");
    assert_eq!(texts(&svg), [("7", "9", "\u{3042}A")], "{svg}");
}

/// Draws `string`, whose units of UTF-16 are five logical units apart, at
/// (7, 9).
fn evenly_spaced_text(string: &str) -> Vec<u8> {
    let bytes = utf16(string);

    poly_text(EMR_POLYTEXTOUTW, &[(7, 9, bytes.len() / 2, &bytes)])
}

#[test]
fn strings_whose_characters_depend_on_each_other_are_drawn_as_a_whole() {
    // (string, whether each character gets a place)
    let cases = [
        ("Hi", true),
        ("\u{65E5}\u{672C}", true),
        // Combining marks
        ("e\u{2FF}", true),
        ("e\u{300}", false),
        ("e\u{36F}", false),
        ("e\u{370}", true),
        // Hebrew, Arabic, Devanagari, Thai and other scripts
        ("a\u{58F}", true),
        ("a\u{590}", false),
        ("\u{5E9}\u{5DC}", false),
        ("\u{627}\u{644}", false),
        ("\u{915}\u{93F}", false),
        ("\u{E01}\u{E33}", false),
        ("a\u{109F}", false),
        ("a\u{10A0}", true),
        ("a\u{177F}", true),
        ("a\u{1780}", false),
        ("a\u{18AF}", false),
        ("a\u{18B0}", true),
        ("a\u{18FF}", true),
        ("a\u{1900}", false),
        ("\u{1B13}\u{1B3E}", false),
        ("a\u{1CFF}", false),
        ("a\u{1D00}", true),
        ("a\u{A7FF}", true),
        ("a\u{A800}", false),
        ("\u{A98F}\u{A9BA}", false),
        ("a\u{ABFF}", false),
        // Parts of Korean syllables, and whole ones
        ("a\u{10FF}", true),
        ("a\u{1100}", false),
        ("\u{1112}\u{1161}\u{11AB}", false),
        ("a\u{11FF}", false),
        ("a\u{1200}", true),
        ("a\u{AC00}", true),
        ("\u{D55C}\u{AE00}", true),
        ("a\u{D7AF}", true),
        ("a\u{D7B0}", false),
        ("a\u{D7FF}", false),
        ("a\u{E000}", true),
        // Characters that control the others
        ("a\u{200A}", true),
        ("a\u{200B}", false),
        ("a\u{200F}", false),
        ("a\u{2010}", true),
        ("a\u{2029}", true),
        ("a\u{202A}", false),
        ("a\u{202E}", false),
        ("a\u{202F}", true),
        ("a\u{205F}", true),
        ("a\u{2060}", false),
        ("a\u{206F}", false),
        ("a\u{2070}", true),
        // Presentation forms and variations
        ("a\u{FB1C}", true),
        ("a\u{FB1D}", false),
        ("a\u{FDCF}", false),
        ("a\u{FDFF}", false),
        ("a\u{FE00}", false),
        ("a\u{FE0F}", false),
        ("a\u{FE10}", true),
        ("a\u{FE1F}", true),
        ("a\u{FE20}", false),
        ("a\u{FE2F}", false),
        ("a\u{FE30}", true),
        ("a\u{FE6F}", true),
        ("a\u{FE70}", false),
        ("a\u{FEFF}", false),
        ("a\u{FF00}", true),
        // Two units of UTF-16
        ("a\u{10000}", false),
        ("a\u{1F600}", false),
    ];

    for (string, is_placed) in cases {
        let svg = draw(vec![
            record(EMR_SETTEXTALIGN, &[2]),
            evenly_spaced_text(string),
        ]);
        let (x, anchor) =
            if is_placed { ("-3 2", "start") } else { ("7", "end") };

        assert_eq!(attributes(&svg, "x"), [x], "{string:?}: {svg}");
        assert_eq!(attributes(&svg, "text-anchor"), [anchor], "{string:?}");
    }

    // A line below or through the text would have gaps between characters.
    for (underline, strike_out) in [(1, 0), (0, 1)] {
        let mut font = vec![1, -20, 0, 0, 0, 400];
        font.extend(packed(&[0, underline, strike_out, 0]));
        font.resize(81, 0);
        let svg = draw(vec![
            record(EMR_EXTCREATEFONTINDIRECTW, &font),
            record(EMR_SELECTOBJECT, &[1]),
            evenly_spaced_text("Hi"),
        ]);

        assert_eq!(attributes(&svg, "x"), ["7"], "{svg}");
    }
}

#[test]
fn characters_that_an_svg_leaves_out_keep_the_places_of_the_others() {
    // (string, content, x, xml:space)
    let cases: [(&str, &str, &str, &[&str]); 10] = [
        ("a b", "a b", "7 12 17", &[]),
        ("ab ", "ab ", "7 12 17", &[]),
        (" ab", " ab", "7 12 17", &["preserve"]),
        ("a  b", "a  b", "7 12 17 22", &["preserve"]),
        ("a\tb", "a b", "7 12 17", &[]),
        ("a\r\nb", "a  b", "7 12 17 22", &["preserve"]),
        ("a\u{1}b", "ab", "7 17", &[]),
        ("\0a\u{FFFE}b", "ab", "12 22", &[]),
        ("\0a\u{FFFF}b", "ab", "12 22", &[]),
        // No character is left that could have a place.
        ("\0\u{1}", "", "7", &[]),
    ];

    for (string, content, x, space) in cases {
        let svg = draw(vec![evenly_spaced_text(string)]);

        assert_eq!(texts(&svg)[0].2, content, "{string:?}: {svg}");
        assert_eq!(attributes(&svg, "x"), [x], "{string:?}: {svg}");
        assert_eq!(attributes(&svg, "xml:space"), space, "{string:?}: {svg}");
    }
}

#[test]
fn text_moves_the_current_position_when_its_alignment_asks_for_it() {
    const ETO_PDY: i32 = 0x2000;
    const TA_UPDATECP: i32 = 0x01;
    const TA_RIGHT: i32 = 0x02;
    const TA_CENTER: i32 = 0x06;
    const TA_BASELINE: i32 = 0x18;
    const SPACING: &[i32] = &[5, 6];
    // Each character goes to the right, and then up.
    const SPACING_UP: &[i32] = &[5, 1, 6, 2];
    // Position of text that starts at its reference point.
    const LEFT: (&str, &str) = ("40", "30");

    let flipped = |x, y| {
        vec![
            record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
            record(EMR_SETWINDOWEXTEX, &[100 * x, 100 * y]),
            record(EMR_SETVIEWPORTORGEX, &[50 - 50 * x, 50 - 50 * y]),
        ]
    };
    let x_left = || flipped(-1, 1);
    let y_up = || flipped(1, -1);
    let scaled = || vec![set_world([2.0, 0.0, 0.0, 2.0, 0.0, 0.0])];
    let draw = |mapping, alignment, (escapement, orientation), text| {
        let mut records: Vec<Vec<u8>> = mapping;
        records.extend([
            create_font(-20, escapement, orientation),
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_SETTEXTALIGN, &[alignment]),
            record(EMR_MOVETOEX, &[40, 30]),
            text,
            record(EMR_LINETO, &[40, 30]),
        ]);
        draw(records)
    };

    // (description, alignment, escapement, options, spacing, position of the
    // text, position behind it)
    let alignments = [
        ("Left", TA_UPDATECP, 0, 0, SPACING, LEFT, "51 30"),
        ("Baseline", TA_UPDATECP | TA_BASELINE, 0, 0, SPACING, LEFT, "51 30"),
        ("Right", TA_UPDATECP | TA_RIGHT, 0, 0, SPACING, ("29", "30"), "29 30"),
        (
            "Center",
            TA_UPDATECP | TA_CENTER,
            0,
            0,
            SPACING,
            ("34.5", "30"),
            "40 30",
        ),
        ("Backwards", TA_UPDATECP, 0, 0, &[5, -6], LEFT, "39 30"),
        ("Without spacing", TA_UPDATECP, 0, 0, &[], LEFT, "40 30"),
        ("Upwards", TA_UPDATECP, 0, ETO_PDY, SPACING_UP, LEFT, "51 27"),
        (
            "Right, upwards",
            TA_UPDATECP | TA_RIGHT,
            0,
            ETO_PDY,
            SPACING_UP,
            ("29", "33"),
            "29 33",
        ),
        ("Quarter turn", TA_UPDATECP, 900, 0, SPACING, LEFT, "40 19"),
        (
            "Turned, upwards",
            TA_UPDATECP,
            900,
            ETO_PDY,
            SPACING_UP,
            LEFT,
            "37 19",
        ),
        // The strings end at (47.78, 22.22) and (47.78, 37.78).
        ("Rounded", TA_UPDATECP, 450, 0, SPACING, LEFT, "48 22"),
        ("Rounded, down", TA_UPDATECP, -450, 0, SPACING, LEFT, "48 38"),
    ];

    for (desc, alignment, escapement, options, spacing, (x, y), end) in
        alignments
    {
        for (mode, orientation) in [
            (GM_COMPATIBLE, escapement),
            (GM_ADVANCED, escapement),
            // Upright characters on a turned baseline.
            (GM_ADVANCED, 0),
        ] {
            let text = text_with_spacing(mode, options, spacing);
            let angles = (escapement, orientation);
            let svg = draw(vec![], alignment, angles, text);

            assert_eq!(texts(&svg), [(x, y, "Hi")], "{desc}: {svg}");
            assert_eq!(
                attributes(&svg, "d"),
                [format!("M {end} L 40 30")],
                "{desc}",
            );
        }
    }

    // (description, mapping, escapement, position behind the text in the
    // compatible and in the advanced graphics mode)
    let mappings = [
        ("Scaled", scaled(), 0, "M 102 54", "M 102 54"),
        ("x axis to the left", x_left(), 0, "M 71 27", "M 49 27"),
        ("x axis to the left, turned", x_left(), 900, "M 63 41", "M 63 19"),
        ("y axis pointing up", y_up(), 0, "M 51 67", "M 51 73"),
        ("y axis pointing up, turned", y_up(), 900, "M 43 81", "M 37 81"),
    ];

    for (desc, mapping, escapement, compatible, advanced) in mappings {
        for (mode, end) in
            [(GM_COMPATIBLE, compatible), (GM_ADVANCED, advanced)]
        {
            let text = text_with_spacing(mode, ETO_PDY, SPACING_UP);
            let angles = (escapement, escapement);
            let svg = draw(mapping.clone(), TA_UPDATECP, angles, text);
            let data = attributes(&svg, "d");

            assert!(data[0].starts_with(end), "{desc}, mode {mode}: {svg}");
        }
    }

    // Without the flag, the record has the position of the text.
    let svg = draw(vec![], TA_BASELINE, (0, 0), text(1, 2));

    assert_eq!(texts(&svg), [("1", "2", "Hi")], "{svg}");
    assert_eq!(attributes(&svg, "d"), ["M 40 30 L 40 30"]);
}

#[test]
fn an_axis_without_an_extent_does_not_reverse_text() {
    const ETO_PDY: i32 = 0x2000;

    let svg = draw(vec![
        record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
        record(EMR_SETTEXTALIGN, &[1]),
        record(EMR_MOVETOEX, &[40, 30]),
        record(EMR_SETVIEWPORTEXTEX, &[0, 0]),
        text_with_spacing(GM_COMPATIBLE, ETO_PDY, &[5, 1, 6, 2]),
        record(EMR_SETVIEWPORTEXTEX, &[100, 100]),
        record(EMR_LINETO, &[40, 30]),
    ]);

    assert_eq!(attributes(&svg, "d"), ["M 51 27 L 40 30"], "{svg}");
}

#[test]
fn every_text_record_starts_at_the_current_position() {
    let hi = utf16("Hi");
    let mut small = vec![7, 9, 2, 0x0100, GM_COMPATIBLE, 0, 0];
    small.extend(packed(&hi));

    // EMR_SMALLTEXTOUT has no spacing that tells the width of its text.
    let cases = [
        (text(7, 9), vec![("40", "30", "Hi")], "M 50 30 L 0 0"),
        (
            poly_text(EMR_POLYTEXTOUTW, &[(7, 9, 2, &hi), (1, 2, 2, &hi)]),
            vec![("40", "30", "Hi"), ("50", "30", "Hi")],
            "M 60 30 L 0 0",
        ),
        (
            record(EMR_SMALLTEXTOUT, &small),
            vec![("40", "30", "Hi")],
            "M 40 30 L 0 0",
        ),
    ];

    for (record_of_text, expected, line) in cases {
        let svg = draw(vec![
            record(EMR_SETTEXTALIGN, &[1]),
            record(EMR_MOVETOEX, &[40, 30]),
            record_of_text,
            record(EMR_LINETO, &[0, 0]),
        ]);

        assert_eq!(texts(&svg), expected, "{svg}");
        assert_eq!(attributes(&svg, "d"), [line], "{svg}");
    }
}

#[test]
fn a_path_continues_behind_the_text_that_moves_the_current_position() {
    // (text, path)
    let cases = [
        (text(7, 9), "M 40 30 L 40 50 M 50 50 L 0 0 Z"),
        // Without characters, the text moves nothing.
        (with_param(text(7, 9), 9, 0), "M 40 30 L 40 50 L 0 0 Z"),
        // A blank has no outline, but a width.
        (blank_text(), "M 40 30 L 40 50 M 50 50 L 0 0 Z"),
    ];

    for (text, expected) in cases {
        let data = path_data(stroked_path(&[
            record(EMR_SETTEXTALIGN, &[1]),
            record(EMR_MOVETOEX, &[40, 30]),
            record(EMR_LINETO, &[40, 50]),
            text,
            record(EMR_LINETO, &[0, 0]),
            record(EMR_CLOSEFIGURE, &[]),
        ]));

        assert_eq!(data, [expected]);
    }
}

const ETO_OPAQUE: i32 = 0x0002;
const ETO_CLIPPED: i32 = 0x0004;
const ETO_NO_RECT: i32 = 0x0100;

/// Draws `chars` characters of "Hi" at (7, 9) with a rectangle.
fn text_in_rectangle(chars: i32, options: i32, rectangle: [i32; 4]) -> Vec<u8> {
    let [left, top, right, bottom] = rectangle;

    record(EMR_EXTTEXTOUTW, &[
        0,
        0,
        0,
        0,
        GM_COMPATIBLE,
        0,
        0,
        7,
        9,
        chars,
        76,
        options,
        left,
        top,
        right,
        bottom,
        80,
        0x0069_0048,
        5,
        5,
    ])
}

#[test]
fn text_fills_its_rectangle_with_the_background_color() {
    const RECTANGLE: [i32; 4] = [10, 20, 40, 60];

    let opaque = |records: Vec<Vec<u8>>| {
        let mut all = vec![record(EMR_SETBKCOLOR, &[0x0000_00FF])];
        all.extend(records);
        draw(all)
    };
    let in_rectangle = || text_in_rectangle(2, ETO_OPAQUE, RECTANGLE);
    let ansi = || {
        let mut text = in_rectangle();
        text[..4].copy_from_slice(&EMR_EXTTEXTOUTA.to_le_bytes());
        text
    };
    let small = |options: i32, rectangle: &[i32]| {
        let mut params = vec![7, 9, 2, options, GM_COMPATIBLE, 0, 0];
        params.extend(rectangle);
        params.push(0x0069_0048);
        record(EMR_SMALLTEXTOUT, &params)
    };
    let poly = || {
        let hi = utf16("Hi");
        let mut text =
            poly_text(EMR_POLYTEXTOUTW, &[(7, 9, 2, &hi), (1, 2, 2, &hi)]);
        // Options and Rectangle of the second string
        for (i, value) in [ETO_OPAQUE, 10, 20, 40, 60].into_iter().enumerate() {
            text = with_param(text, 8 + 10 + 4 + i, value);
        }
        text
    };

    for (desc, text) in [
        ("EMR_EXTTEXTOUTW", in_rectangle()),
        ("EMR_EXTTEXTOUTA", ansi()),
        ("EMR_SMALLTEXTOUT", small(ETO_OPAQUE, &RECTANGLE)),
        ("EMR_POLYTEXTOUTW", poly()),
        ("Edges the other way around", {
            text_in_rectangle(2, ETO_OPAQUE, [40, 60, 10, 20])
        }),
        ("No characters", text_in_rectangle(0, ETO_OPAQUE, RECTANGLE)),
    ] {
        let svg = opaque(vec![text]);
        let (_, drawing) = svg.split_once("<rect").expect("no rectangle");
        let (tag, above) = drawing.split_once('>').expect("broken element");

        assert_eq!(area(tag), ["10", "20", "30", "40"], "{desc}: {svg}");
        assert_eq!(attributes(tag, "fill"), ["#FF0000"], "{desc}: {svg}");
        assert!(!above.contains("<rect"), "{desc}: {svg}");
        // The string is on top of the rectangle that belongs to it.
        assert_eq!(
            above.contains("<text "),
            desc != "No characters",
            "{desc}: {svg}",
        );
    }

    for (desc, text) in [
        ("No option", text_in_rectangle(2, 0, RECTANGLE)),
        ("Clipped only", text_in_rectangle(2, ETO_CLIPPED, RECTANGLE)),
        (
            "No rectangle",
            text_in_rectangle(2, ETO_OPAQUE | ETO_NO_RECT, RECTANGLE),
        ),
        ("No space for it", text_with_spacing(1, ETO_OPAQUE, &[5, 5])),
        ("No small one", small(ETO_OPAQUE | ETO_NO_RECT, &[])),
        ("No width", text_in_rectangle(2, ETO_OPAQUE, [10, 20, 10, 60])),
        ("No height", text_in_rectangle(2, ETO_OPAQUE, [10, 20, 40, 20])),
    ] {
        let svg = opaque(vec![text]);

        assert!(!svg.contains("#FF0000"), "{desc}: {svg}");
        assert_eq!(svg.matches("<text ").count(), 1, "{desc}: {svg}");
    }

    // The background is white until a record sets another color.
    let svg = draw(vec![in_rectangle()]);

    assert_eq!(attributes(&svg, "fill"), ["#FFFFFF", "#000000"], "{svg}");

    // The rectangle follows the transform.
    for (rectangle, outline) in [
        (RECTANGLE, Some("-10,20 8,44 -24,68 -42,44")),
        ([10, 20, 10, 60], None),
        ([10, 20, 40, 20], None),
    ] {
        let svg = opaque(vec![
            set_world(ROTATION),
            text_in_rectangle(2, ETO_OPAQUE, rectangle),
        ]);

        assert_eq!(
            attributes(&svg, "points"),
            Vec::from_iter(outline),
            "{svg}",
        );
    }
}

#[test]
fn text_is_clipped_to_its_rectangle() {
    const RECTANGLE: [i32; 4] = [10, 20, 40, 60];

    let clipped = || text_in_rectangle(2, ETO_CLIPPED, RECTANGLE);
    let area = || Some(vec![shape("10 20 30 40")]);
    // The clip path of the group around an element
    let clip_of = |svg: &str, tag: &str| {
        let (before, _) = svg.split_once(tag)?;
        let (_, group) = before.rsplit_once("<g ")?;
        let (attributes_of_group, content) = group.split_once('>')?;

        (!content.contains("</g>"))
            .then(|| clip_path(svg, attributes_of_group))
            .flatten()
            .map(|clip_path| clip_path.shapes)
    };
    let small = {
        let mut params = vec![7, 9, 2, ETO_CLIPPED, GM_COMPATIBLE, 0, 0];
        params.extend(RECTANGLE);
        params.push(0x0069_0048);
        record(EMR_SMALLTEXTOUT, &params)
    };
    let cases = [
        ("Clipped", vec![clipped()], area()),
        ("Small", vec![small], area()),
        (
            "Opaque as well",
            vec![text_in_rectangle(2, ETO_CLIPPED | ETO_OPAQUE, RECTANGLE)],
            area(),
        ),
        ("No option", vec![text_in_rectangle(2, 0, RECTANGLE)], None),
        (
            "Opaque only",
            vec![text_in_rectangle(2, ETO_OPAQUE, RECTANGLE)],
            None,
        ),
        (
            "No rectangle",
            vec![text_in_rectangle(2, ETO_CLIPPED | ETO_NO_RECT, RECTANGLE)],
            None,
        ),
        (
            "Within the clipping region",
            vec![record(EMR_INTERSECTCLIPRECT, &[0, 0, 20, 30]), clipped()],
            Some(vec![shape("10 20 10 10")]),
        ),
        (
            "Rotated",
            vec![set_world(ROTATION), clipped()],
            Some(vec![shape("M -10 20 L 8 44 L -24 68 L -42 44 Z nonzero")]),
        ),
    ];

    for (desc, mut records, expected) in cases {
        records.push(record(EMR_ELLIPSE, &[0, 0, 100, 100]));
        let svg = draw(records);

        assert_eq!(clip_of(&svg, "<text "), expected, "{desc}: {svg}");

        // The rectangle does not limit what comes behind the text.
        let region = (desc == "Within the clipping region")
            .then(|| vec![shape("0 0 20 30")]);

        assert_eq!(clip_of(&svg, "<ellipse "), region, "{desc}: {svg}");
    }

    // Nothing would refer to a clip path for an empty string.
    let svg = draw(vec![
        set_world(ROTATION),
        text_in_rectangle(0, ETO_CLIPPED, RECTANGLE),
    ]);

    assert!(!svg.contains("clipPath"), "{svg}");
}

#[test]
fn a_path_takes_the_characters_without_their_rectangle() {
    let svg = draw(stroked_path(&[text_in_rectangle(
        2,
        ETO_OPAQUE | ETO_CLIPPED,
        [10, 20, 40, 60],
    )]));

    assert_eq!(texts(&svg), [("7", "9", "Hi")], "{svg}");
    assert!(!svg.contains("<rect "), "{svg}");
    assert!(!svg.contains("clip-path"), "{svg}");
}

#[test]
fn extreme_coordinates_are_clamped() {
    const PATCOPY: i32 = 0x00F0_0021;
    const MIN: i32 = i32::MIN;
    const MAX: i32 = i32::MAX;

    let bit_blt = |x: i32, cx: i32| {
        record(EMR_BITBLT, &[
            0, 0, 100, 100, x, x, cx, cx, PATCOPY, 0, 0, // up to ySrc
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ])
    };
    let lowest = "-2147483648";
    let highest = "2147483647";
    let cases = [
        ("Rectangle", record(EMR_RECTANGLE, &[MIN, MIN, MAX, MAX]), [
            lowest,
            lowest,
            "4294967295",
            "4294967295",
        ]),
        ("BitBlt past the maximum", bit_blt(MAX, MAX), [
            highest, highest, "0", "0",
        ]),
        ("BitBlt past the minimum", bit_blt(MIN, MIN), [
            lowest, lowest, "0", "0",
        ]),
    ];

    for (desc, shape, expected) in cases {
        assert_eq!(area(&draw(vec![shape])), expected, "{desc}");
    }

    // (clipping region, distance that it is moved by, expected region)
    for (region, distance, expected) in [
        ([10, 10, 20, 20], MAX, [highest, highest, "0", "0"]),
        ([-20, -20, -10, -10], MIN, [lowest, lowest, "0", "0"]),
    ] {
        let svg = draw(vec![
            record(EMR_INTERSECTCLIPRECT, &region),
            record(EMR_OFFSETCLIPRGN, &[distance, distance]),
            record(EMR_RECTANGLE, &[0, 0, 9, 9]),
        ]);
        let definitions = svg.split("</defs>").next().unwrap();

        assert_eq!(area(definitions), expected, "{svg}");
    }

    let svg = draw(vec![record(EMR_ELLIPSE, &[MIN, MIN, MAX, MAX])]);
    assert_eq!(attributes(&svg, "cx"), ["-0.5"], "{svg}");
    assert_eq!(attributes(&svg, "cy"), ["-0.5"], "{svg}");
    assert_eq!(attributes(&svg, "rx"), ["2147483647.5"], "{svg}");
    assert_eq!(attributes(&svg, "ry"), ["2147483647.5"], "{svg}");

    // The angles are subtracted in the advanced graphics mode, and negated in
    // the compatible one when the page is mirrored.
    for (graphics_mode, window_height) in [
        (GM_COMPATIBLE, 100),
        (GM_COMPATIBLE, -100),
        (GM_ADVANCED, 100),
        (GM_ADVANCED, -100),
    ] {
        for (height, escapement, orientation) in
            [(MIN, MIN, MAX), (MAX, MAX, MIN), (MIN, 0, MIN)]
        {
            let svg = draw(vec![
                record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
                record(EMR_SETWINDOWEXTEX, &[100, window_height]),
                create_font(height, escapement, orientation),
                record(EMR_SELECTOBJECT, &[1]),
                text_in_mode(graphics_mode, 1, 2),
            ]);

            assert_eq!(svg.matches("<text ").count(), 1, "{svg}");
        }
    }
}

#[test]
fn bounds_larger_than_i32_become_the_view_box() {
    // (width, height, offset of the field to minimize, viewBox)
    let cases = [
        (i32::MAX, 100, 8, "-2147483648 0 4294967295 100"),
        (100, i32::MAX, 12, "0 -2147483648 100 4294967295"),
    ];

    for (width, height, offset, view_box) in cases {
        let mut data = emf_binary(width, height, &[
            record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
            record(EMR_SETWINDOWEXTEX, &[100, 100]),
            record(EMR_RECTANGLE, &[1000, 1000, 2000, 2000]),
            record(EMR_EOF, &[0, 0]),
        ]);
        data[offset..offset + 4].copy_from_slice(&i32::MIN.to_le_bytes());

        let svg = convert_to_svg(data.as_slice()).expect("conversion failed");
        let svg = String::from_utf8(svg).expect("SVG output is not UTF-8");

        assert_eq!(attributes(&svg, "viewBox"), [view_box]);
        // The size of the bounds is not taken for a negative extent, which
        // would flip the axis.
        let [x, y, ..] = area(&svg);
        assert!(!x.starts_with('-') && !y.starts_with('-'), "{svg}");
    }
}

const RGN_AND: i32 = 1;
const RGN_OR: i32 = 2;
const RGN_XOR: i32 = 3;
const RGN_DIFF: i32 = 4;
const RGN_COPY: i32 = 5;

/// A clip path of a test document, without what does not affect the shape.
#[derive(Debug, Eq, PartialEq)]
struct ClipPath {
    /// The clip path that limits this one.
    within: Option<Box<ClipPath>>,
    /// The shapes, each with the clip path that limits it.
    shapes: Vec<(String, Option<Box<ClipPath>>)>,
}

/// Follows the reference in the first `clip-path` attribute of `markup`.
fn clip_path(svg: &str, markup: &str) -> Option<Box<ClipPath>> {
    let id = markup.split(r#"clip-path="url(#"#).nth(1)?.split(')').next()?;
    let definition = svg
        .split("<clipPath ")
        .skip(1)
        .find(|v| v.split('>').next().unwrap().contains(&format!("id=\"{id}")))
        .unwrap_or_else(|| panic!("{id} is not defined: {svg}"))
        .split("</clipPath>")
        .next()?;
    let (attributes_of_path, content) = definition.split_once('>')?;
    let shapes = content
        .split_inclusive('>')
        .filter(|tag| tag.starts_with('<') && !tag.starts_with("</"))
        .map(|tag| {
            let values = ["x", "y", "width", "height", "d", "clip-rule"]
                .into_iter()
                .chain(["transform"])
                .flat_map(|name| attributes(tag, name));
            let values = tag
                .starts_with("<text ")
                .then_some("text")
                .into_iter()
                .chain(values)
                .collect::<Vec<_>>();

            (values.join(" "), clip_path(svg, tag))
        })
        .collect();

    Some(Box::new(ClipPath {
        within: clip_path(svg, attributes_of_path),
        shapes,
    }))
}

fn shape(values: &str) -> (String, Option<Box<ClipPath>>) {
    (values.to_owned(), None)
}

/// A clip path of a single shape that nothing else limits.
// The tests compare it with an optional clip path.
#[allow(clippy::unnecessary_wraps)]
fn simple(values: &str) -> Option<Box<ClipPath>> {
    Some(Box::new(ClipPath { within: None, shapes: vec![shape(values)] }))
}

/// A path of a triangle that EMR_SELECTCLIPPATH then uses.
fn clip_to_triangle(mode: i32) -> Vec<Vec<u8>> {
    vec![
        record(EMR_BEGINPATH, &[]),
        points(EMR_POLYGON, &[(0, 0), (50, 0), (0, 50)]),
        record(EMR_ENDPATH, &[]),
        record(EMR_SELECTCLIPPATH, &[mode]),
    ]
}

/// Combines the clipping region with rectangles.
fn select_region(mode: i32, rects: &[[i32; 4]]) -> Vec<u8> {
    let count = i32::try_from(rects.len()).expect("too many rectangles");
    let mut params = vec![32 + 16 * count, mode];
    params.extend([32, 1, count, 16 * count, 0, 0, 100, 100]);
    params.extend(rects.iter().flatten());
    record(EMR_EXTSELECTCLIPRGN, &params)
}

#[test]
fn records_that_draw_a_region_do_not_stop_the_conversion() {
    const BOUNDS: [i32; 4] = [0, 0, 100, 100];
    const REGION: [i32; 12] = [32, 1, 1, 16, 0, 0, 100, 100, 10, 20, 40, 60];

    // (description, record type, fields between RgnDataSize and RgnData)
    let cases: [(&str, u32, &[i32]); 4] = [
        ("EMR_FILLRGN", EMR_FILLRGN, &[1]),
        ("EMR_FRAMERGN", EMR_FRAMERGN, &[1, 2, 2]),
        ("EMR_INVERTRGN", EMR_INVERTRGN, &[]),
        ("EMR_PAINTRGN", EMR_PAINTRGN, &[]),
    ];

    for (desc, record_type, fields) in cases {
        let params = [&BOUNDS[..], &[48], fields, &REGION].concat();
        let emf = emf_binary(100, 100, &[
            record(record_type, &params),
            record(EMR_RECTANGLE, &[10, 20, 40, 60]),
            record(EMR_EOF, &[0, 0, 20]),
        ]);
        let svg = convert_to_svg(emf.as_slice())
            .unwrap_or_else(|err| panic!("{desc}: {err}"));
        let svg = String::from_utf8(svg).expect("SVG should be UTF-8");

        assert!(svg.contains("<rect"), "{desc}: {svg}");
    }
}

/// Builds a record that draws a region. `fields` lie between RgnDataSize and
/// RgnData.
fn draw_region(
    record_type: u32,
    fields: &[i32],
    rects: &[[i32; 4]],
) -> Vec<u8> {
    let count = i32::try_from(rects.len()).expect("too many rectangles");
    let mut params = vec![0, 0, 100, 100, 32 + 16 * count];
    params.extend(fields);
    params.extend([32, 1, count, 16 * count, 0, 0, 100, 100]);
    params.extend(rects.iter().flatten());
    record(record_type, &params)
}

#[test]
fn regions_are_filled_with_a_brush() {
    const WHITE_BRUSH: i32 = i32::MIN;
    const BLACK_BRUSH: i32 = i32::MIN + 4;
    const RECT: [i32; 4] = [10, 20, 40, 60];

    let blue_brush = || record(EMR_CREATEBRUSHINDIRECT, &[1, 0, 0xFF_0000, 0]);
    let fill = |brush: i32, rects: &[[i32; 4]]| {
        draw_region(EMR_FILLRGN, &[brush], rects)
    };
    let paint = |rects: &[[i32; 4]]| draw_region(EMR_PAINTRGN, &[], rects);
    let outline = "M 10 20 L 40 20 L 40 60 L 10 60 Z";

    // (description, records, expected outline and fill)
    let cases = [
        (
            "EMR_FILLRGN with a stock brush",
            vec![fill(BLACK_BRUSH, &[RECT])],
            Some((outline, "#000000")),
        ),
        (
            "EMR_FILLRGN does not use the selected brush",
            vec![
                blue_brush(),
                record(EMR_SELECTOBJECT, &[WHITE_BRUSH]),
                fill(1, &[RECT]),
            ],
            Some((outline, "#0000FF")),
        ),
        (
            "EMR_PAINTRGN uses the selected brush",
            vec![blue_brush(), record(EMR_SELECTOBJECT, &[1]), paint(&[RECT])],
            Some((outline, "#0000FF")),
        ),
        (
            "Several rectangles are one shape",
            vec![paint(&[[0, 0, 10, 10], [0, 10, 20, 20]])],
            Some((
                "M 0 0 L 10 0 L 10 10 L 0 10 Z M 0 10 L 20 10 L 20 20 L 0 20 Z",
                "#FFFFFF",
            )),
        ),
        (
            "Logical coordinates",
            vec![
                set_world([2.0, 0.0, 0.0, 1.0, 5.0, 0.0]),
                paint(&[[0, 0, 10, 10]]),
            ],
            Some(("M 5 0 L 25 0 L 25 10 L 5 10 Z", "#FFFFFF")),
        ),
        (
            "A rotation",
            vec![set_world(ROTATION), paint(&[[0, 0, 50, 50]])],
            Some(("M 0 0 L 30 40 L -10 70 L -40 30 Z", "#FFFFFF")),
        ),
        ("No brush at the index", vec![fill(1, &[RECT])], None),
        (
            "A pen at the index",
            vec![record(EMR_CREATEPEN, &[1, 0, 1, 0, 0]), fill(1, &[RECT])],
            None,
        ),
        ("No rectangle", vec![paint(&[])], None),
        ("An empty rectangle", vec![paint(&[[10, 10, 10, 50]])], None),
        ("No region", vec![record(EMR_PAINTRGN, &[0, 0, 100, 100, 0])], None),
    ];

    for (desc, records, expected) in cases {
        let svg = draw(records);

        assert_eq!(
            attributes(&svg, "d"),
            expected.map(|(d, _)| d).into_iter().collect::<Vec<_>>(),
            "{desc}",
        );
        assert_eq!(
            attributes(&svg, "fill"),
            expected.map(|(_, fill)| fill).into_iter().collect::<Vec<_>>(),
            "{desc}",
        );
        assert_eq!(
            svg.matches("<path ").count(),
            usize::from(expected.is_some()),
            "{desc}: {svg}",
        );
    }
}

#[test]
fn a_region_is_framed_inside_of_its_edges() {
    const BLACK_BRUSH: i32 = i32::MIN + 4;
    const RECTS: [[i32; 4]; 2] = [[0, 0, 40, 20], [0, 20, 20, 40]];

    let frame = |width, height| {
        draw_region(EMR_FRAMERGN, &[BLACK_BRUSH, width, height], &RECTS)
    };
    // (description, records, expected moves of the copies of the region, and
    // of the rectangle in them, which has to end up where it covers the page)
    let cases = [
        (
            "Both sizes",
            vec![frame(2, 3)],
            &[
                "translate(2 0)",
                "translate(-4 0)",
                "translate(2 3)",
                "translate(0 -6)",
                "translate(0 3)",
            ][..],
        ),
        ("Negative sizes", vec![frame(-2, -3)], &[
            "translate(2 0)",
            "translate(-4 0)",
            "translate(2 3)",
            "translate(0 -6)",
            "translate(0 3)",
        ]),
        ("Higher than the page", vec![frame(2, 250)], &[
            "translate(2 0)",
            "translate(-4 0)",
            "translate(2 250)",
            "translate(0 -500)",
            "translate(0 250)",
        ]),
        ("Only a width", vec![frame(2, 0)], &[
            "translate(2 0)",
            "translate(-4 0)",
            "translate(2 0)",
            "translate(0 0)",
            "translate(0 0)",
        ]),
        ("No size", vec![frame(0, 0)], &[]),
        (
            "A scale",
            vec![set_world([2.0, 0.0, 0.0, 0.25, 7.0, 7.0]), frame(2, 2)],
            // The height would be half a unit.
            &[
                "translate(4 0)",
                "translate(-8 0)",
                "translate(4 1)",
                "translate(0 -2)",
                "translate(0 1)",
            ],
        ),
        (
            "A transform without an extent",
            vec![set_world([0.0; 6]), frame(2, 2)],
            &[],
        ),
        (
            "The y axis pointing up",
            vec![
                record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
                record(EMR_SETWINDOWEXTEX, &[100, -100]),
                record(EMR_SETVIEWPORTEXTEX, &[100, 100]),
                frame(2, 3),
            ],
            &[
                "translate(2 0)",
                "translate(-4 0)",
                "translate(2 -3)",
                "translate(0 6)",
                "translate(0 -3)",
            ],
        ),
        (
            "A quarter turn",
            vec![set_world([0.0, 1.0, -1.0, 0.0, 0.0, 0.0]), frame(2, 3)],
            &[
                "translate(0 2)",
                "translate(0 -4)",
                "translate(-3 2)",
                "translate(6 0)",
                "translate(-3 0)",
            ],
        ),
        (
            // The longer side of each distance becomes one unit.
            "An eighth of a turn",
            vec![set_world([0.5, 0.5, -0.5, 0.5, 0.0, 0.0]), frame(1, 1)],
            &[
                "translate(1 1)",
                "translate(-2 -2)",
                "translate(0 2)",
                "translate(2 -2)",
                "translate(-1 1)",
            ],
        ),
        (
            // The offset leaves the range of f32 in one direction only.
            "A transform out of range",
            vec![
                record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
                record(EMR_SETWINDOWEXTEX, &[1, 1]),
                record(EMR_SETVIEWPORTEXTEX, &[1000, 1000]),
                set_world([1.0, 0.0, 0.0, 1.0, 3e38, 0.0]),
                frame(3, 3),
            ],
            &[],
        ),
    ];

    for (desc, records, expected) in cases {
        let svg = draw(records);

        assert_eq!(attributes(&svg, "transform"), expected, "{desc}: {svg}");

        // The region itself is written only once.
        assert_eq!(
            attributes(&svg, "d").len(),
            usize::from(!expected.is_empty()),
            "{desc}: {svg}",
        );
    }

    let svg = draw(vec![frame(2, 3)]);
    let id = |name: &str| {
        let element = svg.split(&format!("<{name}")).nth(1).unwrap();
        format!("url(#{})", attributes(element, "id")[0])
    };
    let drawing = svg.split("</defs>").nth(1).unwrap();

    // The outline of the region. The mask has a rectangle that shows
    // everything and one that hides the inside, and the third is drawn.
    assert_eq!(svg.matches("<path ").count(), 1, "{svg}");
    assert_eq!(svg.matches("<rect ").count(), 3, "{svg}");

    assert_eq!(attributes(drawing, "clip-path"), [id("clipPath")], "{svg}");
    // The four copies in the mask are cut out by the region, too.
    assert_eq!(attributes(&svg, "clip-path"), vec![id("clipPath"); 5]);
    assert_eq!(attributes(&svg, "maskUnits"), ["userSpaceOnUse"], "{svg}");
    // The mask and each rectangle reach beyond the page of 100 x 100.
    for (name, value) in
        [("x", "-100"), ("y", "-100"), ("width", "300"), ("height", "300")]
    {
        assert_eq!(attributes(&svg, name), [value; 4], "{name}: {svg}");
    }
    assert_eq!(attributes(drawing, "mask"), [id("mask")], "{svg}");
    assert_eq!(attributes(drawing, "fill"), ["#000000"], "{svg}");
    // The region hides what is inside of its border.
    assert_eq!(attributes(&svg, "fill"), ["#FFFFFF", "#000000", "#000000"]);

    for (desc, brush, rects) in [
        ("No rectangle", BLACK_BRUSH, &[][..]),
        ("No brush at the index", 1, &RECTS),
    ] {
        let svg = draw(vec![draw_region(EMR_FRAMERGN, &[brush, 2, 3], rects)]);

        assert!(attributes(&svg, "fill").is_empty(), "{desc}: {svg}");
    }
}

#[test]
fn a_region_is_inverted_by_its_difference_to_white() {
    let invert = |rects: &[[i32; 4]]| draw_region(EMR_INVERTRGN, &[], rects);
    let svg = draw(vec![invert(&[[10, 20, 40, 60]])]);
    let outline = "M 10 20 L 40 20 L 40 60 L 10 60 Z";

    // The paper to invert, and the inversion.
    assert_eq!(attributes(&svg, "d"), [outline; 2], "{svg}");
    assert_eq!(svg.matches("<path ").count(), 2, "{svg}");
    assert_eq!(attributes(&svg, "fill"), ["#FFFFFF"; 2], "{svg}");
    assert_eq!(attributes(&svg, "style"), ["mix-blend-mode: difference;"]);

    assert!(attributes(&draw(vec![invert(&[])]), "d").is_empty());
}

#[test]
fn clipping_records_limit_what_is_drawn() {
    const TRIANGLE: &str = "M 0 0 L 50 0 L 0 50 Z evenodd";
    // Three times the view box, which is larger than what can show.
    const ALL: &str = "-100 -100 300 300";
    const ALL_OUTLINE: &str = "M -100 -100 L 200 -100 L 200 200 L -100 200 Z";

    let intersect = |rect: [i32; 4]| record(EMR_INTERSECTCLIPRECT, &rect);
    let nested = |within, shapes| Some(Box::new(ClipPath { within, shapes }));
    let turn = || set_world([0.0, 1.0, -1.0, 0.0, 100.0, 0.0]);

    // (description, records, expected)
    let cases = [
        ("No clipping", vec![], None),
        ("A rectangle", vec![intersect([10, 20, 40, 60])], {
            simple("10 20 30 40")
        }),
        (
            "Two rectangles",
            vec![intersect([10, 20, 40, 60]), intersect([20, 0, 90, 50])],
            simple("20 20 20 30"),
        ),
        (
            "Rectangles that have nothing in common",
            vec![intersect([10, 10, 20, 20]), intersect([50, 50, 60, 60])],
            simple("50 50 0 0"),
        ),
        (
            "A quarter turn",
            vec![turn(), intersect([10, 20, 40, 60])],
            simple("40 10 40 30"),
        ),
        (
            "A rotation",
            vec![set_world(ROTATION), intersect([0, 0, 50, 50])],
            simple("M 0 0 L 30 40 L -10 70 L -40 30 Z nonzero"),
        ),
        ("A path", clip_to_triangle(RGN_COPY), simple(TRIANGLE)),
        (
            "A path with the other fill mode",
            [
                vec![record(EMR_SETPOLYFILLMODE, &[2])],
                clip_to_triangle(RGN_COPY),
            ]
            .concat(),
            simple(&TRIANGLE.replace("evenodd", "nonzero")),
        ),
        (
            "A path of a polygon and text",
            {
                let mut records = clip_to_triangle(RGN_COPY);
                records.insert(1, text(1, 2));
                records
            },
            nested(None, vec![shape(TRIANGLE), shape("text 1 6 2")]),
        ),
        (
            "A path of text in addition to a rectangle",
            vec![
                intersect([10, 20, 40, 60]),
                record(EMR_BEGINPATH, &[]),
                text(1, 2),
                record(EMR_ENDPATH, &[]),
                record(EMR_SELECTCLIPPATH, &[RGN_OR]),
            ],
            nested(None, vec![
                (ALL.to_owned(), simple("10 20 30 40")),
                shape("text 1 6 2"),
            ]),
        ),
        // RGN_XOR is approximated by the union.
        (
            "Either a rectangle or a path of a polygon and text",
            {
                let mut records = clip_to_triangle(RGN_XOR);
                records.insert(1, text(1, 2));
                records.insert(0, intersect([10, 20, 40, 60]));
                records
            },
            nested(None, vec![
                (ALL.to_owned(), simple("10 20 30 40")),
                shape(TRIANGLE),
                shape("text 1 6 2"),
            ]),
        ),
        // A clip path cannot leave out the characters.
        (
            "Everything but a path of a polygon and text",
            {
                let mut records = clip_to_triangle(RGN_DIFF);
                records.insert(1, text(1, 2));
                records
            },
            simple(&format!("{ALL_OUTLINE} M 0 0 L 50 0 L 0 50 Z evenodd")),
        ),
        (
            "A path replaces a rectangle",
            [vec![intersect([10, 20, 40, 60])], clip_to_triangle(RGN_COPY)]
                .concat(),
            simple(TRIANGLE),
        ),
        (
            "A path within a rectangle",
            [vec![intersect([10, 20, 40, 60])], clip_to_triangle(RGN_AND)]
                .concat(),
            nested(simple("10 20 30 40"), vec![shape(TRIANGLE)]),
        ),
        (
            "A path in addition to a rectangle",
            [vec![intersect([10, 20, 40, 60])], clip_to_triangle(RGN_OR)]
                .concat(),
            nested(None, vec![
                (ALL.to_owned(), simple("10 20 30 40")),
                shape(TRIANGLE),
            ]),
        ),
        ("A path in addition to everything", clip_to_triangle(RGN_OR), None),
        (
            "Everything but a path",
            clip_to_triangle(RGN_XOR),
            simple(&format!("{ALL_OUTLINE} M 0 0 L 50 0 L 0 50 Z evenodd")),
        ),
        (
            "Everything but a rectangle",
            vec![record(EMR_EXCLUDECLIPRECT, &[10, 20, 40, 60])],
            simple(&format!(
                "{ALL_OUTLINE} M 10 20 L 40 20 L 40 60 L 10 60 Z evenodd"
            )),
        ),
        (
            "A region is not transformed",
            vec![turn(), select_region(RGN_COPY, &[[10, 20, 40, 60]])],
            simple("10 20 30 40"),
        ),
        (
            "A region of two rectangles",
            vec![select_region(RGN_COPY, &[[0, 0, 10, 10], [20, 0, 30, 10]])],
            simple(
                "M 0 0 L 10 0 L 10 10 L 0 10 Z M 20 0 L 30 0 L 30 10 L 20 10 \
                 Z nonzero",
            ),
        ),
        (
            "A region without a rectangle hides everything",
            vec![select_region(RGN_COPY, &[])],
            simple("0 0 0 0"),
        ),
        (
            "A rectangle without a region",
            vec![
                select_region(RGN_COPY, &[[0, 0, 50, 50]]),
                select_region(RGN_DIFF, &[[10, 10, 20, 20]]),
            ],
            nested(simple("0 0 50 50"), vec![shape(&format!(
                "{ALL_OUTLINE} M 10 10 L 20 10 L 20 20 L 10 20 Z evenodd"
            ))]),
        ),
        (
            "The default region",
            vec![
                intersect([10, 20, 40, 60]),
                record(EMR_EXTSELECTCLIPRGN, &[0, RGN_COPY]),
            ],
            None,
        ),
        (
            "A region that GDI cannot create",
            vec![
                intersect([10, 20, 40, 60]),
                with_param(select_region(RGN_COPY, &[[0, 0, 9, 9]]), 2, 31),
            ],
            None,
        ),
        (
            "A rectangle within a region that GDI cannot create",
            vec![
                intersect([10, 20, 40, 60]),
                with_param(select_region(RGN_AND, &[[0, 0, 9, 9]]), 2, 31),
            ],
            simple("10 20 30 40"),
        ),
        (
            "A moved rectangle",
            vec![
                intersect([10, 20, 40, 60]),
                set_world([2.0, 0.0, 0.0, 2.0, 50.0, 50.0]),
                record(EMR_OFFSETCLIPRGN, &[5, -5]),
            ],
            simple("20 10 30 40"),
        ),
        (
            "A moved path",
            [clip_to_triangle(RGN_COPY), vec![record(EMR_OFFSETCLIPRGN, &[
                5, -5,
            ])]]
            .concat(),
            nested(None, vec![(
                format!("{ALL} translate(5 -5)"),
                simple(TRIANGLE),
            )]),
        ),
        (
            "The metaregion survives the default region",
            vec![
                intersect([10, 20, 40, 60]),
                record(EMR_SETMETARGN, &[]),
                intersect([20, 0, 90, 50]),
                record(EMR_EXTSELECTCLIPRGN, &[0, RGN_COPY]),
            ],
            simple("10 20 30 40"),
        ),
        (
            "The metaregion limits the clipping region",
            [
                vec![intersect([10, 20, 40, 60]), record(EMR_SETMETARGN, &[])],
                clip_to_triangle(RGN_COPY),
            ]
            .concat(),
            nested(simple(TRIANGLE), vec![shape("10 20 30 40")]),
        ),
        (
            "Two paths",
            [
                clip_to_triangle(RGN_COPY),
                vec![record(EMR_SETMETARGN, &[])],
                clip_to_triangle(RGN_COPY),
            ]
            .concat(),
            nested(simple(TRIANGLE), vec![(ALL.to_owned(), simple(TRIANGLE))]),
        ),
        (
            "A restored context",
            vec![
                record(EMR_SAVEDC, &[]),
                intersect([10, 20, 40, 60]),
                record(EMR_RESTOREDC, &[-1]),
            ],
            None,
        ),
        (
            "A path without figures",
            vec![
                record(EMR_BEGINPATH, &[]),
                record(EMR_ENDPATH, &[]),
                record(EMR_SELECTCLIPPATH, &[RGN_AND]),
            ],
            None,
        ),
    ];

    for (desc, mut records, expected) in cases {
        records.push(record(EMR_RECTANGLE, &[0, 0, 100, 100]));
        let svg = draw(records);
        let elements = svg.split("</defs>").last().unwrap();

        assert_eq!(clip_path(&svg, elements), expected, "{desc}: {svg}");
    }
}

#[test]
fn a_clip_is_only_replaced_by_a_path() {
    let begin = || record(EMR_BEGINPATH, &[]);
    let end = || record(EMR_ENDPATH, &[]);
    let select = |mode: i32| record(EMR_SELECTCLIPPATH, &[mode]);
    let stroke = || record(EMR_STROKEPATH, &[0, 0, 100, 100]);

    let rectangle = || simple("10 20 30 40");
    let characters = || simple("text 1 6 2");

    // (description, records behind the one that clips, the clip that is left)
    let cases = [
        ("No path", vec![select(RGN_COPY)], rectangle()),
        ("An empty path", vec![begin(), end(), select(RGN_COPY)], rectangle()),
        // A position alone adds no points to the path of GDI.
        (
            "A path without lines and curves",
            vec![
                begin(),
                record(EMR_MOVETOEX, &[9, 9]),
                end(),
                select(RGN_COPY),
            ],
            rectangle(),
        ),
        (
            "A path of a line with a single point",
            vec![
                begin(),
                points(EMR_POLYLINE, &[(5, 5)]),
                end(),
                select(RGN_COPY),
            ],
            rectangle(),
        ),
        (
            "A path of a typed point that is a position",
            vec![
                begin(),
                record(EMR_POLYDRAW, &[0, 0, 9, 9, 1, 5, 5, 6]),
                end(),
                select(RGN_COPY),
            ],
            rectangle(),
        ),
        (
            "A path of text behind a position",
            vec![
                begin(),
                record(EMR_MOVETOEX, &[9, 9]),
                text(1, 2),
                end(),
                select(RGN_COPY),
            ],
            characters(),
        ),
        (
            "A path that has been used",
            vec![
                begin(),
                record(EMR_LINETO, &[9, 9]),
                end(),
                stroke(),
                select(RGN_COPY),
            ],
            rectangle(),
        ),
        (
            "A path of text",
            vec![begin(), text(1, 2), end(), select(RGN_COPY)],
            characters(),
        ),
        // Spaces have no outline.
        (
            "A path of spaces",
            vec![begin(), blank_text(), end(), select(RGN_COPY)],
            rectangle(),
        ),
        (
            "A path of text within the clip",
            vec![begin(), text(1, 2), end(), select(RGN_AND)],
            Some(Box::new(ClipPath {
                within: rectangle(),
                shapes: vec![shape("text 1 6 2")],
            })),
        ),
        (
            "A path of text without characters",
            vec![
                begin(),
                with_param(text(1, 2), 9, 0),
                end(),
                select(RGN_COPY),
            ],
            rectangle(),
        ),
        (
            "Text without a path",
            vec![text(1, 2), select(RGN_COPY)],
            rectangle(),
        ),
        (
            "Text ahead of the path",
            vec![text(1, 2), begin(), end(), select(RGN_COPY)],
            rectangle(),
        ),
        (
            "A path of text that has been used",
            vec![begin(), text(1, 2), end(), stroke(), select(RGN_COPY)],
            rectangle(),
        ),
        (
            "A path of text that is aborted",
            vec![
                begin(),
                text(1, 2),
                record(EMR_ABORTPATH, &[]),
                select(RGN_COPY),
            ],
            rectangle(),
        ),
        (
            "A path of text that is discarded",
            vec![begin(), text(1, 2), begin(), end(), select(RGN_COPY)],
            rectangle(),
        ),
        (
            "A path of text that is restored",
            vec![
                begin(),
                text(1, 2),
                end(),
                record(EMR_SAVEDC, &[]),
                stroke(),
                record(EMR_RESTOREDC, &[-1]),
                select(RGN_COPY),
            ],
            characters(),
        ),
    ];

    for (desc, mut records, expected) in cases {
        records.insert(0, record(EMR_INTERSECTCLIPRECT, &[10, 20, 40, 60]));
        records.push(record(EMR_ELLIPSE, &[0, 0, 100, 100]));
        let svg = draw(records);
        // A clipped element is the last one in a group.
        let group = svg
            .strip_suffix("</ellipse></g></svg>")
            .and_then(|svg| svg.split("<g clip-path").last())
            .unwrap_or_else(|| panic!("{desc}: {svg}"));

        assert_eq!(
            clip_path(&svg, &format!(" clip-path{group}")),
            expected,
            "{desc}: {svg}",
        );
    }
}

#[test]
fn a_clip_that_grows_by_unknown_outlines_is_removed() {
    const ETO_NO_RECT: i32 = 0x0100;

    let line = || record(EMR_LINETO, &[9, 9]);
    let small = || {
        let options = ETO_NO_RECT | ETO_GLYPH_INDEX;

        record(EMR_SMALLTEXTOUT, &[1, 2, 1, options, GM_COMPATIBLE, 0, 0, 20])
    };

    // (description, records of the path, mode, whether the clip stays)
    let cases = [
        ("Codes of letters", vec![glyphs(0x0069_0048)], RGN_COPY, false),
        (
            "Codes of control characters",
            vec![glyphs(0x0015_0014)],
            RGN_COPY,
            false,
        ),
        ("Codes of spaces", vec![glyphs(0x0020_0020)], RGN_COPY, false),
        ("EMR_SMALLTEXTOUT", vec![small()], RGN_COPY, false),
        ("Ahead of a line", vec![glyphs(0x0015_0014), line()], RGN_COPY, false),
        ("Behind a line", vec![line(), glyphs(0x0015_0014)], RGN_COPY, false),
        ("RGN_OR", vec![glyphs(0x0015_0014)], RGN_OR, false),
        ("RGN_XOR", vec![glyphs(0x0015_0014)], RGN_XOR, false),
        ("RGN_AND", vec![glyphs(0x0015_0014)], RGN_AND, true),
        ("RGN_DIFF", vec![glyphs(0x0015_0014)], RGN_DIFF, true),
    ];

    for (desc, path, mode, stays) in cases {
        let mut records = vec![
            record(EMR_INTERSECTCLIPRECT, &[10, 20, 40, 60]),
            record(EMR_BEGINPATH, &[]),
        ];
        records.extend(path);
        records.push(record(EMR_ENDPATH, &[]));
        records.push(record(EMR_SELECTCLIPPATH, &[mode]));
        records.push(record(EMR_ELLIPSE, &[0, 0, 100, 100]));
        let svg = draw(records);

        assert_eq!(svg.contains("<g clip-path"), stays, "{desc}: {svg}");

        if stays {
            let group = svg.split("<g clip-path").last().unwrap();

            assert_eq!(
                clip_path(&svg, &format!(" clip-path{group}")),
                simple("10 20 30 40"),
                "{desc}: {svg}",
            );
        }
    }
}

#[test]
fn a_path_that_is_not_finished_keeps_the_clip() {
    let svg = draw(vec![
        record(EMR_INTERSECTCLIPRECT, &[10, 20, 40, 60]),
        record(EMR_BEGINPATH, &[]),
        glyphs(0x0015_0014),
        record(EMR_SELECTCLIPPATH, &[RGN_COPY]),
        record(EMR_ABORTPATH, &[]),
        record(EMR_ELLIPSE, &[0, 0, 100, 100]),
    ]);
    let (_, drawing) = svg.split_once("</defs>").unwrap();

    assert_eq!(clip_path(&svg, drawing), simple("10 20 30 40"), "{svg}");
}

#[test]
fn the_font_decides_which_characters_have_no_outline() {
    const ANSI_CHARSET: i32 = 0;
    const SYMBOL_CHARSET: i32 = 2;

    // (character set of the font, both characters, whether one of them has
    // an outline)
    let cases = [
        (ANSI_CHARSET, [0x0014, 0x0014], false),
        (ANSI_CHARSET, [0x0020, 0x0020], false),
        (ANSI_CHARSET, [0x0021, 0x0021], true),
        (ANSI_CHARSET, [0x00A0, 0x00A0], false),
        (ANSI_CHARSET, [0x3000, 0x3000], false),
        (ANSI_CHARSET, [0x0020, 0x0069], true),
        (ANSI_CHARSET, [0x0069, 0x0020], true),
        (SYMBOL_CHARSET, [0x0015, 0x0015], false),
        (SYMBOL_CHARSET, [0x0020, 0x0020], false),
        (SYMBOL_CHARSET, [0x0021, 0x0021], true),
        (SYMBOL_CHARSET, [0x0081, 0x0081], true),
        (SYMBOL_CHARSET, [0x00A0, 0x00A0], true),
        (SYMBOL_CHARSET, [0xEFFF, 0xEFFF], true),
        (SYMBOL_CHARSET, [0xF000, 0xF000], false),
        (SYMBOL_CHARSET, [0xF020, 0xF020], false),
        (SYMBOL_CHARSET, [0xF021, 0xF021], true),
        (SYMBOL_CHARSET, [0xF0A0, 0xF0A0], true),
    ];

    for (charset, [first, second], has_outline) in cases {
        let mut font = vec![1, 10, 0, 0, 0, 400, charset << 24, 0];
        font.push(i32::from(b'A'));
        font.resize(81, 0);
        let svg = draw(vec![
            record(EMR_EXTCREATEFONTINDIRECTW, &font),
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_INTERSECTCLIPRECT, &[10, 20, 40, 60]),
            record(EMR_BEGINPATH, &[]),
            with_param(text(1, 2), 13, second << 16 | first),
            record(EMR_ENDPATH, &[]),
            record(EMR_SELECTCLIPPATH, &[RGN_COPY]),
            record(EMR_ELLIPSE, &[0, 0, 100, 100]),
        ]);
        let group = svg.split("<g clip-path").last().unwrap();
        let expected = if has_outline { "text 1 6 2" } else { "10 20 30 40" };

        assert_eq!(
            clip_path(&svg, &format!(" clip-path{group}")),
            simple(expected),
            "{charset}, {first:#06X}, {second:#06X}: {svg}",
        );
    }
}

#[test]
fn a_clipping_path_is_not_drawn() {
    let mut records = clip_to_triangle(RGN_COPY);
    records.push(record(EMR_STROKEPATH, &[0, 0, 100, 100]));
    records.push(record(EMR_LINETO, &[10, 10]));
    let svg = draw(records);

    // Only the line, which is not part of a path any more.
    assert_eq!(
        svg.split("</defs>").last().unwrap().matches("<path").count(),
        1
    );
    assert!(svg.contains(r#"d="M 0 0 L 10 10""#), "{svg}");
}

/// A 4 x 3 DIB with 32 bits per pixel. The rows of a negative `height` run
/// from the top to the bottom.
fn dib_of_4_by_3(height: i32) -> Vec<i32> {
    let mut dib = vec![40, 4, height, 1 | (32 << 16), 0, 0, 0, 0, 0, 0];
    dib.extend([0x0080_0000; 12]);
    dib
}

/// Stretches the part (x, y, width, height) of a DIB over 40 x 30 at (5, 6).
fn stretch_part(source: [i32; 4], height: i32) -> Vec<u8> {
    stretch_with(SRCCOPY, source, height)
}

/// Combines the part (x, y, width, height) of a DIB, stretched over 40 x 30
/// at (5, 6), with the drawing.
fn stretch_with(operation: i32, source: [i32; 4], height: i32) -> Vec<u8> {
    let mut params = vec![0, 0, 100, 100, 5, 6];
    params.extend(source);
    params.extend([80, 40, 120, 48, 0, operation, 40, 30]);
    params.extend(dib_of_4_by_3(height));
    record(EMR_STRETCHDIBITS, &params)
}

#[test]
fn a_transform_that_is_not_finite_leaves_the_numbers_of_the_svg_valid() {
    const NAN: f32 = f32::NAN;
    const INFINITY: f32 = f32::INFINITY;

    let shapes = [
        ("EMR_RECTANGLE", record(EMR_RECTANGLE, &[10, 20, 50, 60])),
        ("EMR_ELLIPSE", record(EMR_ELLIPSE, &[10, 20, 50, 60])),
        ("EMR_ROUNDRECT", record(EMR_ROUNDRECT, &[10, 20, 50, 60, 4, 4])),
        ("EMR_ARC", arc(EMR_ARC, [50, 0], [0, 50])),
        ("EMR_EXTTEXTOUTW", text_in_mode(GM_ADVANCED, 1, 2)),
        ("EMR_STRETCHDIBITS", stretch_part([0, 0, 4, 3], 3)),
    ];

    for world in [
        [NAN; 6],
        [1.0, 0.0, 0.0, 1.0, NAN, 0.0],
        [NAN, 0.0, 0.0, 1.0, 0.0, 0.0],
        [INFINITY, 0.0, 0.0, 1.0, 0.0, 0.0],
        [1.0, 0.5, -0.5, 1.0, 0.0, -INFINITY],
        // The product with the coordinates is too large.
        [f32::MAX, f32::MAX, -f32::MAX, f32::MAX, f32::MAX, 0.0],
    ] {
        for (desc, shape) in &shapes {
            let svg = draw(vec![set_world(world), shape.clone()]);
            // The data of a bitmap can contain the same letters.
            let numbers: String = svg
                .split("base64,")
                .map(|v| &v[v.find('"').unwrap_or(0)..])
                .collect();

            for invalid in ["NaN", "inf"] {
                assert!(!numbers.contains(invalid), "{desc}, {world:?}: {svg}",);
            }
        }
    }
}

/// Blends the part (x, y, width, height) of a DIB, whose coordinates are
/// scaled by `scale`, over 40 x 30 at (5, 6).
fn blend_part(source: [i32; 4], scale: f32, blend_function: i32) -> Vec<u8> {
    blend_transformed(
        source,
        [scale, 0.0, 0.0, scale, 0.0, 0.0],
        blend_function,
    )
}

/// Like [`blend_part`], but with any transform of the coordinates.
fn blend_transformed(
    source: [i32; 4],
    x_form_src: [f32; 6],
    blend_function: i32,
) -> Vec<u8> {
    let [x, y, cx, cy] = source;
    let mut params = vec![0, 0, 100, 100, 5, 6, 40, 30, blend_function, x, y];
    params.extend(transform(x_form_src));
    params.extend([0, 0, 108, 40, 148, 48, cx, cy]);
    params.extend(dib_of_4_by_3(3));
    record(EMR_ALPHABLEND, &params)
}

#[test]
fn a_part_of_a_dib_is_cut_out() {
    const OPAQUE: i32 = 0x00FF_0000;

    // (description, record, viewBox of the part)
    let cases = [
        ("Whole", stretch_part([0, 0, 4, 3], 3), None),
        ("Without a size", stretch_part([1, 1, 0, 0], 3), None),
        // The rows count from the bottom, however they are stored.
        ("Bottom up", stretch_part([1, 0, 2, 1], 3), Some("1 2 2 1")),
        ("Top down", stretch_part([1, 0, 2, 1], -3), Some("1 2 2 1")),
        ("Mirrored", stretch_part([2, 2, -2, -1], -3), Some("1 2 2 1")),
        ("Whole, blended", blend_part([0, 0, 4, 3], 1.0, OPAQUE), None),
        ("Blended", blend_part([1, 0, 2, 1], 1.0, OPAQUE), Some("1 0 2 1")),
        (
            "One pixel, blended",
            blend_part([1, 0, 1, 1], 1.0, OPAQUE),
            Some("1 0 1 1"),
        ),
        (
            "Blended, with a transform of the source",
            blend_part([2, 0, 4, 2], 0.5, OPAQUE),
            Some("1 0 2 1"),
        ),
        (
            "Blended, without a usable transform of the source",
            blend_part([1, 0, 2, 1], 0.0, OPAQUE),
            Some("1 0 2 1"),
        ),
    ];

    for (desc, image, expected) in cases {
        let svg = draw(vec![image]);
        let view_boxes = attributes(&svg, "viewBox");

        assert_eq!(view_boxes.get(1).copied(), expected, "{desc}: {svg}");

        if expected.is_some() {
            assert!(svg.contains(r#"<svg height="30""#), "{desc}: {svg}");
            assert!(svg.contains(r#"width="40""#), "{desc}: {svg}");
            // The image inside keeps the size of the DIB.
            assert!(svg.contains(r#"<image height="3""#), "{desc}: {svg}");
            // Both of them fill their area.
            assert_eq!(
                attributes(&svg, "preserveAspectRatio"),
                ["none"; 2],
                "{desc}: {svg}",
            );
        }
    }
}

/// Builds each type of record that transfers a bitmap of 4 x 3 pixels, whose
/// header with the colors is `bmi`. The record leaves out an empty one. The
/// pixels take up 48 bytes, of which the record claims `cb_bits`.
fn transfers(
    usage: i32,
    bmi: &[i32],
    cb_bits: i32,
) -> Vec<(RecordType, Vec<u8>)> {
    // The offsets and sizes of the header and the pixels.
    let location = |start: i32| {
        if bmi.is_empty() {
            return [0; 4];
        }

        let size = i32::try_from(bmi.len() * 4).expect("too long");
        [start, size, start + size, cb_bits]
    };
    let build = |record_type: RecordType, parts: &[&[i32]]| {
        let mut params = parts.concat();
        params.extend(bmi);
        params.extend([0x0080_0000; 12]);
        (record_type, record(record_type as u32, &params))
    };
    // Bounds and the destination, then the part of the bitmap.
    let to = [0, 0, 9, 9, 5, 6, 40, 30];
    let from = [0, 0, 4, 3];
    // XformSrc, BkColorSrc and UsageSrc
    let mut state = transform([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    state.extend([0, usage]);
    // xMask, yMask and UsageMask of a mask that is left out.
    let mask = [0, 0, usage, 0, 0, 0, 0];

    vec![
        build(RecordType::EMR_ALPHABLEND, &[
            &to,
            &[0x00FF_0000, 0, 0],
            &state,
            &location(108),
            &from[2..],
        ]),
        build(RecordType::EMR_BITBLT, &[
            &to,
            &[SRCCOPY, 0, 0],
            &state,
            &location(100),
        ]),
        build(RecordType::EMR_MASKBLT, &[
            &to,
            &[SRCCOPY, 0, 0],
            &state,
            &location(128),
            &mask,
        ]),
        build(RecordType::EMR_PLGBLT, &[
            &[0, 0, 9, 9, 0, 0, 9, 0, 0, 9],
            &from,
            &state,
            &location(140),
            &mask,
        ]),
        build(RecordType::EMR_SETDIBITSTODEVICE, &[
            &to[..6],
            &from,
            &location(76),
            &[usage, 0, 3],
        ]),
        build(RecordType::EMR_STRETCHBLT, &[
            &to,
            &[SRCCOPY, 0, 0],
            &state,
            &location(108),
            &from[2..],
        ]),
        build(RecordType::EMR_STRETCHDIBITS, &[
            &to[..6],
            &from,
            &location(80),
            &[usage, SRCCOPY, 40, 30],
        ]),
        build(RecordType::EMR_TRANSPARENTBLT, &[
            &to,
            &[0x00FF_FFFF, 0, 0],
            &state,
            &location(108),
            &from[2..],
        ]),
    ]
}

/// GDI draws nothing for them, but continues with the next record.
#[test]
fn transfers_without_a_usable_bitmap_are_skipped() {
    let bmi = [40, 4, 3, 1 | (32 << 16), 0, 0, 0, 0, 0, 0];

    // (description, UsageSrc, header, bytes of pixels, whether the bitmap can
    // be used)
    let cases = [
        ("Usable", 0, &bmi[..], 48, true),
        ("Left out", 0, &[], 48, false),
        ("Without its pixels", 0, &bmi, 0, false),
        ("Unknown usage of the colors", 5, &bmi, 48, false),
        // No header has this size.
        ("Unknown header", 0, &[7], 48, false),
        ("Cut off header", 0, &bmi[..4], 48, false),
        // The header claims color masks that the record does not hold.
        (
            "Cut off colors",
            0,
            &[40, 4, 3, 1 | (32 << 16), 3, 0, 0, 0, 0, 0],
            48,
            false,
        ),
    ];

    for (desc, usage, bmi, cb_bits, is_usable) in cases {
        for (record_type, transfer) in transfers(usage, bmi, cb_bits) {
            // They are not implemented.
            let is_drawn = is_usable
                && !matches!(
                    record_type,
                    RecordType::EMR_MASKBLT | RecordType::EMR_PLGBLT,
                );
            let svg =
                draw(vec![transfer, record(EMR_RECTANGLE, &[1, 2, 3, 4])]);

            assert_eq!(
                svg.contains("<image"),
                is_drawn,
                "{desc}, {record_type:?}: {svg}",
            );
            assert!(svg.contains("<rect"), "{desc}, {record_type:?}: {svg}");
        }
    }
}

/// Unlike the other transfers, the one that blends fails in GDI when its
/// source does not lie within the bitmap.
#[test]
fn blended_parts_beyond_the_bitmap_are_skipped() {
    const OPAQUE: i32 = 0x00FF_0000;

    // (part of the bitmap of 4 x 3, scale of its coordinates, whether it is
    // drawn)
    let cases = [
        ([0, 0, 4, 3], 1.0, true),
        ([3, 2, 1, 1], 1.0, true),
        ([-1, 0, 2, 1], 1.0, false),
        ([0, -1, 2, 1], 1.0, false),
        ([3, 0, 2, 1], 1.0, false),
        ([0, 2, 1, 2], 1.0, false),
        ([i32::MAX, 0, i32::MAX, 1], 1.0, false),
        ([0, 0, 8, 6], 0.5, true),
        ([0, 0, 10, 6], 0.5, false),
        // A transform that mirrors the source.
        ([-3, -1, 2, 1], -1.0, false),
        // Less than a pixel.
        ([0, 0, 1, 3], 0.25, false),
        ([0, 0, 4, 1], 0.25, false),
    ];

    for (part, scale, is_drawn) in cases {
        let svg = draw(vec![
            blend_part(part, scale, OPAQUE),
            record(EMR_RECTANGLE, &[1, 2, 3, 4]),
        ]);

        assert_eq!(svg.contains("<image"), is_drawn, "{part:?}: {svg}");
        assert!(svg.contains("<rect"), "{part:?}: {svg}");
    }
}

/// GDI transforms two corners of the source and blends the area between them,
/// which is not turned itself.
#[test]
fn a_transform_that_turns_a_blended_source_moves_its_corners() {
    // (description, transform, part of the bitmap of 4 x 3, viewBox of the
    // part that is drawn)
    let cases = [
        (
            "Swaps the axes",
            [0.0, 1.0, 1.0, 0.0, 1.0, 0.0],
            [1, 0, 2, 1],
            Some("1 1 1 2"),
        ),
        (
            "Shears along y",
            [0.5, 0.25, 0.0, 0.5, 0.0, 0.0],
            [0, 0, 4, 2],
            Some("0 0 2 2"),
        ),
        (
            "Shears along x",
            [0.5, 0.0, 0.5, 0.5, 0.0, 0.0],
            [0, 0, 4, 2],
            Some("0 0 3 1"),
        ),
        (
            "Turns by 90 degrees, which mirrors the area",
            [0.0, 1.0, -1.0, 0.0, 0.0, 0.0],
            [2, 0, 2, 1],
            None,
        ),
        (
            "Mirrors and shears",
            [-1.0, 0.1, 0.0, -1.0, 4.0, 3.0],
            [1, 0, 2, 1],
            None,
        ),
        // GDI does not accept them.
        (
            "Has no inverse",
            [1.0, 1.0, 1.0, 1.0, 0.0, 0.0],
            [1, 0, 2, 1],
            Some("1 0 2 1"),
        ),
        (
            "Has no inverse, and its determinant is not a number",
            [1e20, 1e20, 1e20, 1e20, 0.0, 0.0],
            [1, 0, 2, 1],
            Some("1 0 2 1"),
        ),
    ];

    for (desc, x_form_src, part, expected) in cases {
        let svg = draw(vec![blend_transformed(part, x_form_src, 0x00FF_0000)]);

        assert_eq!(
            attributes(&svg, "viewBox").get(1).copied(),
            expected,
            "{desc}: {svg}",
        );
        assert_eq!(svg.contains("<image"), expected.is_some(), "{desc}: {svg}",);
    }
}

/// GDI fails to draw them, but continues with the next record.
#[test]
fn blended_bitmaps_without_a_positive_size_are_skipped() {
    // The indices of cxDest, cyDest, cxSrc and cySrc in the record.
    for field in [8, 9, 25, 26] {
        for size in [0_i32, -1, i32::MIN] {
            let mut blend = blend_part([0, 0, 4, 3], 1.0, 0x00FF_0000);
            blend[4 * field..][..4].copy_from_slice(&size.to_le_bytes());
            let svg = draw(vec![blend, record(EMR_RECTANGLE, &[1, 2, 3, 4])]);

            assert!(!svg.contains("<image"), "{field}, {size}: {svg}");
            assert!(svg.contains("<rect"), "{field}, {size}: {svg}");
        }
    }

    // The transform makes up for the negative size, so that the source lies
    // within the bitmap and is not mirrored.
    for (x_form_src, part) in [
        ([-1.0, 0.0, 0.0, 1.0, 0.0, 0.0], [-1, 0, -2, 1]),
        ([1.0, 0.0, 0.0, -1.0, 0.0, 0.0], [1, 0, 2, -1]),
    ] {
        let svg = draw(vec![
            blend_transformed(part, x_form_src, 0x00FF_0000),
            record(EMR_RECTANGLE, &[1, 2, 3, 4]),
        ]);

        assert!(!svg.contains("<image"), "{part:?}: {svg}");
        assert!(svg.contains("<rect"), "{part:?}: {svg}");
    }
}

#[test]
fn a_part_of_a_dib_follows_a_rotation() {
    let svg = draw(vec![
        set_world([0.0, 1.0, -1.0, 0.0, 0.0, 0.0]),
        stretch_part([1, 0, 2, 1], 3),
    ]);

    // A nested svg element has no transform attribute in SVG 1.1.
    assert!(
        svg.contains(
            r#"<g id="elem2" transform="matrix(0 1 -1 0 -6 5)"><svg height="30""#
        ),
        "{svg}",
    );
}

#[test]
fn bitmaps_are_blended_with_what_is_below() {
    let href = |blend_function: i32| {
        let svg = draw(vec![blend_part([0, 0, 4, 3], 1.0, blend_function)]);

        (
            attributes(&svg, "href")[0].to_owned(),
            attributes(&svg, "opacity").first().map(|v| (*v).to_owned()),
        )
    };
    let (opaque, opacity) = href(0x00FF_0000);
    assert_eq!(opacity, None);

    assert_eq!(href(0x0080_0000), (opaque.clone(), Some("0.502".to_owned())));
    assert_eq!(href(0), (opaque.clone(), Some("0.000".to_owned())));

    let (with_alpha, opacity) = href(0x01FF_0000);
    assert_eq!(opacity, None);
    // Browsers need the header with the alpha mask to respect the channel.
    assert_ne!(with_alpha, opaque);
}

/// Creates a pattern brush at index 1 from an 8 x 8 DIB of two colors.
fn create_pattern(record_type: u32, usage: i32, colors: &[i32]) -> Vec<u8> {
    let table = i32::try_from(colors.len() * 4).expect("too many colors");
    let mut params = vec![1, usage, 32, 40 + table, 72 + table, 32];
    params.extend([40, 8, 8, 1 | (1 << 16), 0, 32, 0, 0, 0, 0]);
    params.extend(colors);
    params.extend([0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55]);
    record(record_type, &params)
}

#[test]
fn a_pattern_brush_repeats_its_bitmap() {
    let create =
        || create_pattern(EMR_CREATEDIBPATTERNBRUSHPT, 0, &[0x00FF_0000, 0xFF]);
    let rectangle = || record(EMR_RECTANGLE, &[10, 10, 50, 50]);
    let svg = draw(vec![
        create(),
        record(EMR_SELECTOBJECT, &[1]),
        rectangle(),
        rectangle(),
    ]);

    // The bitmap is in the document once, however often it is used.
    assert_eq!(svg.matches("<image").count(), 1, "{svg}");
    assert!(
        svg.contains(r#"height="8" id="shared-"#)
            && svg.contains(r#"patternUnits="userSpaceOnUse" width="8""#),
        "{svg}",
    );
    let id = attributes(&svg, "id")[0];
    let fill = format!("url(#{id})");
    assert_eq!(attributes(&svg, "fill"), [&fill, &fill], "{svg}");

    let svg = draw(vec![
        create(),
        record(EMR_SELECTOBJECT, &[1]),
        rectangle(),
        record(EMR_SETBRUSHORGEX, &[3, 5]),
        rectangle(),
    ]);

    assert_eq!(svg.matches("<image").count(), 1, "{svg}");
    let id = attributes(&svg, "id")[0];
    assert!(svg.contains(&format!(r##"<pattern href="#{id}" id="##)), "{svg}",);
    assert!(svg.contains(r#"x="3" y="5"></pattern>"#), "{svg}");
}

#[test]
fn a_brush_replaces_a_selected_pattern() {
    const WHITE_BRUSH: i32 = i32::MIN;

    let create = create_pattern(EMR_CREATEDIBPATTERNBRUSHPT, 0, &[0, 0xFF]);
    let rectangle = || record(EMR_RECTANGLE, &[10, 10, 50, 50]);
    let svg = draw(vec![
        create,
        record(EMR_SAVEDC, &[]),
        record(EMR_SELECTOBJECT, &[1]),
        record(EMR_SELECTOBJECT, &[WHITE_BRUSH]),
        rectangle(),
        record(EMR_SELECTOBJECT, &[1]),
        rectangle(),
        record(EMR_RESTOREDC, &[-1]),
        rectangle(),
    ]);
    let fills = attributes(&svg, "fill");

    assert_eq!(fills.len(), 3, "{svg}");
    assert_eq!(fills[0], "#FFFFFF", "{svg}");
    assert!(fills[1].starts_with("url(#"), "{svg}");
    assert_eq!(fills[2], "#FFFFFF", "{svg}");
}

/// Overwrites the parameter `index` of `record`.
fn with_param(mut record: Vec<u8>, index: usize, value: i32) -> Vec<u8> {
    record[8 + 4 * index..][..4].copy_from_slice(&value.to_le_bytes());
    record
}

#[test]
fn a_brush_without_a_usable_bitmap_is_not_created() {
    const GRAY_BRUSH: i32 = i32::MIN + 2;

    for record_type in [EMR_CREATEDIBPATTERNBRUSHPT, EMR_CREATEMONOBRUSH] {
        let create = || create_pattern(record_type, 0, &[0x00FF_0000, 0xFF]);

        // (description, record that creates the brush, whether it is usable)
        let cases = [
            ("Usable", create(), true),
            ("Unknown Usage", with_param(create(), 1, 3), false),
            // No header has this size.
            ("Unknown header", with_param(create(), 6, 7), false),
            // The header would be longer than the record.
            ("Cut off header", with_param(create(), 6, 124), false),
            ("Unknown BitCount", with_param(create(), 9, 1 | (3 << 16)), false),
        ];

        for (desc, create, is_usable) in cases {
            let svg = draw(vec![
                record(EMR_SELECTOBJECT, &[GRAY_BRUSH]),
                create,
                record(EMR_SELECTOBJECT, &[1]),
                record(EMR_RECTANGLE, &[10, 10, 50, 50]),
            ]);
            let fill = attributes(&svg, "fill");

            // The brush that was selected before stays.
            assert_eq!(
                fill.last().is_some_and(|v| *v == "#808080"),
                !is_usable,
                "{record_type:#X}, {desc}: {svg}",
            );
        }
    }
}

#[test]
fn a_record_that_leaves_no_object_empties_its_index() {
    const EMR_CREATEPALETTE: u32 = 0x0000_0031;
    const EMR_CREATECOLORSPACE: u32 = 0x0000_0063;
    const EMR_CREATECOLORSPACEW: u32 = 0x0000_007A;
    const GRAY_BRUSH: i32 = i32::MIN + 2;
    const SIGNATURE: i32 = 0x5053_4F43;

    let pattern = |record_type| {
        with_param(create_pattern(record_type, 0, &[0x00FF_0000, 0xFF]), 1, 3)
    };
    let indirect = |style, hatch| {
        record(EMR_CREATEBRUSHINDIRECT, &[1, style, 0x00FF_0000, hatch])
    };
    let pen = |style, brush_style| {
        record(EMR_EXTCREATEPEN, &[
            1,
            0,
            0,
            0,
            0,
            style,
            1,
            brush_style,
            0x00FF_0000,
            0,
            0,
        ])
    };
    let color_space = |[signature, color_space_type, intent]: [i32; 3]| {
        let mut params =
            vec![1, signature, 0x0400, 68, color_space_type, intent];
        params.extend([0; 12]);
        record(EMR_CREATECOLORSPACE, &params)
    };
    let color_space_with_file = |file: i32| {
        let mut params = vec![1, SIGNATURE, 0x0400, 68 + 520, 0, 1];
        params.extend([0; 12]);
        params.push(file);
        // The rest of the name, dwFlags and cbData
        params.extend([0; 129 + 2]);
        record(EMR_CREATECOLORSPACEW, &params)
    };
    let cases = [
        ("DIB with an unknown Usage", pattern(EMR_CREATEDIBPATTERNBRUSHPT)),
        ("Bitmap with an unknown Usage", pattern(EMR_CREATEMONOBRUSH)),
        ("Unknown style", indirect(12, 0)),
        // The lower half is BS_SOLID.
        ("Unknown style of 4 bytes", indirect(0x0001_0000, 0)),
        ("BS_PATTERN without a pattern", indirect(3, 0)),
        ("Unknown hatch", indirect(2, 12)),
        ("Unknown style of a pen", pen(9, 0)),
        ("Unknown style of a brush for a pen", pen(0, 12)),
        // The lower half is BS_SOLID.
        ("Brush of 4 bytes for a pen", pen(0, 0x0001_0000)),
        ("Color space without a signature", color_space([0, 0, 1])),
        ("Unknown type of a color space", color_space([SIGNATURE, 1, 1])),
        ("Unknown intent of a color space", color_space([SIGNATURE, 0, 0])),
        (
            "Half of a surrogate pair in the file of a color space",
            color_space_with_file(0xD800),
        ),
        // These are valid, but have no effect on the drawing.
        ("Palette", record(EMR_CREATEPALETTE, &[1, 0x0001_0300, 0])),
        ("Color space", color_space([SIGNATURE, 0, 1])),
        ("Color space with a file", color_space_with_file(0)),
    ];

    for (desc, create) in cases {
        let svg = draw(vec![
            record(EMR_CREATEBRUSHINDIRECT, &[1, 0, 0x00FF_0000, 0]),
            record(EMR_SELECTOBJECT, &[GRAY_BRUSH]),
            create,
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_RECTANGLE, &[10, 10, 50, 50]),
        ]);

        for (name, expected) in [("fill", "#808080"), ("stroke", "#000000")] {
            assert_eq!(
                attributes(&svg, name).last(),
                Some(&expected),
                "{desc}: {svg}",
            );
        }
    }
}

#[test]
fn a_record_that_sets_an_unknown_mode_is_ignored() {
    const EMR_SETBKMODE: u32 = 0x0000_0012;
    const EMR_SETSTRETCHBLTMODE: u32 = 0x0000_0015;
    const EMR_SETICMMODE: u32 = 0x0000_0062;
    const EMR_SETLAYOUT: u32 = 0x0000_0073;
    const R2_MASKPEN: i32 = 9;

    // (record type, a known mode, unknown modes)
    let modes = [
        (EMR_SETARCDIRECTION, 2, [0, 3]),
        (EMR_SETBKMODE, 1, [0, 3]),
        (EMR_SETICMMODE, 1, [0, 5]),
        // The latter is LAYOUT_RTL and LAYOUT_BITMAPORIENTATIONPRESERVED.
        (EMR_SETLAYOUT, 1, [2, 9]),
        (EMR_SETMAPMODE, MM_ANISOTROPIC, [0, 9]),
        (EMR_SETPOLYFILLMODE, 2, [0, 3]),
        (EMR_SETROP2, R2_MASKPEN, [0, 17]),
        (EMR_SETSTRETCHBLTMODE, 4, [0, 5]),
    ];
    let mut ignored = vec![
        modify_world([2.0, 0.0, 0.0, 2.0, 0.0, 0.0], 0),
        modify_world([2.0, 0.0, 0.0, 2.0, 0.0, 0.0], 5),
        // The lower half is R2_COPYPEN.
        record(EMR_SETROP2, &[0x0001_000D]),
    ];
    for (record_type, _, unknown) in modes {
        ignored.extend(unknown.map(|mode| record(record_type, &[mode])));
    }

    let draw_behind = |ignored: Vec<u8>| {
        let mut records: Vec<_> = modes
            .iter()
            .map(|(record_type, known, _)| record(*record_type, &[*known]))
            .collect();
        records.push(record(EMR_SETWINDOWEXTEX, &[200, 200]));
        records.push(set_world(ROTATION));
        records.push(ignored);
        records.extend([
            // R2_MASKPEN makes this brush translucent.
            create_pattern(EMR_CREATEDIBPATTERNBRUSHPT, 0, &[0, 0x00FF_FFFF]),
            record(EMR_SELECTOBJECT, &[1]),
            arc(EMR_CHORD, [50, 0], [0, 50]),
            text(1, 2),
            record(EMR_POLYGON, &[0, 0, 90, 90, 3, 0, 0, 90, 0, 0, 90]),
        ]);

        draw(records)
    };
    // The position does not matter to the shapes.
    let expected = draw_behind(record(EMR_MOVETOEX, &[0, 0]));

    for record in ignored {
        assert_eq!(draw_behind(record.clone()), expected, "{record:?}");
    }
}

#[test]
fn a_record_with_an_unknown_value_is_ignored() {
    const EMR_SETCOLORADJUSTMENT: u32 = 0x0000_0017;
    const EMR_SELECTPALETTE: u32 = 0x0000_0030;
    const EMR_RESIZEPALETTE: u32 = 0x0000_0033;
    const EMR_EXTFLOODFILL: u32 = 0x0000_0035;
    const EMR_GRADIENTFILL: u32 = 0x0000_0076;
    const EMR_COLORMATCHTOTARGETW: u32 = 0x0000_0079;
    const AREA: [[i32; 4]; 1] = [[0, 0, 90, 90]];

    let region = |mode| select_region(mode, &[[90, 90, 91, 91]]);
    let adjust = |index: usize, value: u16| {
        let mut fields =
            [24, 0, 0, 10_000, 10_000, 10_000, 0, 10_000, 0, 0, 0, 0_u16];
        fields[index] = value;
        let bytes: Vec<u8> =
            fields.into_iter().flat_map(u16::to_le_bytes).collect();
        record(EMR_SETCOLORADJUSTMENT, &packed(&bytes))
    };
    let cases = [
        ("Lowest mode of EMR_EXTSELECTCLIPRGN", region(0)),
        ("Highest mode of EMR_EXTSELECTCLIPRGN", region(6)),
        ("Region to fill", {
            with_param(draw_region(EMR_FILLRGN, &[1], &AREA), 6, 31)
        }),
        ("Region to frame", {
            with_param(draw_region(EMR_FRAMERGN, &[1, 1, 1], &AREA), 8, 31)
        }),
        ("Region to invert", {
            with_param(draw_region(EMR_INVERTRGN, &[], &AREA), 5, 31)
        }),
        ("Region to paint", {
            with_param(draw_region(EMR_PAINTRGN, &[], &AREA), 5, 31)
        }),
        ("Lowest mode of EMR_SELECTCLIPPATH", record(EMR_SELECTCLIPPATH, &[0])),
        (
            "Highest mode of EMR_SELECTCLIPPATH",
            record(EMR_SELECTCLIPPATH, &[6]),
        ),
        ("State that is not saved", record(EMR_RESTOREDC, &[0])),
        ("State that is not relative", record(EMR_RESTOREDC, &[1])),
        ("Viewport", record(EMR_SCALEVIEWPORTEXTEX, &[2, 1, 2, 0])),
        ("Window", record(EMR_SCALEWINDOWEXTEX, &[0, 1, 2, 1])),
        ("EMR_SELECTOBJECT", record(EMR_SELECTOBJECT, &[0])),
        ("EMR_DELETEOBJECT", record(EMR_DELETEOBJECT, &[0])),
        ("EMR_SELECTPALETTE", record(EMR_SELECTPALETTE, &[0])),
        ("EMR_RESIZEPALETTE", record(EMR_RESIZEPALETTE, &[1, 0x0401])),
        (
            "Point of EMR_POLYDRAW",
            record(EMR_POLYDRAW, &[0, 0, 9, 9, 2, 1, 2, 3, 4, 0x0706]),
        ),
        (
            "Point of EMR_POLYDRAW16",
            record(EMR_POLYDRAW16, &[0, 0, 9, 9, 2, 1, 2, 0x0706]),
        ),
        ("EMR_EXTFLOODFILL", record(EMR_EXTFLOODFILL, &[1, 2, 0, 2])),
        ("EMR_GRADIENTFILL", record(EMR_GRADIENTFILL, &[0, 0, 9, 9, 0, 0, 3])),
        (
            "EMR_COLORMATCHTOTARGETW",
            record(EMR_COLORMATCHTOTARGETW, &[0, 0, 0, 0]),
        ),
        ("Size of the color adjustment", adjust(0, 28)),
        ("Illuminant", adjust(2, 9)),
        ("Gamma", adjust(3, 2_499)),
        ("Reference black", adjust(6, 4_001)),
        ("Reference white", adjust(7, 5_999)),
        ("Contrast", adjust(8, 101)),
    ];
    let draw_behind = |ignored: Vec<u8>| {
        draw(vec![
            record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
            record(EMR_SETWINDOWEXTEX, &[200, 200]),
            create_pattern(EMR_CREATEDIBPATTERNBRUSHPT, 0, &[0, 0x00FF_FFFF]),
            record(EMR_SAVEDC, &[]),
            record(EMR_BEGINPATH, &[]),
            record(EMR_RECTANGLE, &[10, 10, 50, 50]),
            record(EMR_ENDPATH, &[]),
            ignored,
            // The first field of some of the records is the index as well.
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_FILLPATH, &[0, 0, 100, 100]),
            record(EMR_POLYGON, &[0, 0, 90, 90, 3, 0, 0, 90, 0, 0, 90]),
        ])
    };
    // The position does not matter to the shapes.
    let expected = draw_behind(record(EMR_MOVETOEX, &[0, 0]));

    for (desc, record) in cases {
        assert_eq!(draw_behind(record), expected, "{desc}");
    }
}

#[test]
fn a_value_that_gdi_does_not_look_at_is_accepted() {
    const EMR_CREATEPALETTE: u32 = 0x0000_0031;
    const EMR_PIXELFORMAT: u32 = 0x0000_0068;
    const RESERVED: core::ops::Range<usize> = 58..60;
    const VERSION: core::ops::Range<usize> = 44..48;

    let region = || select_region(RGN_COPY, &[[10, 10, 50, 50]]);
    // (description, records with and without the value)
    let cases = [
        ("Type of a region", with_param(region(), 3, 0), region()),
        ("Larger size of a region", with_param(region(), 2, 36), region()),
        (
            "Version of a palette",
            record(EMR_CREATEPALETTE, &[1, 0x0001_0200, 0]),
            record(EMR_CREATEPALETTE, &[1, 0x0001_0300, 0]),
        ),
        (
            "Version of a pixel format",
            record(EMR_PIXELFORMAT, &[40, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            record(EMR_PIXELFORMAT, &[0x0001_0028, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        ),
    ];
    let rectangle = || record(EMR_RECTANGLE, &[0, 0, 90, 90]);

    for (desc, other, known) in cases {
        assert_eq!(
            draw(vec![other, rectangle()]),
            draw(vec![known, rectangle()]),
            "{desc}",
        );
    }

    let records = [rectangle(), record(EMR_EOF, &[0, 0])];
    let expected = draw(vec![rectangle()]).into_bytes();

    for (desc, range) in [("Reserved", RESERVED), ("Version", VERSION)] {
        let mut data = emf_binary(100, 100, &records);
        data[range].fill(7);

        assert_eq!(
            convert_to_svg(data.as_slice()).expect("conversion failed"),
            expected,
            "{desc}",
        );
    }
}

#[test]
fn what_follows_the_fields_of_a_record_is_ignored() {
    const EMR_SETMAPPERFLAGS: u32 = 0x0000_0010;
    const EMR_SETCOLORADJUSTMENT: u32 = 0x0000_0017;
    const EMR_SELECTPALETTE: u32 = 0x0000_0030;
    const EMR_FLATTENPATH: u32 = 0x0000_0041;
    const EMR_WIDENPATH: u32 = 0x0000_0042;
    const EMR_SETICMMODE: u32 = 0x0000_0062;
    const EMR_SETCOLORSPACE: u32 = 0x0000_0064;
    const EMR_COLORCORRECTPALETTE: u32 = 0x0000_006F;
    const EMR_SETLAYOUT: u32 = 0x0000_0073;

    let color_adjustment: Vec<u8> =
        [24, 0, 0, 10_000, 10_000, 10_000, 0, 10_000, 0, 0, 0, 0_u16]
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect();
    let records = [
        record(EMR_SETMAPPERFLAGS, &[1]),
        record(EMR_SETCOLORADJUSTMENT, &packed(&color_adjustment)),
        record(EMR_SELECTPALETTE, &[1]),
        record(EMR_COLORCORRECTPALETTE, &[1, 0, 1, 0]),
        record(EMR_SETCOLORSPACE, &[1]),
        record(EMR_SETICMMODE, &[1]),
        record(EMR_SETLAYOUT, &[0]),
        record(EMR_SETARCDIRECTION, &[2]),
        record(EMR_BEGINPATH, &[]),
        record(EMR_ABORTPATH, &[]),
        record(EMR_BEGINPATH, &[]),
        record(EMR_LINETO, &[9, 0]),
        record(EMR_LINETO, &[9, 9]),
        record(EMR_CLOSEFIGURE, &[]),
        record(EMR_ENDPATH, &[]),
        record(EMR_FLATTENPATH, &[]),
        record(EMR_WIDENPATH, &[]),
        record(EMR_STROKEPATH, &[0, 0, 100, 100]),
        record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
        record(EMR_SETPOLYFILLMODE, &[2]),
        record(EMR_SETTEXTCOLOR, &[0x0000_00FF]),
        set_world(ROTATION),
        modify_world([2.0, 0.0, 0.0, 2.0, 0.0, 0.0], MWT_RIGHTMULTIPLY),
        record(EMR_CREATEPEN, &[1, 0, 3, 0, 0x00FF_0000]),
        record(EMR_SELECTOBJECT, &[1]),
        record(EMR_CREATEBRUSHINDIRECT, &[1, 0, 0x0000_FF00, 0]),
        record(EMR_SELECTOBJECT, &[1]),
        record(EMR_SAVEDC, &[]),
        record(EMR_RESTOREDC, &[-1]),
        record(EMR_RECTANGLE, &[10, 10, 50, 50]),
        text(1, 2),
    ];
    let expected = draw(records.to_vec());

    for index in 0..records.len() {
        let mut records = records.to_vec();
        let longer = &mut records[index];
        longer.extend([0xEE; 4]);
        let size = u32::try_from(longer.len()).expect("too long");
        longer[4..8].copy_from_slice(&size.to_le_bytes());

        assert_eq!(draw(records), expected, "record {index}");
    }
}

#[test]
fn text_is_drawn_without_spacing_or_half_of_a_character() {
    // An offDx of zero, and a record that ends with the string
    let without_spacing = |record: Vec<u8>, off_dx, string: &[u8]| {
        let mut record = with_param(record, off_dx, 0);
        record.truncate(8 + 4 * (off_dx + 1));
        record.extend(string);
        let size = u32::try_from(record.len()).expect("too long");
        record[4..8].copy_from_slice(&size.to_le_bytes());
        record
    };
    let ansi = || {
        let mut text = text(1, 2);
        text[..4].copy_from_slice(&EMR_EXTTEXTOUTA.to_le_bytes());
        text
    };
    let poly = |record_type, string: &[u8]| {
        poly_text(record_type, &[(1, 2, 2, string)])
    };

    // (description, record, text)
    let cases = [
        ("EMR_EXTTEXTOUTA", without_spacing(ansi(), 12, b"Hi\0\0"), "Hi"),
        ("EMR_EXTTEXTOUTW", without_spacing(text(1, 2), 12, b"H\0i\0"), "Hi"),
        (
            "EMR_POLYTEXTOUTA",
            without_spacing(poly(EMR_POLYTEXTOUTA, b"Hi"), 17, b"Hi\0\0"),
            "Hi",
        ),
        (
            "EMR_POLYTEXTOUTW",
            without_spacing(poly(EMR_POLYTEXTOUTW, b"H\0i\0"), 17, b"H\0i\0"),
            "Hi",
        ),
        (
            "Half of a surrogate pair",
            poly(EMR_POLYTEXTOUTW, &[0x00, 0xD8, b'i', 0]),
            "\u{FFFD}i",
        ),
    ];

    for (desc, record, expected) in cases {
        let svg = draw(vec![record]);

        assert_eq!(texts(&svg), [("1", "2", expected)], "{desc}: {svg}");
    }
}

#[test]
fn text_with_an_unknown_graphics_mode_is_drawn_in_the_advanced_one() {
    let small = [0x69_u8, 0x48];
    let records = [
        ("EMR_EXTTEXTOUTA", with_param(text(1, 2), 11, 0)),
        ("EMR_EXTTEXTOUTW", text(1, 2)),
        ("EMR_POLYTEXTOUTA", poly_text(EMR_POLYTEXTOUTA, &[(1, 2, 2, &small)])),
        (
            "EMR_POLYTEXTOUTW",
            poly_text(EMR_POLYTEXTOUTW, &[(1, 2, 2, &utf16("Hi"))]),
        ),
        // No rectangle, and a byte for each character
        (
            "EMR_SMALLTEXTOUT",
            record(EMR_SMALLTEXTOUT, &[1, 2, 2, 0x0300, 0, 0, 0, 0x6948]),
        ),
    ];

    for (desc, mut text) in records {
        if desc == "EMR_EXTTEXTOUTA" {
            text[..4].copy_from_slice(&EMR_EXTTEXTOUTA.to_le_bytes());
        }

        // The modes turn the characters of this font in different ways.
        let draw_in_mode = |mode: i32| {
            draw(vec![
                create_font(-20, 300, 0),
                record(EMR_SELECTOBJECT, &[1]),
                set_world(ROTATION),
                with_param(text.clone(), 4, mode),
            ])
        };
        let expected = draw_in_mode(GM_ADVANCED);

        assert_ne!(draw_in_mode(GM_COMPATIBLE), expected, "{desc}");

        for mode in [0, 3] {
            assert_eq!(draw_in_mode(mode), expected, "{desc}, {mode}");
        }
    }
}

#[test]
fn a_pen_does_not_need_a_usable_bitmap() {
    let create = |header_size: i32, off_bmi: i32, bits: [i32; 2]| {
        // ihPen, offBmi, cbBmi, offBits, cbBits
        let mut params = vec![1, off_bmi, 40, bits[0], bits[1]];
        // A solid pen with a width of 3 in blue.
        params.extend([0, 3, 0, 0x00FF_0000, 0, 0]);
        params.extend([header_size, 1, 1, 1 | (32 << 16), 0, 0, 0, 0, 0, 0]);
        params.push(0x00FF_FFFF);
        record(EMR_EXTCREATEPEN, &params)
    };

    let cases = [
        ("Valid", create(40, 52, [92, 4])),
        ("Header of an unknown size", create(7, 52, [92, 4])),
        ("Header longer than the record", create(124, 52, [92, 4])),
        ("Header within the fields", create(40, 51, [92, 4])),
        ("Header behind the record", create(40, 96, [136, 4])),
        ("Pixels within the header", create(40, 52, [91, 4])),
        ("Pixels beyond the record", create(40, 52, [92, 5])),
    ];

    for (desc, create) in cases {
        let svg = draw(vec![
            create,
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_LINETO, &[3, 4]),
        ]);

        assert_eq!(attributes(&svg, "stroke"), ["#0000FF"], "{desc}: {svg}");
    }
}

#[test]
fn only_an_object_replaces_the_selected_one() {
    const WHITE_BRUSH: i32 = i32::MIN;
    const GRAY_BRUSH: i32 = i32::MIN + 2;

    let create = || record(EMR_CREATEBRUSHINDIRECT, &[1, 0, 0x00FF_0000, 0]);

    // (description, records, index of the object, color of the rectangle)
    let cases = [
        ("A brush", vec![create()], 1, "#0000FF"),
        ("A stock object", vec![], WHITE_BRUSH, "#FFFFFF"),
        ("No object", vec![], 1, "#808080"),
        (
            "A deleted object",
            vec![create(), record(EMR_DELETEOBJECT, &[1])],
            1,
            "#808080",
        ),
        ("An object beyond the table", vec![], 0xFFFF, "#808080"),
        ("An unknown stock object", vec![], WHITE_BRUSH + 0x20, "#808080"),
    ];

    for (desc, mut records, index, expected) in cases {
        records.push(record(EMR_SELECTOBJECT, &[GRAY_BRUSH]));
        records.push(record(EMR_SELECTOBJECT, &[index]));
        records.push(record(EMR_RECTANGLE, &[10, 10, 50, 50]));
        let svg = draw(records);

        assert_eq!(attributes(&svg, "fill"), [expected], "{desc}: {svg}");
    }
}

/// GDI files imitate translucent brushes with raster operations.
#[test]
fn a_masked_pattern_between_two_inversions_is_translucent() {
    const PATINVERT: i32 = 0x005A_0049;
    const R2_COPYPEN: i32 = 13;
    const R2_MASKPEN: i32 = 9;
    const GRAY_BRUSH: i32 = i32::MIN + 2;

    let pattern =
        |colors: &[i32]| create_pattern(EMR_CREATEDIBPATTERNBRUSHPT, 0, colors);
    let black_and_white = [0, 0x00FF_FFFF];
    let fills = |colors: &[i32], inversions: usize, rop2: i32| {
        let mut params = vec![0, 0, 100, 100, 10, 10, 40, 40, PATINVERT, 0, 0];
        params.extend(transform([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]));
        params.extend([0; 6]);
        let mut records = vec![record(EMR_SELECTOBJECT, &[GRAY_BRUSH])];
        records.extend(vec![record(EMR_BITBLT, &params); inversions]);
        records.extend([
            record(EMR_SETROP2, &[rop2]),
            pattern(colors),
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_RECTANGLE, &[10, 10, 50, 50]),
        ]);
        let svg = draw(records);

        // Everything but the fill of the rectangle itself.
        let mut fills = attributes(&svg, "fill")
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        assert!(fills.pop().is_some_and(|v| v.starts_with("url(#")), "{svg}");
        assert_eq!(svg.contains("<mask"), !fills.is_empty(), "{svg}",);
        fills
    };

    assert_eq!(fills(&black_and_white, 1, R2_MASKPEN), ["#808080"]);
    // Without an inversion in effect, black pixels stay black.
    assert_eq!(fills(&black_and_white, 0, R2_MASKPEN), ["#000000"]);
    assert_eq!(fills(&black_and_white, 2, R2_MASKPEN), ["#000000"]);
    // The bitmap is drawn as it is.
    assert!(fills(&black_and_white, 1, R2_COPYPEN).is_empty());
    assert!(fills(&[0, 0xFF], 1, R2_MASKPEN).is_empty());
}

/// Combines the selected brush with the drawing within 40 x 40 at (10, 10).
fn pattern_blt(operation: i32) -> Vec<u8> {
    let mut params = vec![0, 0, 100, 100, 10, 10, 40, 40, operation, 0, 0];
    params.extend(transform([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]));
    params.extend([0; 6]);
    record(EMR_BITBLT, &params)
}

/// Combines a DIB of two pixels, of which the left one has the first color,
/// with the drawing within `destination` (x, y, width, height).
fn two_pixels(
    operation: i32,
    [x, y, cx, cy]: [i32; 4],
    colors: [i32; 2],
) -> Vec<u8> {
    let mut params = vec![0, 0, 100, 100, x, y, 0, 0, 2, 1];
    params.extend([80, 48, 128, 4, 0, operation, cx, cy]);
    params.extend([40, 2, 1, 1 | (1 << 16), 0, 0, 0, 0, 0, 0]);
    params.extend(colors);
    params.push(0x40);
    record(EMR_STRETCHDIBITS, &params)
}

/// GDI files draw a mask in one color by inverting what is around it twice.
#[test]
fn a_mask_between_two_inversions_is_drawn_in_their_color() {
    const GRAY_BRUSH: i32 = i32::MIN + 2;
    const PATINVERT: i32 = 0x005A_0049;
    const SRCAND: i32 = 0x0088_00C6;
    const SRCPAINT: i32 = 0x00EE_0086;
    const WHITE: i32 = 0x00FF_FFFF;

    // (description, number of inversions, operation, colors, colors of the
    // mask, which is white where the bitmap is black)
    let cases = [
        ("An inversion", 1, SRCAND, [0, WHITE], Some([WHITE, 0])),
        ("White comes first", 1, SRCAND, [WHITE, 0], Some([0, WHITE])),
        ("No inversion", 0, SRCAND, [0, WHITE], None),
        ("A reverted inversion", 2, SRCAND, [0, WHITE], None),
        ("Another operation", 1, SRCPAINT, [0, WHITE], None),
        ("Other colors", 1, SRCAND, [0, 0xFF], None),
    ];

    for (desc, inversions, operation, colors, expected) in cases {
        let mut records = vec![record(EMR_SELECTOBJECT, &[GRAY_BRUSH])];
        records.extend(vec![pattern_blt(PATINVERT); inversions]);
        records.push(two_pixels(operation, [10, 10, 40, 40], colors));
        let svg = draw(records);

        assert_eq!(
            svg.contains("mix-blend-mode"),
            expected.is_none(),
            "{desc}: {svg}",
        );

        let Some([left, right]) = expected else {
            assert!(!svg.contains("<mask"), "{desc}: {svg}");
            continue;
        };
        let (mask, drawing) = svg.split_once("</defs>").unwrap();
        let bitmap = decode_bitmap(attributes(mask, "href")[0]);
        let end = [left, right, 0x40].map(i32::to_le_bytes).concat();

        assert!(bitmap.ends_with(&end), "{desc}: {svg}");
        assert_eq!(area(mask), ["10", "10", "40", "40"], "{desc}: {svg}");
        assert_eq!(
            attributes(mask, "style"),
            ["image-rendering: pixelated;"],
            "{desc}: {svg}",
        );
        assert_eq!(area(drawing), ["10", "10", "40", "40"], "{desc}: {svg}");
        assert_eq!(attributes(drawing, "fill"), ["#808080"], "{desc}: {svg}");
        assert_eq!(attributes(drawing, "stroke"), ["none"], "{desc}: {svg}");
        assert_eq!(
            attributes(drawing, "mask"),
            [format!("url(#{})", attributes(mask, "id")[0])],
            "{desc}: {svg}",
        );
    }
}

#[test]
fn a_block_filled_with_a_pattern_does_not_use_the_mode_of_shapes() {
    const PATCOPY: i32 = 0x00F0_0021;
    const R2_COPYPEN: i32 = 13;
    const R2_MASKPEN: i32 = 9;

    let block = |rop2: i32| {
        vec![
            create_pattern(EMR_CREATEDIBPATTERNBRUSHPT, 0, &[0, 0x00FF_FFFF]),
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_SETROP2, &[rop2]),
            pattern_blt(PATCOPY),
        ]
    };
    let svg = draw(block(R2_MASKPEN));

    assert!(!svg.contains("<mask"), "{svg}");
    assert_eq!(svg, draw(block(R2_COPYPEN)));

    // The mode is still in effect for the shapes behind it.
    let mut records = block(R2_MASKPEN);
    records.push(record(EMR_RECTANGLE, &[10, 10, 50, 50]));
    let svg = draw(records);
    assert_eq!(svg.matches("<mask").count(), 1, "{svg}");
}

#[test]
fn an_inversion_that_is_not_drawn_has_no_effect() {
    const GRAY_BRUSH: i32 = i32::MIN + 2;
    const PATINVERT: i32 = 0x005A_0049;
    const R2_MASKPEN: i32 = 9;

    let svg = draw(vec![
        // Only what is behind an EmfPlusGetDC record is drawn.
        emf_plus_comment(0x4001, 0, &[0xDBC0_1002, 0, 96, 96]),
        pattern_blt(PATINVERT),
        emf_plus_comment(0x4004, 0, &[]),
        record(EMR_SELECTOBJECT, &[GRAY_BRUSH]),
        pattern_blt(PATINVERT),
        record(EMR_SETROP2, &[R2_MASKPEN]),
        create_pattern(EMR_CREATEDIBPATTERNBRUSHPT, 0, &[0, 0x00FF_FFFF]),
        record(EMR_SELECTOBJECT, &[1]),
        record(EMR_RECTANGLE, &[10, 10, 50, 50]),
    ]);

    assert_eq!(attributes(&svg, "fill")[0], "#808080", "{svg}");
}

#[test]
fn a_monochrome_brush_takes_the_colors_of_the_text() {
    const DIB_PAL_INDICES: i32 = 2;

    let fills = |create: Vec<u8>| {
        let rectangle = || record(EMR_RECTANGLE, &[10, 10, 50, 50]);
        let svg = draw(vec![
            create,
            record(EMR_SELECTOBJECT, &[1]),
            record(EMR_SETTEXTCOLOR, &[0x0000_00FF]),
            record(EMR_SETBKCOLOR, &[0x00FF_0000]),
            rectangle(),
            record(EMR_SETTEXTCOLOR, &[0x0000_FF00]),
            rectangle(),
        ]);

        // The bitmap does not depend on the colors.
        assert_eq!(svg.matches("<image").count(), 1, "{svg}");
        assert_eq!(svg.matches("<mask").count(), 1, "{svg}");
        assert_eq!(svg.matches("<pattern").count(), 2, "{svg}");

        (
            attributes(&svg, "fill")[..4]
                .iter()
                .map(|v| (*v).to_owned())
                .collect::<Vec<_>>(),
            attributes(&svg, "href")[0].to_owned(),
        )
    };

    // Each pattern lays the text color over the background color.
    let expected = ["#0000FF", "#FF0000", "#0000FF", "#00FF00"];
    let (colors, mask) =
        fills(create_pattern(EMR_CREATEMONOBRUSH, DIB_PAL_INDICES, &[]));
    assert_eq!(colors, expected);

    // (description, record, whether the first color is the text color)
    let cases = [
        (
            "A DIB pattern without colors",
            create_pattern(EMR_CREATEDIBPATTERNBRUSHPT, DIB_PAL_INDICES, &[]),
            true,
        ),
        (
            "Black and white",
            create_pattern(EMR_CREATEMONOBRUSH, 0, &[0, 0x00FF_FFFF]),
            true,
        ),
        (
            "White and black",
            create_pattern(EMR_CREATEMONOBRUSH, 0, &[0x00FF_FFFF, 0]),
            false,
        ),
    ];

    for (desc, create, is_text_color_first) in cases {
        let (colors, other) = fills(create);

        assert_eq!(colors, expected, "{desc}");
        assert_eq!(other == mask, is_text_color_first, "{desc}");
    }
}

/// The reference device of the test header has 100 pixels on 100
/// millimeters in both directions.
#[test]
fn mapping_modes_with_a_physical_unit_have_a_fixed_scale() {
    // (mode, units for 50 millimeters)
    let cases = [
        ("MM_LOMETRIC", 2, 500),
        ("MM_HIMETRIC", 3, 5_000),
        ("MM_LOENGLISH", 4, 197),
        ("MM_HIENGLISH", 5, 1_969),
        ("MM_TWIPS", 6, 2_835),
    ];

    for (desc, mode, length) in cases {
        let svg = draw(vec![
            record(EMR_SETMAPMODE, &[mode]),
            record(EMR_SETVIEWPORTORGEX, &[0, 100]),
            // Ignored, because the extents are fixed.
            record(EMR_SETWINDOWEXTEX, &[7, 7]),
            record(EMR_SETVIEWPORTEXTEX, &[9, 9]),
            record(EMR_RECTANGLE, &[0, 0, length, length]),
        ]);

        // The y axis points up. Coordinates are rounded to integers, so a
        // scale that is not exact can move an edge by one.
        for (value, expected) in area(&svg).iter().zip([0, 50, 50, 50]) {
            let value = value.parse::<i32>().expect("not an integer");

            assert!(value.abs_diff(expected) <= 1, "{desc}: {svg}");
        }

        let svg = draw(vec![
            record(EMR_SETMAPMODE, &[mode]),
            record(EMR_SETMAPMODE, &[MM_TEXT]),
            record(EMR_RECTANGLE, &[10, 20, 30, 50]),
        ]);
        assert_eq!(area(&svg), ["10", "20", "20", "30"], "{desc}: {svg}");
    }
}

#[test]
fn transformed_16_bit_points_can_exceed_16_bits() {
    let scale = || set_world([10.0, 0.0, 0.0, 10.0, 0.0, 0.0]);
    let corners = [(0, 0), (10_000, 0), (10_000, 20_000)];

    assert_eq!(
        path_data(vec![scale(), points_16(EMR_POLYLINE16, &corners)]),
        ["M 0 0 L 100000 0 L 100000 200000"],
    );

    let svg = draw(vec![scale(), points_16(EMR_POLYGON16, &corners)]);
    assert_eq!(
        attributes(&svg, "points"),
        ["0,0 100000,0 100000,200000"],
        "{svg}",
    );
}

/// GDI fails to blend any other bitmap by its alpha channel.
#[test]
fn only_pixels_of_bgra_have_an_alpha_channel() {
    const OPAQUE: i32 = 0x00FF_0000;
    const AC_SRC_ALPHA: i32 = 1 << 24;

    let header = |bits: i32, compression: i32, masks: &[i32]| {
        let mut bmi =
            vec![40, 2, 1, 1 | (bits << 16), compression, 0, 0, 0, 0, 0];
        bmi.extend(masks);
        bmi
    };

    // (description, header with the colors, whether alpha is used)
    let cases = [
        ("32 bits", header(32, 0, &[]), true),
        ("BGRA", header(32, 3, &[0x00FF_0000, 0xFF00, 0xFF]), true),
        ("RGBA", header(32, 3, &[0xFF, 0xFF00, 0x00FF_0000]), false),
        ("24 bits", header(24, 0, &[]), false),
    ];

    for (desc, bmi, has_alpha) in cases {
        let bitmap = |blend_function: i32| {
            let size = i32::try_from(4 * bmi.len()).unwrap();
            let mut params = vec![0, 0, 100, 100, 5, 6, 40, 30, blend_function];
            params.extend([0; 10]); // xSrc to UsageSrc
            params.extend([108, size, 108 + size, 8, 2, 1]);
            params.extend(&bmi);
            params.extend([0x4080_0000, 0x4000_0080]);
            let svg = draw(vec![record(EMR_ALPHABLEND, &params)]);

            attributes(&svg, "href").first().map(|v| decode_bitmap(v))
        };
        let opaque = bitmap(OPAQUE);
        let with_alpha = bitmap(OPAQUE | AC_SRC_ALPHA);

        assert!(opaque.is_some(), "{desc}");
        assert_eq!(with_alpha.is_some(), has_alpha, "{desc}");
        assert_ne!(with_alpha, opaque, "{desc}");
    }
}

#[test]
fn transferred_bitmaps_do_not_have_an_alpha_channel() {
    const PIXELS: [i32; 4] =
        [0x00FF_0000, 0x40FF_0000, 0x4000_FF00, 0x0000_00FF];

    // V4 and V5 extend the header by 17 and 21 fields: the masks of red,
    // green, blue and alpha, the color space sRGB and more.
    let header = |size: i32, fields: usize| {
        let mut bmi = vec![size, 2, 2, 1 | (32 << 16), 3, 0, 0, 0, 0, 0];
        bmi.extend([0x00FF_0000, 0xFF00, 0xFF, 0xFF << 24, 0x7352_4742]);
        bmi.resize(10 + fields, 0);

        if size == 124 {
            bmi[27] = 4; // Intent
        }

        bmi
    };
    let with_dib = |record_type: u32, params: &[i32], bmi: &[i32]| {
        record(record_type, &[params, bmi, &PIXELS].concat())
    };

    for (name, bmi) in [("V4", header(108, 17)), ("V5", header(124, 21))] {
        let size = i32::try_from(4 * bmi.len()).unwrap();
        // From the destination to UsageSrc.
        let mut block = vec![0, 0, 100, 100, 5, 6, 2, 2, SRCCOPY, 0, 0];
        block.extend(transform([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]));
        block.extend([0, 0]);
        let scans = |count: i32| {
            let mut params = vec![0, 0, 100, 100, 5, 6, 0, 0, 2, 2];
            params.extend([76, size, 76 + size, 8 * count, 0, 0, count]);
            with_dib(EMR_SETDIBITSTODEVICE, &params, &bmi)
        };
        let mut dibits = vec![0, 0, 100, 100, 5, 6, 0, 0, 2, 2];
        dibits.extend([80, size, 80 + size, 16, 0, SRCCOPY, 2, 2]);

        for (desc, record) in [
            (
                "EMR_BITBLT",
                with_dib(
                    EMR_BITBLT,
                    &[&block[..], &[100, size, 100 + size, 16]].concat(),
                    &bmi,
                ),
            ),
            (
                "EMR_STRETCHBLT",
                with_dib(
                    EMR_STRETCHBLT,
                    &[&block[..], &[108, size, 108 + size, 16, 2, 2]].concat(),
                    &bmi,
                ),
            ),
            ("EMR_STRETCHDIBITS", with_dib(EMR_STRETCHDIBITS, &dibits, &bmi)),
            ("EMR_SETDIBITSTODEVICE", scans(2)),
            ("EMR_SETDIBITSTODEVICE of a band", scans(1)),
            ("EMR_TRANSPARENTBLT", transparent(&bmi, &PIXELS, [0, 0, 2, 2])),
        ] {
            let svg = draw(vec![record]);
            // The one of EMR_TRANSPARENTBLT follows its mask.
            let bitmap =
                decode_bitmap(attributes(&svg, "href").last().unwrap());

            // The masks follow 14 bytes of the file header and 40 bytes.
            assert_eq!(
                bitmap[54..70],
                [0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0],
                "{name}, {desc}: {svg}",
            );
        }
    }
}

#[test]
fn bitmaps_are_clipped() {
    let clip = || record(EMR_INTERSECTCLIPRECT, &[10, 10, 30, 30]);

    // The transform of a picture must not apply to the clip path.
    for (desc, picture) in [
        ("Whole", stretch_part([0, 0, 4, 3], 3)),
        ("Part", stretch_part([1, 0, 2, 1], 3)),
        ("Mirrored", stretch_part([2, 2, -2, -1], -3)),
        ("Blended", blend_part([0, 0, 4, 3], 1.0, 0x0080_0000)),
    ] {
        let svg = draw(vec![clip(), picture]);
        let elements = svg.split("</defs>").last().unwrap();

        assert!(elements.starts_with("<g clip-path="), "{desc}: {svg}");
        assert_eq!(
            clip_path(&svg, elements),
            simple("10 10 20 20"),
            "{desc}: {svg}",
        );
    }
}

const BOX: [i32; 4] = [0, 0, 100, 100];
const TO_RIGHT: [i32; 2] = [200, 50];
const TO_TOP: [i32; 2] = [50, -7];

/// An arc record in `BOX` between two radials.
fn arc(record_type: u32, start: [i32; 2], end: [i32; 2]) -> Vec<u8> {
    record(record_type, &[&BOX[..], &start, &end].concat())
}

fn angle_arc(center: [i32; 2], radius: i32, start: f32, sweep: f32) -> Vec<u8> {
    let angles = [start, sweep].map(|v| v.to_bits().cast_signed());

    record(EMR_ANGLEARC, &[&center[..], &[radius], &angles].concat())
}

#[test]
fn arcs_run_between_two_radials() {
    const UP: &str = "C 100 22 78 0 50 0";

    let clockwise = || record(EMR_SETARCDIRECTION, &[2]);
    let y_up = || {
        vec![
            record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
            record(EMR_SETWINDOWEXTEX, &[100, -100]),
            record(EMR_SETVIEWPORTEXTEX, &[100, 100]),
            record(EMR_SETVIEWPORTORGEX, &[0, 100]),
        ]
    };
    let quarter = |record_type| arc(record_type, TO_RIGHT, TO_TOP);

    // (description, records, path data)
    let cases = [
        ("Counterclockwise by default", vec![quarter(EMR_ARC)], {
            format!("M 100 50 {UP}")
        }),
        (
            "Clockwise",
            vec![clockwise(), arc(EMR_ARC, TO_TOP, TO_RIGHT)],
            "M 50 0 C 78 0 100 22 100 50".to_owned(),
        ),
        (
            "The long way round",
            vec![clockwise(), quarter(EMR_ARC)],
            "M 100 50 C 100 78 78 100 50 100 C 22 100 0 78 0 50 C 0 22 22 0 \
             50 0"
                .to_owned(),
        ),
        (
            "Equal radials draw the whole ellipse",
            vec![arc(EMR_ARC, TO_RIGHT, TO_RIGHT)],
            format!(
                "M 100 50 {UP} C 22 0 0 22 0 50 C 0 78 22 100 50 100 C 78 100 \
                 100 78 100 50"
            ),
        ),
        (
            "A y axis pointing up keeps the direction on the device",
            [y_up(), vec![arc(EMR_ARC, TO_RIGHT, [50, 200])]].concat(),
            format!("M 100 50 {UP}"),
        ),
        (
            "A world transform mirrors the arc",
            vec![
                set_world([-1.0, 0.0, 0.0, 1.0, 100.0, 0.0]),
                quarter(EMR_ARC),
            ],
            "M 0 50 C 0 22 22 0 50 0".to_owned(),
        ),
        (
            "A rotation",
            vec![
                set_world([0.0, 1.0, -1.0, 0.0, 100.0, 0.0]),
                quarter(EMR_ARC),
            ],
            "M 50 100 C 78 100 100 78 100 50".to_owned(),
        ),
        ("A chord", vec![quarter(EMR_CHORD)], format!("M 100 50 {UP} Z")),
        ("A pie", vec![quarter(EMR_PIE)], format!("M 100 50 {UP} L 50 50 Z")),
    ];

    for (desc, records, expected) in cases {
        assert_eq!(path_data(records), [expected], "{desc}");
    }
}

#[test]
fn chords_and_pies_are_filled() {
    for (record_type, fill) in
        [(EMR_ARC, "none"), (EMR_CHORD, "#FFFFFF"), (EMR_PIE, "#FFFFFF")]
    {
        let svg = draw(vec![arc(record_type, TO_RIGHT, TO_TOP)]);

        assert_eq!(attributes(&svg, "fill"), [fill], "{svg}");
        assert_eq!(attributes(&svg, "stroke"), ["#000000"], "{svg}");
    }
}

#[test]
fn some_arcs_continue_from_the_current_position() {
    let move_to = || record(EMR_MOVETOEX, &[50, 50]);
    let line_to = || record(EMR_LINETO, &[7, 7]);

    // (description, record, its path data, start of the line that follows)
    let cases = [
        (
            "EMR_ARC",
            arc(EMR_ARC, TO_RIGHT, TO_TOP),
            "M 100 50 C 100 22 78 0 50 0",
            "50 50",
        ),
        (
            "EMR_ARCTO",
            arc(EMR_ARCTO, TO_RIGHT, TO_TOP),
            "M 50 50 L 100 50 C 100 22 78 0 50 0",
            "50 0",
        ),
        (
            "EMR_ANGLEARC",
            angle_arc([50, 50], 50, 0.0, 90.0),
            "M 50 50 L 100 50 C 100 22 78 0 50 0",
            "50 0",
        ),
        (
            "EMR_ANGLEARC, clockwise",
            angle_arc([50, 50], 50, 450.0, -90.0),
            "M 50 50 L 50 0 C 78 0 100 22 100 50",
            "100 50",
        ),
    ];

    for (desc, arc, data, start) in cases {
        assert_eq!(
            path_data(vec![move_to(), arc.clone(), line_to()]),
            [data.to_owned(), format!("M {start} L 7 7")],
            "{desc}",
        );

        // In a path, the line continues the figure where the arc ends.
        let line = if start == "50 50" { "M 50 50 L 7 7" } else { "L 7 7" };
        assert_eq!(
            path_data(stroked_path(&[move_to(), arc, line_to()])),
            [format!("{data} {line}")],
            "{desc} in a path",
        );
    }
}

#[test]
fn more_than_one_turn_is_drawn_once() {
    let curves = |sweep| {
        let data = path_data(vec![angle_arc([50, 50], 50, 0.0, sweep)]);
        data[0].matches('C').count()
    };

    assert_eq!(curves(360.0), 4);
    assert_eq!(curves(-360.0), 4);
    assert_eq!(curves(450.0), 5);
    assert!(curves(1.0e30) <= 8);

    for (start, sweep) in [(f32::NAN, 90.0), (0.0, f32::INFINITY)] {
        let data = path_data(vec![angle_arc([50, 50], 50, start, sweep)]);
        assert!(data.is_empty(), "{data:?}");
    }
}

#[test]
fn rectangles_have_round_corners() {
    const COUNTERCLOCKWISE: &str = "M 20 0 C 9 0 0 4 0 10 L 0 90 C 0 96 9 100 \
                                    20 100 L 80 100 C 91 100 100 96 100 90 L \
                                    100 10 C 100 4 91 0 80 0 Z";

    let round =
        |corner: [i32; 2]| record(EMR_ROUNDRECT, &[&BOX[..], &corner].concat());
    // (description, records, path data)
    let cases = [
        ("Counterclockwise", vec![round([40, 20])], COUNTERCLOCKWISE),
        ("A negative size", vec![round([-40, 20])], COUNTERCLOCKWISE),
        (
            "Clockwise",
            vec![record(EMR_SETARCDIRECTION, &[2]), round([40, 20])],
            "M 80 0 C 91 0 100 4 100 10 L 100 90 C 100 96 91 100 80 100 L 20 \
             100 C 9 100 0 96 0 90 L 0 10 C 0 4 9 0 20 0 Z",
        ),
        (
            "Corners larger than the rectangle",
            vec![round([500, 500])],
            "M 50 0 C 22 0 0 22 0 50 L 0 50 C 0 78 22 100 50 100 L 50 100 C \
             78 100 100 78 100 50 L 100 50 C 100 22 78 0 50 0 Z",
        ),
        (
            "Without corners",
            vec![round([0, 20])],
            "M 100 0 L 0 0 L 0 100 L 100 100 Z",
        ),
    ];

    for (desc, records, expected) in cases {
        assert_eq!(path_data(records), [expected], "{desc}");
    }
}

#[test]
fn round_shapes_extend_a_path() {
    let shapes = [
        arc(EMR_CHORD, TO_RIGHT, TO_TOP),
        arc(EMR_PIE, TO_RIGHT, TO_TOP),
        record(EMR_ROUNDRECT, &[0, 0, 100, 100, 40, 20]),
    ];
    let alone = shapes
        .iter()
        .map(|shape| path_data(vec![shape.clone()]).remove(0))
        .collect::<Vec<_>>();

    assert_eq!(path_data(stroked_path(&shapes)), [alone.join(" ")]);
}

#[test]
fn flat_arcs_draw_nothing() {
    for record_type in [EMR_ARC, EMR_ARCTO, EMR_CHORD, EMR_PIE] {
        for size in [[0, 100], [100, 0]] {
            let params = [&[0, 0][..], &size, &TO_RIGHT, &TO_TOP].concat();
            let svg = draw(vec![record(record_type, &params)]);

            assert!(!svg.contains("<path"), "{record_type}: {svg}");
        }
    }
}

#[test]
fn shapes_that_vanish_on_the_device_leave_no_dot() {
    const RADIALS: &[i32] = &[5000, 0, 0, 5000];
    const UPRIGHT: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

    // A hundredth of the size, and a pen that is wider than a pixel
    let reduced = |transform| {
        vec![
            set_world(transform),
            record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
            record(EMR_SETWINDOWEXTEX, &[10_000, 10_000]),
            record(EMR_SETVIEWPORTEXTEX, &[100, 100]),
            record(EMR_CREATEPEN, &[1, 0, 2000, 0, 0]),
            record(EMR_SELECTOBJECT, &[1]),
        ]
    };
    let shape = |record_type, size: [i32; 2], rest: &[i32]| {
        record(record_type, &[&[0, 0][..], &size, rest].concat())
    };
    let turned = |angle: f32| {
        let (sin, cos) = angle.sin_cos();

        [cos, sin, -sin, cos, 0.0, 0.0]
    };
    let quarter = turned(core::f32::consts::FRAC_PI_2);
    let eighth = turned(core::f32::consts::FRAC_PI_4);
    // (transform, size of the shape, whether it is drawn)
    let cases = [
        (UPRIGHT, [30, 30], false),
        (UPRIGHT, [5000, 30], false),
        (UPRIGHT, [30, 5000], false),
        (UPRIGHT, [5000, 60], true),
        (UPRIGHT, [60, 5000], true),
        (UPRIGHT, [5000, 5000], true),
        // The cosine is not exactly zero.
        (quarter, [30, 30], false),
        (quarter, [5000, 30], false),
        (quarter, [30, 5000], false),
        (quarter, [5000, 5000], true),
        (ROTATION, [30, 30], false),
        (ROTATION, [0, 5000], false),
        (ROTATION, [5000, 0], false),
        // A line that is at an angle to both axes
        (ROTATION, [5000, 30], true),
        (ROTATION, [5000, 5000], true),
        // Two of the corners lie above each other.
        (eighth, [5000, 5000], true),
    ];

    for (transform, size, is_drawn) in cases {
        for (record_type, rest) in [
            (EMR_ARC, RADIALS),
            (EMR_CHORD, RADIALS),
            (EMR_PIE, RADIALS),
            (EMR_ROUNDRECT, &[10, 10]),
            (EMR_ELLIPSE, &[]),
        ] {
            let mut records = reduced(transform);
            records.push(shape(record_type, size, rest));
            let svg = draw(records);

            assert_eq!(
                attributes(&svg, "stroke").len(),
                usize::from(is_drawn),
                "{record_type}, {transform:?}, {size:?}: {svg}",
            );
        }
    }

    // A path takes such an arc.
    let mut records = reduced(UPRIGHT);
    records.extend(stroked_path(&[shape(EMR_ARC, [30, 30], RADIALS)]));
    assert_eq!(path_data(records).len(), 1);
}

const MOVE: u8 = 6;
const LINE: u8 = 2;
const CURVE: u8 = 4;
const CLOSE: u8 = 1;

/// The coordinates of a point and what it is for.
type TypedPoint = (i16, i16, u8);

/// Builds EMR_POLYDRAW and EMR_POLYDRAW16 from the same typed points.
fn poly_draw(points: &[TypedPoint]) -> [Vec<u8>; 2] {
    let mut types = points.iter().map(|v| v.2).collect::<Vec<_>>();
    types.resize(types.len().next_multiple_of(4), 0);
    let types = types
        .chunks_exact(4)
        .map(|v| i32::from_le_bytes(v.try_into().unwrap()))
        .collect::<Vec<_>>();
    let head = [0, 0, 100, 100, i32::try_from(points.len()).unwrap()];
    let long = points
        .iter()
        .flat_map(|v| [v.0.into(), v.1.into()])
        .collect::<Vec<_>>();
    let short = points.iter().map(|v| point_s(v.0, v.1)).collect::<Vec<_>>();

    [
        record(EMR_POLYDRAW, &[&head[..], &long, &types].concat()),
        record(EMR_POLYDRAW16, &[&head[..], &short, &types].concat()),
    ]
}

#[test]
fn typed_points_draw_lines_and_curves() {
    let line_to = || record(EMR_LINETO, &[7, 7]);

    // (description, points, path data, where the next line starts)
    let cases: [(&str, &[TypedPoint], &str, &str); 6] = [
        (
            "Lines from the current position",
            &[(10, 0, LINE), (10, 10, LINE)],
            "M 1 2 L 10 0 L 10 10",
            "10 10",
        ),
        (
            "A curve",
            &[
                (0, 0, MOVE),
                (1, 1, CURVE),
                (2, 2, CURVE),
                (3, 0, CURVE),
                (9, 9, LINE),
            ],
            "M 0 0 C 1 1 2 2 3 0 L 9 9",
            "9 9",
        ),
        (
            "Two figures, the last of which is closed",
            &[
                (0, 0, MOVE),
                (5, 0, LINE),
                (20, 20, MOVE),
                (30, 20, LINE),
                (30, 30, LINE | CLOSE),
            ],
            "M 0 0 L 5 0 M 20 20 L 30 20 L 30 30 Z",
            "30 30",
        ),
        (
            "A closed curve, continued from its start",
            &[
                (20, 20, MOVE),
                (1, 1, CURVE),
                (2, 2, CURVE),
                (3, 0, CURVE | CLOSE),
                (9, 9, LINE),
            ],
            "M 20 20 C 1 1 2 2 3 0 Z L 9 9",
            "9 9",
        ),
        (
            "A closed figure from the current position",
            &[(10, 0, LINE), (10, 10, LINE | CLOSE)],
            "M 1 2 L 10 0 L 10 10 Z",
            "10 10",
        ),
        ("Only a move", &[(20, 20, MOVE)], "", "20 20"),
    ];

    for (desc, points, data, start) in cases {
        for draw_record in poly_draw(points) {
            let records =
                vec![record(EMR_MOVETOEX, &[1, 2]), draw_record, line_to()];
            let mut expected = vec![data.to_owned()];
            expected.retain(|v| !v.is_empty());
            expected.push(format!("M {start} L 7 7"));

            assert_eq!(path_data(records), expected, "{desc}");
        }
    }
}

#[test]
fn typed_points_extend_a_path() {
    let points = [(5, 0, LINE), (20, 20, MOVE), (30, 20, LINE)];

    for draw_record in poly_draw(&points) {
        assert_eq!(
            path_data(stroked_path(&[
                record(EMR_MOVETOEX, &[1, 2]),
                draw_record,
                record(EMR_LINETO, &[7, 7]),
            ])),
            ["M 1 2 L 5 0 M 20 20 L 30 20 L 7 7"],
        );
    }
}

#[test]
fn a_path_continues_behind_typed_points() {
    let line = || record(EMR_LINETO, &[7, 7]);
    let close = || record(EMR_CLOSEFIGURE, &[]);
    let lines = [(5, 0, LINE), (5, 5, LINE)];
    let and_move = [(5, 0, LINE), (5, 5, LINE), (8, 8, MOVE), (9, 9, MOVE)];
    let closed = [(5, 0, LINE), (5, 5, LINE | CLOSE)];

    // (description, points, records behind them, path data)
    let cases = [
        ("Lines", &lines[..], vec![line()], "L 5 0 L 5 5 L 7 7"),
        ("The end of lines", &lines, vec![close()], "L 5 0 L 5 5 Z"),
        // The positions add nothing to the path.
        ("Positions", &and_move, vec![], "L 5 0 L 5 5"),
        (
            "The end of lines ahead of positions",
            &and_move,
            vec![close(), line()],
            "L 5 0 L 5 5 Z M 9 9 L 7 7",
        ),
        // The figure starts ahead of the typed points.
        (
            "A closed figure",
            &closed,
            vec![line()],
            "L 5 0 L 5 5 Z M 100 100 L 7 7",
        ),
        (
            "A closed figure and a position",
            &closed,
            vec![record(EMR_MOVETOEX, &[8, 8]), line()],
            "L 5 0 L 5 5 Z M 8 8 L 7 7",
        ),
        // The record fails at the point that makes no sense. What comes ahead
        // of it stays in the path, but the position moves back.
        (
            "An unknown type",
            &[(5, 0, LINE), (1, 1, MOVE | CLOSE), (2, 2, LINE)],
            vec![line()],
            "L 5 0 M 95 95 L 7 7",
        ),
        (
            "An unknown type behind a closed figure",
            &[(5, 0, LINE), (5, 5, LINE | CLOSE), (1, 1, 0)],
            vec![line()],
            "L 5 0 L 5 5 Z M 95 95 L 7 7",
        ),
        ("An unknown type alone", &[(1, 1, 9)], vec![line()], "L 7 7"),
        (
            "An unknown type behind a position",
            &[(8, 8, MOVE), (1, 1, 9)],
            vec![line()],
            "M 95 95 L 7 7",
        ),
        (
            "A type that is out of place",
            &[(5, 0, LINE), (1, 1, CLOSE)],
            vec![close(), line()],
            "L 5 0 Z M 95 95 L 7 7",
        ),
        (
            "A curve that is cut short",
            &[(8, 8, MOVE), (5, 0, LINE), (1, 1, CURVE), (2, 2, CURVE)],
            vec![line()],
            "M 8 8 L 5 0 M 95 95 L 7 7",
        ),
        (
            "A curve with a line in it",
            &[(1, 1, CURVE), (2, 2, CURVE), (3, 3, LINE)],
            vec![line()],
            "L 7 7",
        ),
    ];

    for (desc, points, behind, expected) in cases {
        for draw_record in poly_draw(points) {
            let mut records = vec![
                record(EMR_MOVETOEX, &[100, 100]),
                record(EMR_LINETO, &[95, 95]),
                draw_record,
            ];
            records.extend(behind.clone());

            assert_eq!(
                path_data(stroked_path(&records)),
                [format!("M 100 100 L 95 95 {expected}")],
                "{desc}",
            );
        }
    }
}

/// The path returns to the start of a figure that typed points close, but the
/// current position of the device context does not.
#[test]
fn the_position_behind_a_path_is_the_last_of_the_typed_points() {
    // (points, path data of the second path). The position does not change if
    // the record fails.
    let cases: [(&[TypedPoint], &str); 2] = [
        (&[(5, 0, LINE), (5, 5, LINE | CLOSE)], "M 5 5 L 8 8"),
        (&[(5, 0, LINE), (5, 5, LINE | CLOSE), (1, 1, CLOSE)], "M 95 95 L 8 8"),
    ];

    for (points, expected) in cases {
        for draw_record in poly_draw(points) {
            let mut records = stroked_path(&[
                record(EMR_MOVETOEX, &[100, 100]),
                record(EMR_LINETO, &[95, 95]),
                draw_record,
            ]);
            records.extend(stroked_path(&[record(EMR_LINETO, &[8, 8])]));
            records.push(record(EMR_LINETO, &[7, 7]));

            assert_eq!(path_data(records), [
                "M 100 100 L 95 95 L 5 0 L 5 5 Z",
                expected,
                "M 8 8 L 7 7",
            ],);
        }
    }
}

/// GDI draws nothing in this case, and the file is still valid.
#[test]
fn typed_points_that_make_no_sense_are_skipped() {
    let cases: [&[TypedPoint]; 6] = [
        &[],
        &[(5, 0, LINE), (1, 1, MOVE | CLOSE)],
        &[(5, 0, LINE), (1, 1, CURVE), (2, 2, CURVE)],
        &[(1, 1, CURVE), (2, 2, CURVE), (3, 3, LINE)],
        &[(1, 1, CURVE), (2, 2, CURVE | CLOSE), (3, 3, CURVE)],
        &[(5, 0, LINE), (1, 1, CLOSE)],
    ];

    for points in cases {
        for draw_record in poly_draw(points) {
            assert_eq!(
                path_data(vec![
                    draw_record,
                    record(EMR_LINETO, &[7, 7]),
                    // No path was left behind.
                    record(EMR_STROKEPATH, &[0, 0, 100, 100]),
                ]),
                ["M 0 0 L 7 7"],
                "{points:?}",
            );
        }
    }
}

#[test]
fn polygons_of_one_record_are_a_single_shape() {
    const DATA: &str = "M 0 0 L 90 0 L 0 90 Z M 10 10 L 40 10 L 10 40 Z";

    let corners = [(0, 0), (90, 0), (0, 90), (10, 10), (40, 10), (10, 40)];
    let head = [0, 0, 100, 100, 2, 6, 3, 3];
    let long = corners
        .iter()
        .flat_map(|v: &(i16, i16)| [v.0.into(), v.1.into()])
        .collect::<Vec<_>>();
    let short = corners.iter().map(|v| point_s(v.0, v.1)).collect::<Vec<_>>();

    for shape in [
        record(EMR_POLYPOLYGON, &[&head[..], &long].concat()),
        record(EMR_POLYPOLYGON16, &[&head[..], &short].concat()),
    ] {
        // The fill mode decides whether the inner polygon is a hole.
        for (mode, fill_rule) in [(1, "evenodd"), (2, "nonzero")] {
            let svg =
                draw(vec![record(EMR_SETPOLYFILLMODE, &[mode]), shape.clone()]);

            assert_eq!(attributes(&svg, "d"), [DATA], "{svg}");
            assert_eq!(attributes(&svg, "fill-rule"), [fill_rule], "{svg}");
            assert_eq!(attributes(&svg, "fill"), ["#FFFFFF"], "{svg}");
        }

        assert_eq!(path_data(stroked_path(&[shape])), [DATA]);
    }

    let single = [0, 0, 100, 100, 2, 3, 0, 3, 0, 0, 90, 0, 0, 90];
    let svg = draw(vec![record(EMR_POLYPOLYGON, &single)]);
    assert_eq!(attributes(&svg, "points"), ["0,0 90,0 0,90"], "{svg}");
}

#[test]
fn a_pixel_keeps_its_size() {
    let svg = draw(vec![
        set_world([10.0, 0.0, 0.0, 10.0, 5.0, 0.0]),
        record(EMR_SETPIXELV, &[3, 4, 0x0000_80FF]),
    ]);

    assert_eq!(area(&svg), ["35", "40", "1", "1"], "{svg}");
    assert_eq!(attributes(&svg, "fill"), ["#FF8000"], "{svg}");
    assert!(attributes(&svg, "stroke").is_empty(), "{svg}");
}

const SRCCOPY: i32 = 0x00CC_0020;

/// Transfers a DIB of 4 x 3 to 40 x 30 at (5, 6).
fn bit_blt(operation: i32) -> Vec<u8> {
    let mut params = vec![0, 0, 100, 100, 5, 6, 40, 30, operation, 0, 0];
    // The source is as large as the destination, so its 40 x 30 units are
    // scaled to the size of the DIB.
    params.extend(transform([0.1, 0.0, 0.0, 0.1, 0.0, 0.0]));
    params.extend([0, 0, 100, 40, 140, 48]);
    params.extend(dib_of_4_by_3(3));
    record(EMR_BITBLT, &params)
}

/// Transfers the part (x, y, width, height) of a DIB of 4 x 3 to 40 x 30 at
/// (5, 6).
fn stretch_blt(operation: i32, [x, y, cx, cy]: [i32; 4]) -> Vec<u8> {
    let mut params = vec![0, 0, 100, 100, 5, 6, 40, 30, operation, x, y];
    params.extend(transform([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]));
    params.extend([0, 0, 108, 40, 148, 48, cx, cy]);
    params.extend(dib_of_4_by_3(3));
    record(EMR_STRETCHBLT, &params)
}

#[test]
fn a_block_transfer_draws_its_source() {
    // (description, record, viewBox of the part)
    let cases = [
        ("EMR_BITBLT", bit_blt(SRCCOPY), None),
        ("EMR_STRETCHBLT", stretch_blt(SRCCOPY, [0, 0, 4, 3]), None),
        (
            "A part, whose rows count from the top",
            stretch_blt(SRCCOPY, [1, 0, 2, 1]),
            Some("1 0 2 1"),
        ),
        (
            "A part of the second row",
            stretch_blt(SRCCOPY, [1, 1, 2, 1]),
            Some("1 1 2 1"),
        ),
        // CAPTUREBLT and NOMIRRORBITMAP
        ("With flags", bit_blt(SRCCOPY | (0xC0 << 24)), None),
        ("With another code for the same index", bit_blt(SRCCOPY + 1), None),
        (
            "EMR_STRETCHBLT with flags",
            stretch_blt(SRCCOPY | (0xC0 << 24), [0, 0, 4, 3]),
            None,
        ),
        (
            "EMR_STRETCHDIBITS with flags",
            stretch_with(SRCCOPY | (0xC0 << 24), [0, 0, 4, 3], 3),
            None,
        ),
    ];

    for (desc, block, expected) in cases {
        let svg = draw(vec![block]);

        assert_eq!(svg.matches("<image").count(), 1, "{desc}: {svg}");
        assert_eq!(
            attributes(&svg, "viewBox").get(1).copied(),
            expected,
            "{desc}: {svg}",
        );
        assert!(svg.contains(r#"width="40" x="5" y="6""#), "{desc}: {svg}");

        if expected.is_none() {
            assert_eq!(area(&svg), ["5", "6", "40", "30"], "{desc}: {svg}");
        }
    }

    let svg = draw(vec![stretch_blt(SRCCOPY, [3, 0, -4, 3])]);
    assert_eq!(attributes(&svg, "viewBox").len(), 1, "{svg}");
    assert_eq!(
        attributes(&svg, "transform"),
        ["matrix(-1 0 0 1 45 6)"],
        "{svg}",
    );

    // The source of EMR_BITBLT has the size of the destination.
    let mut params = vec![0, 0, 100, 100, 5, 6, 2, 1, SRCCOPY, 1, 1];
    params.extend(transform([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]));
    params.extend([0, 0, 100, 40, 140, 48]);
    params.extend(dib_of_4_by_3(3));
    let svg = draw(vec![record(EMR_BITBLT, &params)]);
    assert_eq!(attributes(&svg, "viewBox")[1..], ["1 1 2 1"], "{svg}");

    // The last column is left out when the others shrink to a single one.
    let mut params = vec![0, 0, 100, 100, 5, 6, 1, 30, SRCCOPY, 0, 0];
    params.extend(transform([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]));
    params.extend([0, 0, 108, 40, 148, 48, 4, 3]);
    params.extend(dib_of_4_by_3(3));
    let svg = draw(vec![record(EMR_STRETCHBLT, &params)]);
    assert_eq!(attributes(&svg, "viewBox")[1..], ["0 0 3 3"], "{svg}");
}

#[test]
fn bitmaps_can_refer_to_the_palette_without_a_color_table() {
    const DIB_PAL_INDICES: i32 = 2;
    // A 2 x 1 DIB with 1 bit per pixel.
    const DIB: [i32; 11] = [40, 2, 1, 1 | (1 << 16), 0, 0, 0, 0, 0, 0, 0x40];

    let bounds = [0, 0, 100, 100];
    let same = transform([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    for (desc, record_type, fields) in [
        (
            "EMR_BITBLT",
            EMR_BITBLT,
            [&[5, 6, 2, 1, SRCCOPY, 0, 0][..], &same, &[
                0,
                DIB_PAL_INDICES,
                100,
                40,
                140,
                4,
            ]]
            .concat(),
        ),
        (
            "EMR_STRETCHBLT",
            EMR_STRETCHBLT,
            [&[5, 6, 2, 1, SRCCOPY, 0, 0][..], &same, &[
                0,
                DIB_PAL_INDICES,
                108,
                40,
                148,
                4,
                2,
                1,
            ]]
            .concat(),
        ),
        ("EMR_STRETCHDIBITS", EMR_STRETCHDIBITS, vec![
            5,
            6,
            0,
            0,
            2,
            1,
            80,
            40,
            120,
            4,
            DIB_PAL_INDICES,
            SRCCOPY,
            2,
            1,
        ]),
        ("EMR_SETDIBITSTODEVICE", EMR_SETDIBITSTODEVICE, vec![
            5,
            6,
            0,
            0,
            2,
            1,
            76,
            40,
            116,
            4,
            DIB_PAL_INDICES,
            0,
            1,
        ]),
        (
            "EMR_TRANSPARENTBLT",
            EMR_TRANSPARENTBLT,
            [&[5, 6, 2, 1, 0, 0, 0][..], &same, &[
                0,
                DIB_PAL_INDICES,
                108,
                40,
                148,
                4,
                2,
                1,
            ]]
            .concat(),
        ),
    ] {
        let params = [&bounds[..], &fields, &DIB].concat();
        let svg = draw(vec![record(record_type, &params)]);

        assert_eq!(svg.matches("<image").count(), 1, "{desc}: {svg}");
    }
}

#[test]
fn raster_operations_blend_the_source_with_the_drawing() {
    const INVERSION: &str = concat!(
        "<feComponentTransfer>",
        r#"<feFuncR tableValues="1 0" type="table"></feFuncR>"#,
        r#"<feFuncG tableValues="1 0" type="table"></feFuncG>"#,
        r#"<feFuncB tableValues="1 0" type="table"></feFuncB>"#,
        "</feComponentTransfer>",
    );

    // (operation, blend mode, whether the source is inverted)
    let cases = [
        (SRCCOPY, None, false),
        (0x0033_0008, None, true), // NOTSRCCOPY
        (0x0088_00C6, Some("multiply"), false), // SRCAND
        (0x00EE_0086, Some("screen"), false), // SRCPAINT
        (0x0066_0046, Some("difference"), false), // SRCINVERT
        (0x00BB_0226, Some("screen"), true), // MERGEPAINT
    ];

    let blocks = |operation: i32| {
        [
            ("EMR_BITBLT", bit_blt(operation)),
            ("EMR_STRETCHDIBITS", stretch_with(operation, [0, 0, 4, 3], 3)),
        ]
    };

    for (operation, mode, is_inverted) in cases {
        let styles = mode.map(|v| {
            [
                format!("mix-blend-mode: {v};"),
                // Smoothing would blur the edges of a mask.
                "image-rendering: pixelated;".to_owned(),
            ]
        });

        for (name, block) in blocks(operation) {
            let svg = draw(vec![block]);
            let desc = format!("{name}, {operation:#X}: {svg}");

            assert_eq!(svg.matches("<image").count(), 1, "{desc}");
            assert_eq!(
                attributes(&svg, "style"),
                styles.iter().flatten().collect::<Vec<_>>(),
                "{desc}",
            );
            assert_eq!(
                attributes(&svg, "filter"),
                svg.split("<filter")
                    .skip(1)
                    .map(|rest| format!("url(#{})", attributes(rest, "id")[0]))
                    .collect::<Vec<_>>(),
                "{desc}",
            );
            assert_eq!(
                attributes(&svg, "color-interpolation-filters"),
                vec!["sRGB"; usize::from(is_inverted)],
                "{desc}",
            );
            // One for each of red, green and blue.
            assert_eq!(
                attributes(&svg, "tableValues"),
                vec!["1 0"; if is_inverted { 3 } else { 0 }],
                "{desc}",
            );
            assert_eq!(svg.contains(INVERSION), is_inverted, "{desc}");
        }
    }

    // SRCERASE has no counterpart in SVG.
    for (name, block) in blocks(0x0044_0328) {
        let svg = draw(vec![block]);
        assert!(!svg.contains("<image"), "{name}: {svg}");
    }
}

#[test]
fn blended_colors_are_combined_with_white_paper() {
    // (operation, whether the result depends on what is below)
    let cases = [
        (SRCCOPY, false),
        (0x0088_00C6, false), // SRCAND
        (0x00EE_0086, true),  // SRCPAINT
        (0x0066_0046, true),  // SRCINVERT
        (0x00BB_0226, true),  // MERGEPAINT
    ];

    for (operation, has_paper) in cases {
        let svg = draw(vec![
            record(EMR_RECTANGLE, &[0, 0, 9, 9]),
            stretch_with(operation, [0, 0, 4, 3], 3),
        ]);
        let first = svg.split("<rect").nth(1).unwrap();

        assert_eq!(
            svg.matches("<rect").count(),
            1 + usize::from(has_paper),
            "{operation:#X}: {svg}",
        );
        // The paper is below what was drawn before.
        assert_eq!(
            first.starts_with(
                r##" fill="#FFFFFF" height="30" stroke="none" width="40" x="5" y="6">"##
            ),
            has_paper,
            "{operation:#X}: {svg}",
        );
    }

    let svg = draw(vec![
        record(EMR_INTERSECTCLIPRECT, &[10, 10, 20, 20]),
        stretch_with(0x00EE_0086, [0, 0, 4, 3], 3),
    ]);
    let clips = attributes(&svg, "clip-path");
    assert_eq!(clips.len(), 2, "{svg}");
    assert_eq!(clips[0], clips[1], "{svg}");
}

#[test]
fn a_blended_part_of_a_dib_counts_its_rows_from_the_bottom() {
    const SRCAND: i32 = 0x0088_00C6;

    // (description, record, viewBox of the part)
    let cases = [
        ("Bottom up", stretch_with(SRCAND, [1, 0, 2, 1], 3), "1 2 2 1"),
        ("Top down", stretch_with(SRCAND, [1, 0, 2, 1], -3), "1 0 2 1"),
        ("EMR_STRETCHBLT", stretch_blt(SRCAND, [1, 0, 2, 1]), "1 0 2 1"),
    ];

    for (desc, block, expected) in cases {
        let svg = draw(vec![block]);

        assert_eq!(attributes(&svg, "viewBox")[1], expected, "{desc}: {svg}");
        assert!(svg.contains("mix-blend-mode: multiply;"), "{desc}: {svg}");
    }

    let svg = draw(vec![stretch_with(SRCAND, [3, 0, -4, 3], 3)]);
    assert_eq!(attributes(&svg, "viewBox").len(), 1, "{svg}");
    assert_eq!(
        attributes(&svg, "transform"),
        ["matrix(-1 0 0 1 45 6)"],
        "{svg}",
    );
}

#[test]
fn a_block_transfer_does_not_need_a_source() {
    const PATCOPY: i32 = 0x00F0_0021;
    const BLACKNESS: i32 = 0x0000_0042;
    const WHITENESS: i32 = 0x00FF_0062;
    const GRAY_BRUSH: i32 = i32::MIN + 2;

    let svg = draw(vec![
        record(EMR_SELECTOBJECT, &[GRAY_BRUSH]),
        stretch_with(PATCOPY, [0, 0, 4, 3], 3),
    ]);
    assert_eq!(attributes(&svg, "fill"), ["#808080"], "{svg}");

    for (operation, expected) in [
        (PATCOPY, Some("#FFFFFF")),
        (BLACKNESS, Some("#000000")),
        (WHITENESS, Some("#FFFFFF")),
        (SRCCOPY, None),
    ] {
        let block = |length: usize| {
            let mut params = vec![0, 0, 100, 100, 5, 6, 40, 30, operation];
            params.resize(length, 0);
            params
        };
        let mut stretch = vec![0, 0, 100, 100, 5, 6];
        stretch.extend([0; 9]); // xSrc to UsageSrc
        stretch.extend([operation, 40, 30]);

        for (record_type, params) in [
            (EMR_BITBLT, block(23)),
            (EMR_STRETCHBLT, block(25)),
            (EMR_STRETCHDIBITS, stretch),
        ] {
            let svg = draw(vec![record(record_type, &params)]);

            assert_eq!(
                attributes(&svg, "fill"),
                expected.into_iter().collect::<Vec<_>>(),
                "{record_type:#X}, {operation:#X}: {svg}",
            );
            assert!(!svg.contains("<image"), "{svg}");
        }
    }
}

#[test]
fn a_scaled_source_is_not_cut_short() {
    // One pixel of the DIB for 41 units. The product is slightly less than
    // one in the precision of the transform.
    let scale = 1.0 / 41.0;

    // (horizontal scale, vertical scale, offset, expected viewBox of the
    // part)
    let cases = [
        (scale, scale, [0.0, 0.0], Some("0 0 1 1")),
        (scale, scale, [2.0, 1.0], Some("2 1 1 1")),
        // Halves are rounded up, also negative ones.
        (1.0, 1.0, [-0.5, -1.5], Some("0 -1 41 41")),
        (1.0, 1.0, [-0.75, -1.75], Some("-1 -2 41 41")),
        // Nothing is left of less than half a pixel.
        (0.01, scale, [0.0, 0.0], None),
        (scale, 0.01, [0.0, 0.0], None),
    ];

    for (m11, m22, [dx, dy], view_box) in cases {
        let mut params = vec![0, 0, 100, 100, 5, 6, 41, 41, SRCCOPY, 0, 0];
        params.extend(transform([m11, 0.0, 0.0, m22, dx, dy]));
        params.extend([0, 0, 100, 40, 140, 48]);
        params.extend(dib_of_4_by_3(3));
        let svg = draw(vec![record(EMR_BITBLT, &params)]);
        let desc = format!("{m11} x {m22} at {dx}, {dy}: {svg}");

        assert_eq!(
            attributes(&svg, "viewBox").get(1).copied(),
            view_box,
            "{desc}",
        );
        assert_eq!(svg.contains("<image"), view_box.is_some(), "{desc}");
    }
}

#[test]
fn the_transform_of_a_source_can_mirror_it() {
    const BMI: [i32; 10] = [40, 2, 1, 1 | (32 << 16), 0, 0, 0, 0, 0, 0];

    // Draws a part of a DIB of 4 x 3.
    let stretch = |destination: [i32; 4], xform, source: [i32; 4]| {
        let [x, y, cx, cy] = source;
        let mut params = vec![0, 0, 100, 100];
        params.extend(destination);
        params.extend([SRCCOPY, x, y]);
        params.extend(transform(xform));
        params.extend([0, 0, 108, 40, 148, 48, cx, cy]);
        params.extend(dib_of_4_by_3(3));
        record(EMR_STRETCHBLT, &params)
    };
    let over = |xform, source| stretch([5, 6, 40, 30], xform, source);
    // The first unit is the last pixel.
    let mirrored_x = [-1.0, 0.0, 0.0, 1.0, 3.0, 0.0];
    let mirrored_y = [1.0, 0.0, 0.0, -1.0, 0.0, 2.0];
    let y_up = |transfer| {
        vec![
            record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
            record(EMR_SETWINDOWEXTEX, &[100, -100]),
            record(EMR_SETVIEWPORTEXTEX, &[100, 100]),
            record(EMR_SETVIEWPORTORGEX, &[0, 100]),
            transfer,
        ]
    };

    // (description, records, viewBox of the part, transform)
    let cases = [
        (
            "Along x",
            vec![over(mirrored_x, [0, 0, 4, 3])],
            None,
            Some("matrix(-1 0 0 1 45 6)"),
        ),
        (
            "Along y",
            vec![over(mirrored_y, [0, 0, 4, 3])],
            None,
            Some("matrix(1 0 0 -1 5 36)"),
        ),
        (
            "A part",
            vec![over(mirrored_x, [0, 0, 2, 1])],
            Some("2 0 2 1"),
            Some("matrix(-1 0 0 1 45 6)"),
        ),
        (
            "Ignored, as it shears along y",
            vec![over([-1.0, 1.0, 0.0, -1.0, 9.0, 9.0], [1, 0, 2, 1])],
            Some("1 0 2 1"),
            None,
        ),
        (
            "Ignored, as it shears along x",
            vec![over([-1.0, 0.0, 1.0, -1.0, 9.0, 9.0], [1, 0, 2, 1])],
            Some("1 0 2 1"),
            None,
        ),
        (
            "Mirrored back by the largest width",
            vec![over([-1.0, 0.0, 0.0, 1.0, 0.0, 0.0], [0, 0, i32::MIN, 3])],
            Some("0 0 2147483647 3"),
            None,
        ),
        (
            "Mirrored back by the largest height",
            vec![over([1.0, 0.0, 0.0, -1.0, 0.0, 0.0], [0, 0, 4, i32::MIN])],
            Some("0 0 4 2147483647"),
            None,
        ),
        (
            "Mirrored back by the size",
            vec![over([1.0, 0.0, 0.0, -1.0, 0.0, 3.0], [0, 3, 4, -3])],
            None,
            None,
        ),
        (
            "Mirrored back by the y axis of the destination",
            y_up(stretch([5, 65, 40, 30], mirrored_y, [0, 0, 4, 3])),
            None,
            None,
        ),
        (
            "All y axes pointing up",
            y_up(stretch([5, 94, 40, -30], [1.0, 0.0, 0.0, -1.0, 0.0, 0.0], [
                0, 0, 4, -3,
            ])),
            None,
            None,
        ),
        (
            "EMR_TRANSPARENTBLT",
            vec![transparent_over(
                0x0003_0201,
                [40, 30],
                &BMI,
                &[0x0001_0203, 0],
                [-1, 0, 2, 1],
                -1.0,
            )],
            Some("0 0 2 1"),
            Some("matrix(-1 0 0 -1 45 36)"),
        ),
    ];

    for (desc, records, view_box, transform) in cases {
        let svg = draw(records);

        assert_eq!(
            attributes(&svg, "viewBox").get(1).copied(),
            view_box,
            "{desc}: {svg}",
        );
        assert_eq!(
            attributes(&svg, "transform"),
            transform.into_iter().collect::<Vec<_>>(),
            "{desc}: {svg}",
        );

        if transform.is_none() && view_box.is_none() {
            assert_eq!(area(&svg), ["5", "6", "40", "30"], "{desc}: {svg}");
        }
    }
}

#[test]
fn a_source_at_the_end_of_the_coordinates_is_not_drawn() {
    const BMI: [i32; 10] = [40, 2, 1, 1 | (32 << 16), 0, 0, 0, 0, 0, 0];
    const MAX: i32 = i32::MAX;
    const MIN: i32 = i32::MIN;

    let stretch = |source| stretch_blt(SRCCOPY, source);
    let scans = |source| copy_scans(source, 3, (0, 3));

    // Nothing of these sources lies in the bitmap.
    for (desc, transfer) in [
        ("EMR_STRETCHBLT, x", stretch([MAX, 0, 4, 3])),
        ("EMR_STRETCHBLT, y", stretch([0, MAX, 4, 3])),
        ("EMR_STRETCHBLT, mirrored", stretch([MIN, 0, -4, 3])),
        ("EMR_STRETCHDIBITS, x", stretch_part([MAX, 0, 4, 3], 3)),
        ("EMR_STRETCHDIBITS, y", stretch_part([0, MIN, 4, 3], 3)),
        ("EMR_TRANSPARENTBLT", transparent(&BMI, &[0, 0], [MAX, 0, 2, 1])),
        ("EMR_SETDIBITSTODEVICE, x", scans([MAX, 0, 4, 3])),
        ("EMR_SETDIBITSTODEVICE, y", scans([0, MAX, 4, 3])),
        ("EMR_SETDIBITSTODEVICE, from the bottom", scans([0, MIN, 4, 3])),
    ] {
        let svg = draw(vec![transfer]);

        assert!(!svg.contains("<image"), "{desc}: {svg}");
    }
}

#[test]
fn what_belongs_to_a_mirrored_transfer_moves_with_it() {
    const PATINVERT: i32 = 0x005A_0049;
    const SRCAND: i32 = 0x0088_00C6;
    const SRCPAINT: i32 = 0x00EE_0086;
    const GRAY_BRUSH: i32 = i32::MIN + 2;
    const DESTINATION: [i32; 4] = [5, 6, 40, 30];

    let y_up = [
        record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
        record(EMR_SETWINDOWEXTEX, &[100, -100]),
        record(EMR_SETVIEWPORTEXTEX, &[100, 100]),
        record(EMR_SETVIEWPORTORGEX, &[0, 100]),
    ];
    let inversion =
        [record(EMR_SELECTOBJECT, &[GRAY_BRUSH]), pattern_blt(PATINVERT)];

    // (description, records in front of the transfer, operation, color of
    // the rectangle that is drawn in addition to the bitmap)
    let cases = [
        ("The white paper", &[][..], SRCPAINT, "#FFFFFF"),
        ("The mask of an inversion", &inversion, SRCAND, "#808080"),
    ];

    for (desc, setup, operation, fill) in cases {
        let transfer = two_pixels(operation, DESTINATION, [0, 0x00FF_FFFF]);
        let svg = draw([&y_up, setup, &[transfer]].concat());
        let rect = svg.split("<rect").nth(1).unwrap().split('>').next();
        let rect = rect.unwrap();

        // The bitmap runs from y = 95 upwards.
        assert_eq!(
            attributes(&svg, "transform"),
            ["matrix(1 0 0 -1 5 95)"],
            "{desc}: {svg}",
        );
        assert!(
            rect.contains(&format!(r#"fill="{fill}" height="30""#)),
            "{desc}: {svg}",
        );
        assert!(rect.ends_with(r#"width="40" x="5" y="65""#), "{desc}: {svg}",);
    }
}

#[test]
fn what_belongs_to_a_turned_transfer_turns_with_it() {
    const PATINVERT: i32 = 0x005A_0049;
    const SRCAND: i32 = 0x0088_00C6;
    const SRCPAINT: i32 = 0x00EE_0086;
    const GRAY_BRUSH: i32 = i32::MIN + 2;

    let turn = [set_world(ROTATION)];
    let inversion =
        [record(EMR_SELECTOBJECT, &[GRAY_BRUSH]), pattern_blt(PATINVERT)];

    // (description, records in front of the transfer, operation, color of
    // the polygon that is drawn in addition to the bitmap)
    let cases = [
        ("The white paper", &[][..], SRCPAINT, "#FFFFFF"),
        ("The mask of an inversion", &inversion, SRCAND, "#808080"),
    ];

    for (desc, setup, operation, fill) in cases {
        let transfer = two_pixels(operation, [5, 6, 40, 30], [0, 0x00FF_FFFF]);
        let svg = draw([&turn, setup, &[transfer]].concat());

        assert_eq!(
            attributes(&svg, "points"),
            ["-2,8 22,40 -2,58 -26,26"],
            "{desc}: {svg}",
        );
        assert_eq!(attributes(&svg, "fill"), [fill], "{desc}: {svg}");
    }
}

/// A transform that is made of sines and cosines keeps a rest of a rotation.
#[test]
fn a_rest_of_a_rotation_does_not_turn_a_transfer() {
    const REST: f32 = 1.0e-7;
    const SRCPAINT: i32 = 0x00EE_0086;

    // Copies the first row of a DIB that is stored from the top.
    let mut params = vec![0, 0, 100, 100, 5, 6, 0, 0, 4, 1];
    params.extend([80, 40, 120, 48, 0, SRCCOPY, 4, 1]);
    params.extend(dib_of_4_by_3(-3));
    let copy = record(EMR_STRETCHDIBITS, &params);

    for rest in [0.0, REST, -REST] {
        let svg = draw(vec![
            set_world([1.0, rest, -rest, 1.0, 0.0, 0.0]),
            copy.clone(),
        ]);

        assert_eq!(
            attributes(&svg, "viewBox")[1..],
            ["0 0 4 1"],
            "{rest}: {svg}",
        );
    }

    let half_turn = [-1.0, REST, REST, -1.0, 100.0, 100.0];
    let svg = draw(vec![
        set_world(half_turn),
        stretch_with(SRCPAINT, [0, 0, 4, 3], 3),
    ]);
    let transform = attributes(&svg, "transform")[0];
    assert!(transform.ends_with(" 96 95)"), "{svg}");

    // (transform, position, corners of the white paper, which moves along
    // with the bitmap)
    let cases = [
        (half_turn, [5, 6], "96,95 56,95 56,65 96,65"),
        ([-1.0, REST, REST, 1.0, 100.0, 0.0], [5, 6], "96,6 56,6 56,36 96,36"),
        ([1.0, REST, REST, -1.0, 0.0, 100.0], [5, 6], "5,95 45,95 45,65 5,65"),
        // The coordinates end here.
        (
            [-1.0, 1.0e-12, 1.0e-12, -1.0, 0.0, 0.0],
            [i32::MIN; 2],
            "2147483647,2147483647 2147483609,2147483647 \
             2147483609,2147483619 2147483647,2147483619",
        ),
    ];

    for (xform, [x, y], points) in cases {
        let svg = draw(vec![
            set_world(xform),
            two_pixels(SRCPAINT, [x, y, 40, 30], [0, 0x00FF_FFFF]),
        ]);

        assert_eq!(attributes(&svg, "points"), [points], "{xform:?}: {svg}");
    }
}

/// Copies `source` (x, y, width, height) of a DIB of 4 x 3 to (5, 6), when
/// the record contains `count` scan lines from `first` on.
fn copy_scans(
    source: [i32; 4],
    height: i32,
    (first, count): (i32, i32),
) -> Vec<u8> {
    let mut params = vec![0, 0, 100, 100, 5, 6];
    params.extend(source);
    params.extend([76, 40, 116, 16 * count, 0, first, count]);
    params.extend(dib_of_4_by_3(height));
    record(EMR_SETDIBITSTODEVICE, &params)
}

#[test]
fn pixels_that_are_set_on_the_device_are_not_scaled() {
    let mapping = || {
        vec![
            record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
            record(EMR_SETWINDOWEXTEX, &[50, -50]),
            record(EMR_SETVIEWPORTORGEX, &[0, 100]),
        ]
    };

    for (desc, mut records, expected) in [
        ("Without a mapping", vec![], ["5", "6", "4", "3"]),
        ("Scaled, y axis pointing up", mapping(), ["10", "88", "4", "3"]),
    ] {
        records.push(copy_scans([0, 0, 4, 3], 3, (0, 3)));
        let svg = draw(records);

        assert_eq!(area(&svg), expected, "{desc}: {svg}");
        assert!(!svg.contains("transform"), "{desc}: {svg}");
    }
}

#[test]
fn scan_lines_keep_their_place_in_the_bitmap() {
    // (description, record, viewBox of the part, y and height of the image)
    let cases = [
        ("A part", copy_scans([1, 0, 2, 1], 3, (0, 3)), "1 2 2 1", None),
        (
            "A part of the highest row",
            copy_scans([1, 2, 2, 1], 3, (0, 3)),
            "1 0 2 1",
            None,
        ),
        ("One pixel", copy_scans([1, 0, 1, 1], 3, (0, 3)), "1 2 1 1", None),
        (
            "The lowest row",
            copy_scans([0, 0, 4, 3], 3, (0, 1)),
            "0 0 4 3",
            Some(["2", "1"]),
        ),
        (
            "The upper rows",
            copy_scans([0, 0, 4, 3], 3, (1, 2)),
            "0 0 4 3",
            Some(["0", "2"]),
        ),
        (
            "Top down",
            copy_scans([0, 0, 4, 3], -3, (1, 2)),
            "0 0 4 3",
            Some(["0", "2"]),
        ),
        (
            "The lowest row, top down",
            copy_scans([0, 0, 4, 3], -3, (0, 1)),
            "0 0 4 3",
            Some(["2", "1"]),
        ),
        (
            "A part, top down",
            copy_scans([1, 0, 2, 1], -3, (0, 3)),
            "1 2 2 1",
            None,
        ),
        (
            "Too many",
            copy_scans([0, 0, 4, 3], 3, (2, 3)),
            "0 0 4 3",
            Some(["0", "1"]),
        ),
        (
            // The first rows lie above the bitmap.
            "Too many, top down",
            copy_scans([0, 0, 4, 3], -3, (2, 3)),
            "0 0 4 3",
            Some(["-2", "3"]),
        ),
    ];

    for (desc, scans, view_box, band) in cases {
        let svg = draw(vec![scans]);
        assert_eq!(attributes(&svg, "viewBox")[1], view_box, "{desc}: {svg}");

        if let Some([y, height]) = band {
            let image = svg.split("<image").nth(1).unwrap();

            assert_eq!(attributes(image, "y")[0], y, "{desc}: {svg}");
            assert!(
                image.starts_with(&format!(r#" height="{height}""#)),
                "{desc}: {svg}",
            );
        }
    }

    for (desc, scans) in [
        ("No scan lines", copy_scans([0, 0, 4, 3], 3, (0, 0))),
        ("Past the bitmap", copy_scans([0, 0, 4, 3], 3, (3, 1))),
        ("Far past the bitmap", copy_scans([0, 0, 4, 3], 3, (4, 1))),
        ("Past any bitmap", copy_scans([0, 0, 4, 3], 3, (-1, 1))),
        ("No area", copy_scans([0, 0, 0, 3], 3, (0, 3))),
        ("Negative width", copy_scans([0, 0, -4, 3], 3, (0, 3))),
        ("Negative height", copy_scans([0, 0, 4, -3], 3, (0, 3))),
    ] {
        assert!(!draw(vec![scans]).contains("<image"), "{desc}");
    }
}

#[test]
fn a_run_length_encoded_bitmap_is_not_split_into_scan_lines() {
    // Three rows of four equal pixels, and the end of the bitmap.
    const PIXELS: [i32; 4] = [0x0000_0004, 0x0000_0104, 0x0000_0004, 0x0100];

    // (StartScan, cScans, whether the bitmap is drawn)
    let cases =
        [(0, 3, true), (1, 3, true), (1, 1, true), (3, 1, true), (0, 0, false)];

    for (first, count, is_drawn) in cases {
        let mut params = vec![0, 0, 100, 100, 5, 6, 0, 0, 4, 3];
        params.extend([76, 48, 124, 16, 0, first, count]);
        params.extend([40, 4, 3, 1 | (8 << 16), 1, 16, 0, 0, 2, 0]);
        params.extend([0x00FF_0000, 0x0000_00FF]);
        params.extend(PIXELS);
        let svg = draw(vec![record(EMR_SETDIBITSTODEVICE, &params)]);
        let desc = format!("{count} from {first}: {svg}");

        assert_eq!(svg.contains("<image"), is_drawn, "{desc}");

        if is_drawn {
            let bitmap = decode_bitmap(attributes(&svg, "href")[0]);

            assert_eq!(area(&svg), ["5", "6", "4", "3"], "{desc}");
            assert_eq!(attributes(&svg, "viewBox").len(), 1, "{desc}");
            assert_eq!(bitmap[22..26], 3_i32.to_le_bytes(), "{desc}");
        }
    }
}

#[test]
fn a_band_of_scan_lines_is_a_bitmap_of_its_own() {
    // V4 and V5 extend the header by 17 and 21 fields. The first of them are
    // the masks, and the fifth is the color space sRGB.
    let extended = |size: i32, height: i32, fields: usize| {
        let mut header = vec![size, 4, height, 1 | (32 << 16)];
        header.resize(10, 0);
        header.extend([0x00FF_0000, 0xFF00, 0xFF, 0, 0x7352_4742]);
        header.resize(10 + fields, 0);

        if size == 124 {
            header[27] = 4; // Intent
        }

        header
    };
    let info = |height: i32| dib_of_4_by_3(height)[..10].to_vec();

    // (description, header, offset of the height in the BMP file, its bytes)
    let cases = [
        ("Bottom up", info(3), 22, 2_i32.to_le_bytes().to_vec()),
        ("Top down", info(-3), 22, (-2_i32).to_le_bytes().to_vec()),
        ("V4", extended(108, 3, 17), 22, 2_i32.to_le_bytes().to_vec()),
        ("V4, top down", extended(108, -3, 17), 22, {
            (-2_i32).to_le_bytes().to_vec()
        }),
        ("V5", extended(124, 3, 21), 22, 2_i32.to_le_bytes().to_vec()),
        ("Core", vec![12, 4 | (3 << 16), 1 | (24 << 16)], 20, {
            2_u16.to_le_bytes().to_vec()
        }),
    ];

    for (desc, header, offset, expected) in cases {
        let size = i32::try_from(4 * header.len()).unwrap();
        let mut params = vec![0, 0, 100, 100, 5, 6, 0, 0, 4, 3];
        params.extend([76, size, 76 + size, 32, 0, 0, 2]);
        params.extend(header);
        params.extend([0x0080_0000; 8]);
        let svg = draw(vec![record(EMR_SETDIBITSTODEVICE, &params)]);
        let bitmap = decode_bitmap(attributes(&svg, "href")[0]);

        assert_eq!(
            bitmap[offset..][..expected.len()],
            expected,
            "{desc}: {svg}",
        );
    }

    // More scan lines than the DIB is high are no band: the whole DIB is
    // drawn, without the additional line.
    for height in [3, -3] {
        let mut params = vec![0, 0, 100, 100, 5, 6, 0, 0, 4, 3];
        params.extend([76, 40, 116, 64, 0, 0, 4]);
        params.extend(info(height));
        params.extend([0x0080_0000; 16]);
        let svg = draw(vec![record(EMR_SETDIBITSTODEVICE, &params)]);
        let bitmap = decode_bitmap(attributes(&svg, "href")[0]);

        assert_eq!(bitmap[22..26], height.to_le_bytes(), "{height}: {svg}");
        assert_eq!(attributes(&svg, "viewBox").len(), 1, "{height}: {svg}");
        assert_eq!(area(&svg), ["5", "6", "4", "3"], "{height}: {svg}");
    }
}

/// Draws a DIB, given by its header with the colors and its pixels, without
/// the pixels in the color 0x00030201.
fn transparent(bmi: &[i32], bits: &[i32], source: [i32; 4]) -> Vec<u8> {
    transparent_over(0x0003_0201, [40, 30], bmi, bits, source, 1.0)
}

/// Draws a DIB like `transparent`, but without the pixels in `color`, over
/// an area of `destination` at (5, 6).
/// The coordinates of `source` are scaled by `scale`.
fn transparent_over(
    color: i32,
    destination: [i32; 2],
    bmi: &[i32],
    bits: &[i32],
    source: [i32; 4],
    scale: f32,
) -> Vec<u8> {
    let size = |v: &[i32]| i32::try_from(v.len() * 4).unwrap();
    let [x, y, cx, cy] = source;
    let mut params = vec![0, 0, 100, 100, 5, 6];
    params.extend(destination);
    params.extend([color, x, y]);
    params.extend(transform([scale, 0.0, 0.0, scale, 0.0, 0.0]));
    params.extend([0, 0, 108, size(bmi), 108 + size(bmi), size(bits), cx, cy]);
    params.extend(bmi);
    params.extend(bits);
    record(EMR_TRANSPARENTBLT, &params)
}

/// Decodes a data URL of a BMP file.
fn decode_bitmap(url: &str) -> Vec<u8> {
    const ALPHABET: &[u8] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    let encoded = url.split(',').nth(1).expect("not a data URL");
    let mut bytes = vec![];
    let (mut buffer, mut bits) = (0_u32, 0);

    for c in encoded.trim_end_matches('=').bytes() {
        let value = ALPHABET.iter().position(|v| *v == c).unwrap();
        buffer = (buffer << 6) | u32::try_from(value).unwrap();
        bits += 6;

        if bits >= 8 {
            bits -= 8;
            bytes.push(u8::try_from((buffer >> bits) & 0xFF).unwrap());
        }
    }

    bytes
}

#[test]
fn a_transparent_bitmap_is_placed_by_its_two_rectangles() {
    const BMI: [i32; 10] = [40, 2, 1, 1 | (32 << 16), 0, 0, 0, 0, 0, 0];
    const BITS: [i32; 2] = [0x0001_0203, 0x00FF_0000];

    // (description, size of the destination, source, its scale, expected
    // viewBox of the part)
    let cases = [
        // A negative size does not mirror the bitmap.
        ("Negative width", [-40, 30], [0, 0, 2, 1], 1.0, None),
        ("Negative height", [40, -30], [0, 0, 2, 1], 1.0, None),
        ("Negative width of the source", [40, 30], [2, 0, -2, 1], 1.0, None),
        ("Negative height of the source", [40, 30], [0, 1, 2, -1], 1.0, None),
        ("Negative in both", [-40, 30], [2, 0, -2, 1], 1.0, None),
        ("Scaled", [40, 30], [2, 0, 2, 2], 0.5, Some("1 0 1 1")),
        ("Scaled to nothing", [40, 30], [0, 0, 2, 1], 0.2, None),
        ("The whole bitmap", [40, 30], [0; 4], 1.0, Some("0 0 2 1")),
        ("One column", [1, 30], [0, 0, 2, 1], 1.0, Some("0 0 1 1")),
        ("No width", [0, 30], [0, 0, 2, 1], 1.0, None),
        ("No height", [40, 0], [0, 0, 2, 1], 1.0, None),
    ];

    for (desc, size, source, scale, view_box) in cases {
        let svg = draw(vec![transparent_over(
            0x0003_0201,
            size,
            &BMI,
            &BITS,
            source,
            scale,
        )]);

        assert_eq!(
            attributes(&svg, "viewBox").get(1).copied(),
            view_box,
            "{desc}: {svg}",
        );
        assert!(attributes(&svg, "transform").is_empty(), "{desc}: {svg}");

        if view_box.is_some() {
            // One of the image and one of the element around it, which both
            // fill their area.
            assert_eq!(
                attributes(&svg, "preserveAspectRatio"),
                ["none"; 2],
                "{desc}: {svg}",
            );
        }
    }

    // The transform still can.
    let svg = draw(vec![
        record(EMR_SETMAPMODE, &[MM_ANISOTROPIC]),
        record(EMR_SETWINDOWEXTEX, &[100, -100]),
        record(EMR_SETVIEWPORTEXTEX, &[100, 100]),
        record(EMR_SETVIEWPORTORGEX, &[0, 100]),
        transparent(&BMI, &BITS, [0, 0, 2, 1]),
    ]);
    assert_eq!(attributes(&svg, "transform"), ["matrix(1 0 0 -1 5 95)"]);
}

#[test]
fn the_mask_of_a_transparent_color_has_the_rows_of_the_bitmap() {
    const COLOR: i32 = 0x0003_0201;
    // Red 0xFF, green 0x84 and blue 0x42.
    const BRIGHT: i32 = 0x0042_84FF;
    // The pixels in the transparent color are the left one of the first row
    // and the right one of the second row.
    const ROWS: [i32; 4] = [0x0001_0203, 0, 0, 0x0001_0203];

    let header = |height: i32, bits: i32, compression: i32| {
        vec![40, 2, height, 1 | (bits << 16), compression, 0, 0, 0, 0, 0]
    };
    let mut table = header(1, 4, 0);
    table.extend([0x0001_0203, 0x00FF_0000]);
    table.resize(10 + 16, 0);
    let mut masks = header(1, 16, 3);
    masks.extend([0xF800, 0x07E0, 0x001F]);

    let with_masks = |masks: [i32; 3]| {
        let mut bmi = header(1, 32, 3);
        bmi.extend(masks);
        bmi
    };
    let mut wide = header(1, 32, 0);
    wide[1] = 9;
    let mut wide_row = vec![0x0001_0203; 8];
    wide_row.push(0);
    let mut two_words = header(1, 24, 0);
    two_words[1] = 33;
    let two_words_row =
        packed(&[&[3, 2, 1].repeat(32)[..], &[255, 0, 0]].concat());

    // (description, transparent color, header with the colors, pixels,
    // height of the mask, its rows)
    let cases = [
        // In the two bitmaps of 16 bits, the right pixel differs by the
        // lowest bit of blue.
        (
            "5 bits per channel",
            BRIGHT,
            header(1, 16, 0),
            vec![0x7E09_7E08],
            1,
            &[0x40, 0, 0, 0][..],
        ),
        (
            "6 bits of green",
            BRIGHT,
            masks,
            vec![0xFC29_FC28_u32.cast_signed()],
            1,
            &[0x40, 0, 0, 0],
        ),
        // White has all bits of a channel, no matter how many there are.
        (
            "10 bits per channel",
            0x00FF_FFFF,
            with_masks([0x3FF0_0000, 0x000F_FC00, 0x03FF]),
            vec![0x3FFF_FFFF, 0],
            1,
            &[0x40, 0, 0, 0],
        ),
        (
            "No bits of blue",
            0x0003_0202,
            with_masks([0xFF, 0xFF00, 0]),
            vec![0x0202, 0],
            1,
            &[0x40, 0, 0, 0],
        ),
        // The pixels differ only in red.
        (
            "Red in the highest byte",
            COLOR,
            with_masks([0xFF00_0000_u32.cast_signed(), 0x00FF_0000, 0xFF00]),
            vec![0x0102_0300, 0x7F02_0300],
            1,
            &[0x40, 0, 0, 0],
        ),
        // Only the last pixel has another color.
        ("9 pixels", COLOR, wide, wide_row, 1, &[0, 0x80, 0, 0]),
        ("33 pixels of 24 bits", COLOR, two_words, two_words_row, 1, &[
            0, 0, 0, 0, 0x80, 0, 0, 0,
        ]),
        // The mask has the same pixels, but other colors.
        ("4 bits", COLOR, table, vec![0x01], 1, &[0x01, 0, 0, 0]),
        (
            "Core with 24 bits",
            COLOR,
            vec![12, 2 | (1 << 16), 1 | (24 << 16)],
            vec![0x0001_0203, 0xFF00],
            1,
            &[0x40, 0, 0, 0],
        ),
        ("Two rows", COLOR, header(2, 32, 0), ROWS.to_vec(), 2, &[
            0x40, 0, 0, 0, 0x80, 0, 0, 0,
        ]),
        ("Top down", COLOR, header(-2, 32, 0), ROWS.to_vec(), -2, &[
            0x40, 0, 0, 0, 0x80, 0, 0, 0,
        ]),
    ];

    for (desc, color, bmi, bits, height, rows) in cases {
        let source = [0, 0, 2, i32::abs(height)];
        let svg = draw(vec![transparent_over(
            color,
            [40, 30],
            &bmi,
            &bits,
            source,
            1.0,
        )]);
        let mask = svg.split("<mask").nth(1).expect("no mask");
        let mask = decode_bitmap(attributes(mask, "href")[0]);

        assert_eq!(mask[22..26], i32::to_le_bytes(height), "{desc}: {svg}");
        assert!(mask.ends_with(rows), "{desc}: {svg}");
    }
}

#[test]
fn the_transparent_color_of_a_bitmap_is_masked() {
    // The color is red 1, green 2 and blue 3. Every DIB is 2 x 1, and the
    // left pixel has the color.
    let header = |bits: i32, compression: i32| {
        vec![40, 2, 1, 1 | (bits << 16), compression, 0, 0, 0, 0, 0]
    };
    let with = |mut header: Vec<i32>, colors: &[i32]| {
        header.extend(colors);
        header
    };
    // V4 and V5 extend the header by 17 and 21 fields: the masks, the color
    // space sRGB and more.
    let extended = |size: i32, fields: usize| {
        let mut header = vec![size, 2, 1, 1 | (32 << 16), 3, 0, 0, 0, 0, 0];
        header.extend([0xFF, 0xFF00, 0x00FF_0000, 0, 0x7352_4742]);
        header.resize(10 + fields, 0);

        if size == 124 {
            header[27] = 4; // Intent
        }

        header
    };
    let mut table = vec![0x0001_0203, 0x00FF_0000];
    table.resize(256, 0);

    // (description, header with the colors, pixels, end of the mask)
    let cases = [
        // The table comes first, and then the same pixels.
        (
            "1 bit",
            with(header(1, 0), &[0x0001_0203, 0x00FF_0000]),
            vec![0x40],
            vec![0, 0, 0, 0, 255, 255, 255, 0, 0x40, 0, 0, 0],
        ),
        ("8 bits", with(header(8, 0), &table), vec![0x0100], vec![0, 1, 0, 0]),
        // One bit per pixel, which is set where the bitmap shows.
        ("16 bits", header(16, 0), vec![0x7C00_0000], vec![0x40, 0, 0, 0]),
        (
            "16 bits with masks",
            with(header(16, 3), &[0xF800, 0x07E0, 0x001F]),
            vec![0x7C00_0000],
            vec![0x40, 0, 0, 0],
        ),
        ("24 bits", header(24, 0), vec![0x0001_0203, 0xFF00], vec![
            0x40, 0, 0, 0,
        ]),
        // The highest byte is not part of the color.
        ("32 bits", header(32, 0), vec![0x7F01_0203, 0x00FF_0000], vec![
            0x40, 0, 0, 0,
        ]),
        // Red is the lowest byte.
        ("V4 with masks", extended(108, 17), vec![0x0003_0201, 0xFF], vec![
            0x40, 0, 0, 0,
        ]),
        ("V5 with masks", extended(124, 21), vec![0x0003_0201, 0xFF], vec![
            0x40, 0, 0, 0,
        ]),
        (
            "V4, different only in red",
            extended(108, 17),
            vec![0x0003_0201, 0x0003_02FF],
            vec![0x40, 0, 0, 0],
        ),
        (
            "V5, different only in red",
            extended(124, 21),
            vec![0x0003_0201, 0x0003_02FF],
            vec![0x40, 0, 0, 0],
        ),
        (
            // The colors take three bytes each, blue first.
            "Core",
            vec![12, 2 | (1 << 16), 1 | (1 << 16), 0x0001_0203, 0xFF00],
            vec![0x40],
            vec![0, 0, 0, 255, 255, 255, 0x40, 0, 0, 0],
        ),
    ];

    for (desc, bmi, bits, expected) in cases {
        let svg = draw(vec![transparent(&bmi, &bits, [0, 0, 2, 1])]);
        let urls = attributes(&svg, "href");

        assert_eq!(urls.len(), 2, "{desc}: {svg}");
        assert!(decode_bitmap(urls[0]).ends_with(&expected), "{desc}: {svg}");

        let id = attributes(&svg, "id")[0];
        assert!(svg.contains(&format!(r#"<mask id="{id}""#)), "{desc}: {svg}");
        assert_eq!(attributes(&svg, "mask"), [format!("url(#{id})")], "{desc}");
        assert_eq!(
            attributes(&svg, "style"),
            ["image-rendering: pixelated;"; 2],
            "{desc}: {svg}",
        );
        // The image is as large as the mask, and the element around it is
        // stretched.
        assert_eq!(attributes(&svg, "viewBox")[1], "0 0 2 1", "{desc}: {svg}");
        assert!(svg.contains(r#"width="40" x="5" y="6""#), "{desc}: {svg}");
    }

    let bits = [0x0001_0203, 0x00FF_0000];
    let svg = draw(vec![transparent(&header(32, 0), &bits, [1, 0, 1, 1])]);
    assert_eq!(attributes(&svg, "viewBox")[1], "1 0 1 1", "{svg}");

    // The mask is a file of 66 bytes, whose pixels start at byte 62. It has
    // one bit per pixel, and its colors are black and white.
    let mut mask = b"BM".to_vec();
    mask.extend(
        [66, 0, 62, 40, 2, 1, 1 | (1 << 16), 0, 0, 0, 0, 0, 0]
            .into_iter()
            .chain([0, 0x00FF_FFFF, 0x40])
            .flat_map(i32::to_le_bytes),
    );
    assert_eq!(decode_bitmap(attributes(&svg, "href")[0]), mask, "{svg}");

    let compressed = |mut header: Vec<i32>| {
        header[4] = 4; // BI_JPEG
        header
    };

    // The bitmap is drawn as it is when the colors are not known.
    for (desc, bmi, bits) in [
        ("Not all of the pixels", header(32, 0), &bits[..1]),
        ("A JPEG file", header(0, 4), &bits),
        ("A JPEG file with 24 bits", header(24, 4), &bits),
        ("A JPEG file with 32 bits", header(32, 4), &bits),
        ("V4, a JPEG file", compressed(extended(108, 17)), &bits),
        ("V5, a JPEG file", compressed(extended(124, 21)), &bits),
    ] {
        let svg = draw(vec![transparent(&bmi, bits, [0, 0, 2, 1])]);

        assert!(!svg.contains("<mask"), "{desc}: {svg}");
        assert_eq!(svg.matches("<image").count(), 1, "{desc}: {svg}");
    }
}
