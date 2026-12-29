//! Turns the DIBs of EMF records into SVG nodes.

use wmf_core::parser::{
    BitCount, BitmapBuffer, BitmapInfoHeader, Colors, Compression,
    DeviceIndependentBitmap, RGBQuad, RGBTriple, RectL,
};

use crate::{
    converter::{
        PlayError,
        emf_plus::bitmap::encode_premultiplied_bgra,
        playback_device_context::{Area, PatternBrush},
        svg::node::Node,
    },
    imports::*,
    parser::{DIBColors, XForm},
};

/// Assembles the DIB of a record from its header with the colors and its
/// pixels.
pub(crate) fn parse_dib(
    bmi_src: &[u8],
    bits_src: Vec<u8>,
    usage_src: DIBColors,
) -> Result<DeviceIndependentBitmap, PlayError> {
    let (dib_header_info, _) = BitmapInfoHeader::parse(&mut &bmi_src[..])
        .map_err(|err| PlayError::invalid_record(err.to_string()))?;
    let (colors, _) = Colors::parse(
        &mut &bmi_src[dib_header_info.header_size() as usize..],
        usage_src.into(),
        &dib_header_info,
    )
    .map_err(|err| PlayError::invalid_record(err.to_string()))?;

    Ok(DeviceIndependentBitmap {
        dib_header_info,
        colors,
        bitmap_buffer: BitmapBuffer { a_data: bits_src },
    })
}

/// Turns the source rectangle of EMR_STRETCHDIBITS into one that starts at
/// the top left corner of the DIB: rows that are stored from the bottom to
/// the top are also counted that way.
pub(crate) fn area_from_origin(
    dib: &DeviceIndependentBitmap,
    source: &RectL,
) -> Area {
    let area = Area::from(source);

    if signed_height(&dib.dib_header_info) < 0 {
        return area;
    }

    let height =
        i32::try_from(dib.dib_header_info.height()).unwrap_or(i32::MAX);

    Area {
        top: height.saturating_sub(area.bottom),
        bottom: height.saturating_sub(area.top),
        ..area
    }
}

/// Maps the source rectangle of EMR_ALPHABLEND, whose rows count from the
/// top, to pixels. A transform that turns or mirrors the source is ignored.
pub(crate) fn area_from_transform(xform: &XForm, source: &RectL) -> Area {
    if !xform.is_upright() {
        return Area::from(source);
    }

    let x = |v: i32| (v as f32 * xform.m11 + xform.dx) as i32;
    let y = |v: i32| (v as f32 * xform.m22 + xform.dy) as i32;

    Area::from(&RectL {
        left: x(source.left),
        top: y(source.top),
        right: x(source.right),
        bottom: y(source.bottom),
    })
}

/// Returns the node that draws the part of `dib` within `source`, which is
/// in pixels from the top left corner. The caller has to give it a size.
///
/// With `has_alpha`, the pixels are blended by their alpha channel.
pub(crate) fn picture(
    dib: DeviceIndependentBitmap,
    source: &Area,
    has_alpha: bool,
) -> Node {
    let width = dib.dib_header_info.width();
    let height = dib.dib_header_info.height();
    // Without preserveAspectRatio, SVG would fit the bitmap into the area
    // instead of stretching it.
    let image = image(dib, has_alpha).set("preserveAspectRatio", "none");

    let is_whole = source.left == 0
        && source.top == 0
        && source.width() as usize == width
        && source.height() as usize == height;
    let is_empty = source.width() == 0 || source.height() == 0;

    if is_whole || is_empty {
        return image;
    }

    Node::new("svg")
        .set("preserveAspectRatio", "none")
        .set(
            "viewBox",
            format!(
                "{} {} {} {}",
                source.left,
                source.top,
                source.width(),
                source.height(),
            ),
        )
        .add(image.set("width", width).set("height", height))
}

/// Whether `dib` consists of black and white pixels.
pub(crate) fn is_black_and_white(dib: &DeviceIndependentBitmap) -> bool {
    let Colors::RGBQuad(colors) = &dib.colors else {
        return false;
    };
    let mut colors =
        colors.iter().map(|v| [v.red, v.green, v.blue]).collect::<Vec<_>>();
    colors.sort_unstable();

    dib.dib_header_info.bit_count() == BitCount::BI_BITCOUNT_1
        && colors == [[0; 3], [u8::MAX; 3]]
}

