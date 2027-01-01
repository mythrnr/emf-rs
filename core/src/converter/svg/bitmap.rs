//! Turns the DIBs of EMF records into SVG nodes.

use wmf_core::parser::{
    BitCount, BitmapBuffer, BitmapInfoHeader, BitmapInfoHeaderInfo, Colors,
    Compression, DeviceIndependentBitmap, RGBQuad, RGBTriple, RectL,
};

use crate::{
    converter::{
        emf_plus::bitmap::encode_premultiplied_bgra,
        playback_device_context::{Area, PatternBrush, PlaybackDeviceContext},
        svg::{
            block::{Block, flip_rows, round_half_up},
            node::Node,
            util::url_string,
        },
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
    /// The size of `rect` as the record gives it.
    pub size: (i32, i32),
}

impl Source {
    /// Returns the DIB and how it is stretched over `destination`, which is in
    /// logical coordinates, or `None` when the record has no usable bitmap.
    ///
    /// `is_copy` tells the raster operation SRCCOPY apart from all others.
    pub fn stretch_over(
        self,
        destination: RectL,
        is_copy: bool,
        context: &PlaybackDeviceContext,
    ) -> Option<(DeviceIndependentBitmap, Block)> {
        let dib = parse_dib(&self.bmi_src, self.bits_src, self.usage_src)?;
        let block = match &self.x_form_src {
            Some(xform) => Block::stretched(
                transform_source(xform, &self.rect),
                destination,
                context,
            ),
            None => Block::of_dib(
                self.rect,
                signed_height(&dib.dib_header_info),
                destination,
                is_copy,
                context,
            ),
        };

        Some((dib, block))
    }
}

/// Assembles the DIB of a record from its header with the colors and its
/// pixels. Returns `None` when the record has left out one of them, or when
/// the header describes no bitmap, for which GDI draws nothing either.
pub(crate) fn parse_dib(
    bmi_src: &[u8],
    bits_src: Vec<u8>,
    usage_src: DIBColors,
) -> Option<DeviceIndependentBitmap> {
    // Some browsers paint an image without its pixels in black.
    if bits_src.is_empty() {
        info!("a record has no pixels for its bitmap");
        return None;
    }

    let header_and_colors = BitmapInfoHeader::parse(&mut &bmi_src[..])
        .and_then(|(header, _)| {
            let (colors, _) = Colors::parse(
                &mut &bmi_src[header.header_size() as usize..],
                usage_src.into(),
                &header,
            )?;

            Ok((header, colors))
        });

    match header_and_colors {
        Ok((dib_header_info, colors)) => Some(DeviceIndependentBitmap {
            dib_header_info,
            colors,
            bitmap_buffer: BitmapBuffer { a_data: bits_src },
        }),
        Err(err) => {
            info!(%err, "a record has no usable bitmap");
            None
        }
    }
}

/// Whether a transform of the source scales, moves or mirrors it without
/// turning it. The other ones are ignored.
fn is_supported(xform: &XForm) -> bool {
    xform.m11.abs() > 0.0
        && xform.m12 == 0.0
        && xform.m21 == 0.0
        && xform.m22.abs() > 0.0
}

/// Maps a source rectangle in logical coordinates, whose rows count from
/// the top, to pixels. The order of its corners stays, so that a transform
/// can mirror it.
pub(crate) fn transform_source(xform: &XForm, source: &RectL) -> RectL {
    if !is_supported(xform) {
        return source.clone();
    }

    transform_corners(xform, source)
}

/// Like [`transform_source`], but for the source of AlphaBlend, for which GDI
/// does not ignore a transform that turns.
#[allow(clippy::float_cmp)]
pub(crate) fn transform_blended_source(xform: &XForm, source: &RectL) -> RectL {
    // GDI does not accept a transform without an inverse. It compares the
    // products, whose difference is not zero when both of them are infinite.
    if xform.m11 * xform.m22 == xform.m12 * xform.m21 {
        return source.clone();
    }

    transform_corners(xform, source)
}

/// Maps the top left and the bottom right corner of `source`. The result is
/// the area between them, even if the transform turns.
fn transform_corners(xform: &XForm, source: &RectL) -> RectL {
    // A scale such as 1/41 has no exact value, so cutting off the fraction
    // could lose a pixel.
    let round = |x: i32, y: i32, [scale_x, scale_y, offset]: [f32; 3]| {
        round_half_up(
            f64::from(x) * f64::from(scale_x)
                + f64::from(y) * f64::from(scale_y)
                + f64::from(offset),
        ) as i32
    };
    let corner = |x: i32, y: i32| {
        (
            round(x, y, [xform.m11, xform.m21, xform.dx]),
            round(x, y, [xform.m12, xform.m22, xform.dy]),
        )
    };
    let (left, top) = corner(source.left, source.top);
    let (right, bottom) = corner(source.right, source.bottom);

    RectL { left, top, right, bottom }
}

fn whole_area(dib: &DeviceIndependentBitmap) -> Area {
    let clamp = |size: usize| i32::try_from(size).unwrap_or(i32::MAX);

    Area {
        left: 0,
        top: 0,
        right: clamp(dib.dib_header_info.width()),
        bottom: clamp(dib.dib_header_info.height()),
    }
}

/// Whether `source`, which is in pixels from the top left corner, lies within
/// `dib`. An empty or a mirrored one does not.
pub(crate) fn contains(dib: &DeviceIndependentBitmap, source: &RectL) -> bool {
    let whole = whole_area(dib);

    (whole.left..source.right).contains(&source.left)
        && (whole.top..source.bottom).contains(&source.top)
        && source.right <= whole.right
        && source.bottom <= whole.bottom
}

/// Returns the part of `dib` that `source` stands for: an empty one stands
/// for the whole bitmap.
fn shown_area(dib: &DeviceIndependentBitmap, source: &Area) -> Area {
    if source.width() == 0 || source.height() == 0 {
        return whole_area(dib);
    }

    source.clone()
}

/// Returns the node that draws the part of `dib` within `source`, which is
/// in pixels from the top left corner. The caller has to give it a size.
///
/// With `has_alpha`, the pixels are blended by their alpha channel, which
/// only those that [`is_bgra`] accepts have.
pub(crate) fn picture(
    dib: DeviceIndependentBitmap,
    source: &Area,
    has_alpha: bool,
) -> Node {
    let width = dib.dib_header_info.width();
    let height = dib.dib_header_info.height();
    let whole = whole_area(&dib);
    let shown = shown_area(&dib, source);
    // Without preserveAspectRatio, SVG would fit the bitmap into the area
    // instead of stretching it.
    let image = if has_alpha { image(dib, true) } else { opaque_image(dib) }
        .set("preserveAspectRatio", "none");

    if shown == whole {
        return image;
    }

    cut_out(image.set("width", width).set("height", height), &shown)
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
    let shown = shown_area(&dib, source);
    let image = opaque_image(dib)
        .set("preserveAspectRatio", "none")
        .set("width", width)
        .set("height", height)
        .set("style", CRISP_RENDERING)
        .set("mask", url_string(&format!("#{mask}")));

    // The mask has the size of the bitmap, so the image has to keep it and
    // is stretched by the element around it.
    cut_out(image, &shown)
}

/// Returns the node that draws the part of a DIB within `source`, when the
/// record contains only the `count` scan lines from `first` on.
///
/// Scan lines and the rows of `source` count from the bottom of the DIB,
/// even when its rows are stored from the top to the bottom.
pub(crate) fn scans_picture(
    mut dib: DeviceIndependentBitmap,
    source: &RectL,
    first: u32,
    count: u32,
) -> Option<Node> {
    let signed = signed_height(&dib.dib_header_info);
    let area = Area::from(&flip_rows(source, signed.saturating_abs()));
    let height = signed.unsigned_abs();
    let available = height.saturating_sub(first);

    // An area at the end of the coordinates can lose its size. An empty one
    // would stand for the whole bitmap.
    if count == 0 || area.width() == 0 || area.height() == 0 {
        return None;
    }

    // Scan lines of different lengths cannot be told apart, so GDI ignores
    // which of them the record claims to contain.
    if matches!(
        compression(&dib.dib_header_info),
        Compression::BI_RLE4 | Compression::BI_RLE8
    ) {
        return Some(picture(dib, &area, false));
    }

    if available == 0 {
        return None;
    }

    // The scan lines past the top are the first ones that a DIB stores from
    // the top to the bottom. They have to stay, as the others follow them.
    let count = count.min(if signed < 0 { height } else { available });

    if first == 0 && count == height {
        return Some(picture(dib, &area, false));
    }

    let top = i64::from(height) - i64::from(first) - i64::from(count);
    let width = dib.dib_header_info.width();
    set_height(&mut dib.dib_header_info, count);

    let image = opaque_image(dib)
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
    transparent: &wmf_core::parser::ColorRef,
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
    transparent: &wmf_core::parser::ColorRef,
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
        dib.colors = dark_color_mask(&dib);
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
    let bitmap = if has_alpha {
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

/// Returns an `image` whose pixels hide what is below them. GDI transfers
/// the alpha channel of a DIB like any other bits, but a renderer would blend
/// the pixels by the one that the header declares.
fn opaque_image(mut dib: DeviceIndependentBitmap) -> Node {
    match &mut dib.dib_header_info {
        BitmapInfoHeader::Core(_) | BitmapInfoHeader::Info(_) => {}
        BitmapInfoHeader::V4(v) => v.alpha_mask = 0,
        BitmapInfoHeader::V5(v) => v.alpha_mask = 0,
    }

    image(dib, false)
}

/// Returns the colors that turn a DIB of two colors into a mask: white for
/// the dark one, and black for the other one. In the DIB of a monochrome
/// brush, the dark one stands for the text color.
pub(crate) fn dark_color_mask(dib: &DeviceIndependentBitmap) -> Colors {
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

fn compression(header: &BitmapInfoHeader) -> Compression {
    match header {
        BitmapInfoHeader::Core(_) => Compression::BI_RGB,
        BitmapInfoHeader::Info(v) => v.compression,
        BitmapInfoHeader::V4(v) => v.compression,
        BitmapInfoHeader::V5(v) => v.compression,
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
pub(crate) fn is_bgra(dib: &DeviceIndependentBitmap) -> bool {
    dib.dib_header_info.bit_count() == BitCount::BI_BITCOUNT_6
        && channel_masks(dib) == Some(BGRA_MASKS)
}

/// Returns the bits of a pixel that contain red, green and blue, or `None`
/// when the pixels are compressed or refer to a color table.
fn channel_masks(dib: &DeviceIndependentBitmap) -> Option<[u32; 3]> {
    let header = &dib.dib_header_info;
    let masks = match header {
        BitmapInfoHeader::Core(_) => None,
        BitmapInfoHeader::Info(_) => match &dib.colors {
            Colors::RGBQuad(masks) => masks
                .iter()
                .map(|v| {
                    u32::from_le_bytes([v.blue, v.green, v.red, v.reserved])
                })
                .collect::<Vec<_>>()
                .try_into()
                .ok(),
            _ => None,
        },
        BitmapInfoHeader::V4(v) => {
            Some([v.red_mask, v.green_mask, v.blue_mask])
        }
        BitmapInfoHeader::V5(v) => {
            Some([v.red_mask, v.green_mask, v.blue_mask])
        }
    };

    match (compression(header), header.bit_count()) {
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
