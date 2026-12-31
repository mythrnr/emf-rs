//! Turns the DIBs of EMF records into SVG nodes.

use wmf_core::parser::{
    BitCount, BitmapBuffer, BitmapInfoHeader, BitmapInfoHeaderInfo, ColorRef,
    Colors, Compression, DeviceIndependentBitmap, RGBQuad, RGBTriple, RectL,
};

use crate::{
    converter::{
        PlayError,
        emf_plus::bitmap::encode_premultiplied_bgra,
        playback_device_context::{Area, PatternBrush},
        svg::{node::Node, util::url_string},
    },
    imports::*,
    parser::{DIBColors, XForm},
};

/// The bits of red, green and blue in a pixel of 24 or 32 bits.
const BGRA_MASKS: [u32; 3] = [0x00FF_0000, 0x0000_FF00, 0x0000_00FF];

/// The `style` of bitmaps that depend on the exact color of each
/// pixel. Smoothing would mix the transparent color, or the black and white
/// of a mask, into the edges of what shows. The attribute of SVG 1.1 has no
/// value that browsers take as a request not to smooth.
pub(crate) const CRISP_RENDERING: &str = "image-rendering: pixelated;";

/// The source bitmap of a record that transfers a block of pixels.
pub(crate) struct Source {
    pub bmi_src: Vec<u8>,
    pub bits_src: Vec<u8>,
    pub usage_src: DIBColors,
    /// The transform of the source, or `None` for a record without one,
    /// whose source is in pixels from the origin of the DIB.
    pub x_form_src: Option<XForm>,
    /// The part of the bitmap to transfer.
    pub rect: RectL,
}

impl Source {
    /// Returns the DIB with the part to transfer in pixels, or `None` when
    /// the record has left out the bitmap.
    pub fn into_dib(
        self,
    ) -> Result<Option<(DeviceIndependentBitmap, Area)>, PlayError> {
        if self.bmi_src.is_empty() {
            return Ok(None);
        }

        let dib = parse_dib(&self.bmi_src, self.bits_src, self.usage_src)?;
        let area = match &self.x_form_src {
            Some(xform) => area_from_transform(xform, &self.rect),
            None => area_from_origin(&dib, &self.rect),
        };

        Ok(Some((dib, area)))
    }
}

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

/// Turns a source rectangle in pixels from the origin of the DIB into one
/// that starts at the top left corner: rows that are stored from the bottom
/// to the top are also counted that way.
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

/// Maps a source rectangle in logical coordinates, whose rows count from
/// the top, to pixels. A transform that turns or mirrors the source is ignored.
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

    cut_out(image.set("width", width).set("height", height), source)
}

/// Returns the node that draws the part of `dib` within `source` where
/// `mask`, the id of a [`transparency_mask`], lets it show.
pub(crate) fn masked_picture(
    dib: DeviceIndependentBitmap,
    source: &Area,
    mask: &str,
) -> Node {
    let width = dib.dib_header_info.width();
    let height = dib.dib_header_info.height();
    let image = image(dib, false)
        .set("preserveAspectRatio", "none")
        .set("width", width)
        .set("height", height)
        .set("style", CRISP_RENDERING)
        .set("mask", url_string(&format!("#{mask}")));

    if source.width() == 0 || source.height() == 0 {
        let whole = Area {
            left: 0,
            top: 0,
            right: i32::try_from(width).unwrap_or(i32::MAX),
            bottom: i32::try_from(height).unwrap_or(i32::MAX),
        };

        return cut_out(image, &whole);
    }

    // The mask has the size of the bitmap, so the image has to keep it and
    // is stretched by the element around it.
    cut_out(image, source)
}

/// Returns the node that draws the part of a DIB within `source`, when the
/// record contains only the `count` scan lines from `first` on.
///
/// Scan lines count in the order in which they are stored.
pub(crate) fn scans_picture(
    mut dib: DeviceIndependentBitmap,
    source: &RectL,
    first: u32,
    count: u32,
) -> Option<Node> {
    let area = area_from_origin(&dib, source);
    let signed = signed_height(&dib.dib_header_info);
    let height = signed.unsigned_abs();
    let count = count.min(height.saturating_sub(first));

    if count == 0 {
        return None;
    }

    if count == height {
        return Some(picture(dib, &area, false));
    }

    let top = if signed < 0 { first } else { height - first - count };
    let width = dib.dib_header_info.width();
    set_height(&mut dib.dib_header_info, count);

    let image = image(dib, false)
        .set("preserveAspectRatio", "none")
        .set("y", top)
        .set("width", width)
        .set("height", count);

    Some(cut_out(image, &area))
}