/// Returns the definition that every use of `brush` refers to: a `mask`
/// that shows the dark pixels, or a `pattern` of the bitmap itself.
pub(crate) fn brush_tile(brush: &PatternBrush, is_mask: bool) -> Node {
    let mut dib = brush.dib.clone();
    let width = dib.dib_header_info.width();
    let height = dib.dib_header_info.height();

    if is_mask {
        dib.colors = text_color_mask(&dib);
    }

    let image = image(dib, false).set("width", width).set("height", height);

    if is_mask {
        return Node::new("mask").add(image);
    }

    Node::new("pattern")
        .set("patternUnits", "userSpaceOnUse")
        .set("width", width)
        .set("height", height)
        .add(image)
}

fn image(dib: DeviceIndependentBitmap, has_alpha: bool) -> Node {
    let bitmap = if has_alpha && is_bgra(&dib) {
        encode_premultiplied_bgra(
            i32::try_from(dib.dib_header_info.width()).unwrap_or(i32::MAX),
            signed_height(&dib.dib_header_info),
            &dib.bitmap_buffer.a_data,
        )
    } else {
        None
    };
    let bitmap = bitmap.unwrap_or_else(|| {
        if has_alpha {
            info!("the alpha channel of a bitmap is ignored");
        }

        dib.into()
    });

    Node::new("image").set("href", bitmap.as_data_url())
}

/// Returns the colors that turn the DIB of a monochrome brush into a mask:
/// white where the text color shows, and black where the background color
/// does. The dark one of the two colors stands for the text color.
fn text_color_mask(dib: &DeviceIndependentBitmap) -> Colors {
    let is_dark = |red: u8, green: u8, blue: u8| {
        u16::from(red) + u16::from(green) + u16::from(blue) < 3 * 128
    };
    let first_is_dark = match &dib.colors {
        Colors::RGBQuad(colors) => {
            colors.first().is_none_or(|v| is_dark(v.red, v.green, v.blue))
        }
        Colors::RGBTriple(colors) => {
            colors.first().is_none_or(|v| is_dark(v.red, v.green, v.blue))
        }
        Colors::PaletteIndices(_) | Colors::Null => true,
    };
    let values = if first_is_dark { [u8::MAX, 0] } else { [0, u8::MAX] };

    // The size of an entry depends on the header.
    if matches!(dib.dib_header_info, BitmapInfoHeader::Core(_)) {
        return Colors::RGBTriple(
            values.map(|v| RGBTriple { blue: v, green: v, red: v }).into(),
        );
    }

    Colors::RGBQuad(
        values
            .map(|v| RGBQuad { blue: v, green: v, red: v, reserved: 0 })
            .into(),
    )
}

/// The height of a DIB, which is negative when its rows are stored from the
/// top to the bottom.
fn signed_height(header: &BitmapInfoHeader) -> i32 {
    match header {
        BitmapInfoHeader::Core(v) => v.height.into(),
        BitmapInfoHeader::Info(v) => v.height,
        BitmapInfoHeader::V4(v) => v.height,
        BitmapInfoHeader::V5(v) => v.height,
    }
}

/// Whether the pixels of `dib` are made up of blue, green, red and alpha.
fn is_bgra(dib: &DeviceIndependentBitmap) -> bool {
    const MASKS: [u32; 3] = [0x00FF_0000, 0x0000_FF00, 0x0000_00FF];

    let header = &dib.dib_header_info;

    if header.bit_count() != BitCount::BI_BITCOUNT_6 {
        return false;
    }

    let (compression, masks) = match header {
        BitmapInfoHeader::Core(_) => return false,
        BitmapInfoHeader::Info(v) => {
            let Colors::RGBQuad(masks) = &dib.colors else {
                return v.compression == Compression::BI_RGB;
            };
            let masks = masks
                .iter()
                .map(|v| {
                    u32::from_le_bytes([v.blue, v.green, v.red, v.reserved])
                })
                .collect::<Vec<_>>();

            (v.compression, masks)
        }
        BitmapInfoHeader::V4(v) => {
            (v.compression, vec![v.red_mask, v.green_mask, v.blue_mask])
        }
        BitmapInfoHeader::V5(v) => {
            (v.compression, vec![v.red_mask, v.green_mask, v.blue_mask])
        }
    };

    match compression {
        Compression::BI_RGB => true,
        Compression::BI_BITFIELDS => masks == MASKS,
        _ => false,
    }
}