/// Returns the element that shows the part of `image` within `area`. The
/// caller has to give it a size.
fn cut_out(image: Node, area: &Area) -> Node {
    Node::new("svg")
        .set("preserveAspectRatio", "none")
        .set(
            "viewBox",
            format!(
                "{} {} {} {}",
                area.left,
                area.top,
                area.width(),
                area.height(),
            ),
        )
        .add(image)
}

/// Returns a `mask` that hides the pixels of `dib` in the color
/// `transparent`, or `None` when the colors of the pixels are not known.
///
/// The mask of a bitmap with a color table is the same bitmap with other
/// colors. Expanding the pixels instead would make it up to 32 times larger.
pub(crate) fn transparency_mask(
    dib: &DeviceIndependentBitmap,
    transparent: &ColorRef,
) -> Option<Node> {
    let shade = |red: u8, green: u8, blue: u8| {
        let is_transparent = (red, green, blue)
            == (transparent.red, transparent.green, transparent.blue);

        if is_transparent { 0 } else { u8::MAX }
    };
    let is_indexed = matches!(
        dib.dib_header_info.bit_count(),
        BitCount::BI_BITCOUNT_1
            | BitCount::BI_BITCOUNT_2
            | BitCount::BI_BITCOUNT_3
    );
    let mask = match &dib.colors {
        Colors::RGBQuad(colors) if is_indexed => DeviceIndependentBitmap {
            colors: Colors::RGBQuad(
                colors
                    .iter()
                    .map(|v| gray_quad(shade(v.red, v.green, v.blue)))
                    .collect(),
            ),
            ..dib.clone()
        },
        Colors::RGBTriple(colors) if is_indexed => DeviceIndependentBitmap {
            colors: Colors::RGBTriple(
                colors
                    .iter()
                    .map(|v| shade(v.red, v.green, v.blue))
                    .map(|v| RGBTriple { blue: v, green: v, red: v })
                    .collect(),
            ),
            ..dib.clone()
        },
        _ => mask_of_pixels(dib, transparent)?,
    };
    let width = mask.dib_header_info.width();
    let height = mask.dib_header_info.height();

    Some(
        Node::new("mask").add(
            image(mask, false)
                .set("width", width)
                .set("height", height)
                .set("style", CRISP_RENDERING),
        ),
    )
}

/// Returns a DIB of one bit per pixel that is black where `dib`, whose
/// pixels contain their colors, has the color `transparent`.
fn mask_of_pixels(
    dib: &DeviceIndependentBitmap,
    transparent: &ColorRef,
) -> Option<DeviceIndependentBitmap> {
    /// Rows are padded to a multiple of this many bits.
    const ROW_ALIGNMENT: usize = 32;

    let bytes_per_pixel = match dib.dib_header_info.bit_count() {
        BitCount::BI_BITCOUNT_4 => 2,
        BitCount::BI_BITCOUNT_5 => 3,
        BitCount::BI_BITCOUNT_6 => 4,
        _ => return None,
    };
    let masks = channel_masks(dib)?;
    let key = masks
        .iter()
        .zip([transparent.red, transparent.green, transparent.blue])
        .fold(0, |key, (mask, value)| key | color_in_channel(value, *mask));
    let all_channels = masks[0] | masks[1] | masks[2];

    let width = dib.dib_header_info.width();
    let height = dib.dib_header_info.height();
    let row_size = |bits_per_pixel: usize| {
        Some(
            width.checked_mul(bits_per_pixel)?.div_ceil(ROW_ALIGNMENT)
                * (ROW_ALIGNMENT / 8),
        )
    };
    let source_row_size = row_size(bytes_per_pixel * 8)?;
    let mask_row_size = row_size(1)?;
    let pixels = dib
        .bitmap_buffer
        .a_data
        .get(..source_row_size.checked_mul(height)?)
        .filter(|pixels| !pixels.is_empty())?;

    // Not larger than the pixels, whose size has been checked.
    let mut a_data = vec![0; mask_row_size * height];

    for (row, mask_row) in pixels
        .chunks_exact(source_row_size)
        .zip(a_data.chunks_exact_mut(mask_row_size))
    {
        for (x, pixel) in
            row.chunks_exact(bytes_per_pixel).take(width).enumerate()
        {
            let mut bytes = [0; 4];
            bytes[..bytes_per_pixel].copy_from_slice(pixel);

            if u32::from_le_bytes(bytes) & all_channels != key {
                mask_row[x / 8] |= 0x80 >> (x % 8);
            }
        }
    }

    Some(DeviceIndependentBitmap {
        dib_header_info: BitmapInfoHeader::Info(BitmapInfoHeaderInfo {
            header_size: 40,
            width: i32::try_from(width).ok()?,
            height: signed_height(&dib.dib_header_info),
            planes: 1,
            bit_count: BitCount::BI_BITCOUNT_1,
            compression: Compression::BI_RGB,
            image_size: 0,
            x_pels_per_meter: 0,
            y_pels_per_meter: 0,
            color_used: 0,
            color_important: 0,
        }),
        colors: Colors::RGBQuad([0, u8::MAX].map(gray_quad).into()),
        bitmap_buffer: BitmapBuffer { a_data },
    })
}

/// Returns the bits that stand for `value` in the channel of a pixel that
/// `mask` selects.
fn color_in_channel(value: u8, mask: u32) -> u32 {
    if mask == 0 {
        return 0;
    }

    // Repeating the value fills up channels of more than eight bits.
    let value = u32::from_ne_bytes([value; 4]);

    ((value >> (u32::BITS - mask.count_ones())) << mask.trailing_zeros()) & mask
}

fn gray_quad(value: u8) -> RGBQuad {
    RGBQuad { blue: value, green: value, red: value, reserved: 0 }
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

    Colors::RGBQuad(values.map(gray_quad).into())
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

/// Changes the height of a DIB, but not the order of its rows.
fn set_height(header: &mut BitmapInfoHeader, height: u32) {
    let signed = i32::try_from(height).unwrap_or(i32::MAX);
    let signed = if signed_height(header) < 0 { -signed } else { signed };

    match header {
        BitmapInfoHeader::Core(v) => {
            v.height = u16::try_from(height).unwrap_or(u16::MAX);
        }
        BitmapInfoHeader::Info(v) => v.height = signed,
        BitmapInfoHeader::V4(v) => v.height = signed,
        BitmapInfoHeader::V5(v) => v.height = signed,
    }
}

/// Whether the pixels of `dib` are made up of blue, green, red and alpha.
fn is_bgra(dib: &DeviceIndependentBitmap) -> bool {
    dib.dib_header_info.bit_count() == BitCount::BI_BITCOUNT_6
        && channel_masks(dib) == Some(BGRA_MASKS)
}

/// Returns the bits of a pixel that contain red, green and blue, or `None`
/// when the pixels are compressed or refer to a color table.
fn channel_masks(dib: &DeviceIndependentBitmap) -> Option<[u32; 3]> {
    let header = &dib.dib_header_info;
    let (compression, masks) = match header {
        BitmapInfoHeader::Core(_) => (Compression::BI_RGB, None),
        BitmapInfoHeader::Info(v) => {
            let masks = match &dib.colors {
                Colors::RGBQuad(masks) => masks
                    .iter()
                    .map(|v| {
                        u32::from_le_bytes([v.blue, v.green, v.red, v.reserved])
                    })
                    .collect::<Vec<_>>()
                    .try_into()
                    .ok(),
                _ => None,
            };

            (v.compression, masks)
        }
        BitmapInfoHeader::V4(v) => {
            (v.compression, Some([v.red_mask, v.green_mask, v.blue_mask]))
        }
        BitmapInfoHeader::V5(v) => {
            (v.compression, Some([v.red_mask, v.green_mask, v.blue_mask]))
        }
    };

    match (compression, header.bit_count()) {
        (Compression::BI_RGB, BitCount::BI_BITCOUNT_4) => {
            Some([0x7C00, 0x03E0, 0x001F])
        }
        (
            Compression::BI_RGB,
            BitCount::BI_BITCOUNT_5 | BitCount::BI_BITCOUNT_6,
        ) => Some(BGRA_MASKS),
        (
            Compression::BI_BITFIELDS,
            BitCount::BI_BITCOUNT_4 | BitCount::BI_BITCOUNT_6,
        ) => masks,
        _ => None,
    }
}
