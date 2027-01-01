//! Works out which pixels of a bitmap GDI transfers, and where to.

use wmf_core::parser::RectL;

use crate::converter::playback_device_context::{Area, PlaybackDeviceContext};

/// A part of a bitmap and the rectangle that it is stretched over.
///
/// The corners of both are in the order of the record. An axis is mirrored
/// when it runs backwards in only one of them.
///
/// One case is not imitated: when a mirrored source reaches beyond the
/// bitmap, GDI places the part that shows as if it was not mirrored.
#[derive(Clone, Debug)]
pub(crate) struct Block {
    /// The part of the bitmap, in pixels from the top left corner.
    source: RectL,
    /// The rectangle to draw over, in logical coordinates.
    destination: RectL,
    /// How far `destination` is moved, in pixels of the device.
    offset: (i32, i32),
}

impl Block {
    /// Returns the block that AlphaBlend transfers. `source` is in pixels
    /// from the top left corner of the bitmap.
    pub fn blended(
        source: RectL,
        destination: RectL,
        context: &PlaybackDeviceContext,
    ) -> Self {
        let size = Self::size_on_device(&destination, context);
        let (source_width, source_height) = Self::size_of(&source);

        // Without stretching, GDI sorts the edges instead of moving them.
        if size == Some((source_width, source_height)) {
            return Self { source, destination, offset: (0, 0) };
        }

        let (width, height) = size.unwrap_or_default();
        let x = Self::shift(source_width);
        let y = Self::shift(source_height);

        Self {
            source: RectL {
                left: source.left.saturating_add(x),
                top: source.top.saturating_add(y),
                right: source.right.saturating_add(x),
                bottom: source.bottom.saturating_add(y),
            },
            destination,
            offset: (Self::shift(width), Self::shift(height)),
        }
    }

    /// Returns the block that StretchDIBits transfers. `source` is in pixels
    /// from the origin of the DIB, whose height is negative when its rows are
    /// stored from the top to the bottom.
    ///
    /// The origin is the bottom left corner. In a DIB that is stored from the
    /// top, it is the top left one, but `is_copy`, which stands for the raster
    /// operation SRCCOPY, counts the rows from the bottom all the same, unless
    /// it copies from the origin without stretching.
    pub fn of_dib(
        source: RectL,
        dib_height: i32,
        destination: RectL,
        is_copy: bool,
        context: &PlaybackDeviceContext,
    ) -> Self {
        let size = Self::size_on_device(&destination, context);
        let (width, height) = size.unwrap_or_default();
        let source = if is_copy {
            source
        } else {
            Self::drop_last_pixels(&source, (width, height))
        };
        let (source_width, source_height) = Self::size_of(&source);
        let is_plain_copy = is_copy
            && size == Some((source_width, source_height))
            && source.left == 0
            && source.top == 0;
        let is_from_top = dib_height < 0 && (!is_copy || is_plain_copy);
        let dib_height = dib_height.saturating_abs();
        let RectL { mut left, mut top, mut right, mut bottom } =
            if is_from_top { source } else { flip_rows(&source, dib_height) };
        let mut offset = (0, 0);

        // Only the other operations sort the edges of an axis that is not
        // stretched.
        if is_copy || width != source_width {
            let shift = Self::shift(source_width);

            left = left.saturating_add(shift);
            right = right.saturating_add(shift);
            offset.0 = Self::shift(width);
        }

        if is_copy || height != source_height {
            let shift = Self::shift(source_height);

            top = top.saturating_add(shift);
            bottom = bottom.saturating_add(shift);
            offset.1 = Self::shift(height);

            // GDI moves rows that run backwards across an edge of the bitmap
            // to this edge.
            if top > dib_height && bottom < dib_height {
                bottom = bottom.saturating_sub(top - dib_height);
                top = dib_height;
            } else if top > 1 && bottom < 0 {
                top = top.saturating_sub(bottom);
                bottom = 0;
            }
        }

        Self { source: RectL { left, top, right, bottom }, destination, offset }
    }

    /// Returns the block that StretchBlt transfers. `source` is in pixels
    /// from the top left corner of the bitmap.
    pub fn stretched(
        source: RectL,
        destination: RectL,
        context: &PlaybackDeviceContext,
    ) -> Self {
        let size =
            Self::size_on_device(&destination, context).unwrap_or_default();
        let block = Self::blended(source, destination, context);

        Self { source: Self::drop_last_pixels(&block.source, size), ..block }
    }
}

impl Block {
    /// Returns the rectangle to draw over in logical coordinates, before it
    /// is moved.
    pub fn destination(&self) -> &RectL {
        &self.destination
    }

    /// Leaves out the last column of a source that GDI merges into a column of
    /// a single pixel, and its last row likewise. `size` is the one of the
    /// destination in pixels of the device.
    fn drop_last_pixels(source: &RectL, size: (i64, i64)) -> RectL {
        let (width, height) = Self::size_of(source);

        RectL {
            right: source.right - i32::from(size.0 == 1 && width > 1),
            bottom: source.bottom - i32::from(size.1 == 1 && height > 1),
            ..*source
        }
    }

    /// Returns how far the destination is moved, in pixels of the device.
    pub fn offset(&self) -> (i32, i32) {
        self.offset
    }

    /// Returns the destination with its corners in the order in which the
    /// bitmap runs from its top left to its bottom right corner.
    pub fn oriented_destination(&self) -> RectL {
        let RectL { mut left, mut top, mut right, mut bottom } =
            self.destination;

        if self.source.right < self.source.left {
            core::mem::swap(&mut left, &mut right);
        }

        if self.source.bottom < self.source.top {
            core::mem::swap(&mut top, &mut bottom);
        }

        RectL { left, top, right, bottom }
    }

    /// Returns how many pixels further to the right, or to the bottom, the
    /// edges of a rectangle lie than its corners. `size` is its size along
    /// this axis.
    ///
    /// A rectangle includes the pixel at its position, whichever way it runs
    /// from there.
    fn shift(size: i64) -> i32 {
        i32::from(size < 0)
    }

    /// Returns the size of `rect`, which is negative along an axis that runs
    /// backwards.
    fn size_of(rect: &RectL) -> (i64, i64) {
        (
            i64::from(rect.right) - i64::from(rect.left),
            i64::from(rect.bottom) - i64::from(rect.top),
        )
    }

    /// Returns the size that `rect` has in pixels of the device, which is
    /// negative along an axis that runs backwards there, or `None` when the
    /// transform turns or shears it.
    fn size_on_device(
        rect: &RectL,
        context: &PlaybackDeviceContext,
    ) -> Option<(i64, i64)> {
        let corner = |x: i32, y: i32| {
            let (x, y) = context.transform(x.into(), y.into());

            (round_half_up(x) as i64, round_half_up(y) as i64)
        };
        let (left, top) = corner(rect.left, rect.top);
        let (right, bottom) = corner(rect.right, rect.bottom);

        // The transform itself does not tell: one that is made of sines and
        // cosines can keep a rest of a rotation that moves no corner.
        if corner(rect.right, rect.top) != (right, top) {
            return None;
        }

        Some((right.saturating_sub(left), bottom.saturating_sub(top)))
    }

    /// Returns the part of the bitmap, in pixels from the top left corner.
    pub fn source(&self) -> Area {
        Area::from(&self.source)
    }
}

/// Turns a rectangle whose rows count from the bottom of a bitmap into one
/// whose rows count from the top. The order of its corners stays.
pub(crate) fn flip_rows(rect: &RectL, bitmap_height: i32) -> RectL {
    RectL {
        top: bitmap_height.saturating_sub(rect.bottom),
        bottom: bitmap_height.saturating_sub(rect.top),
        ..*rect
    }
}

/// Rounds a coordinate to a pixel like GDI, which rounds halves up, even
/// negative ones.
pub(crate) fn round_half_up(v: f64) -> f64 {
    (v + 0.5).floor()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{imports::*, parser::XForm};

    /// Turns [x, y, width, height] into a rectangle.
    fn rect([x, y, cx, cy]: [i32; 4]) -> RectL {
        RectL { left: x, top: y, right: x + cx, bottom: y + cy }
    }

    fn edges(area: &Area) -> [i32; 4] {
        [area.left, area.top, area.right, area.bottom]
    }

    /// Returns the pixels of a device of 2 x 2, one after the other, on which
    /// `block` draws a bitmap with the pixels 1 and 2 above 3 and 4.
    fn draw(block: &Block) -> String {
        // Returns the pixel of `from..to` that shows at `position`, which is
        // counted from the edge at which `start..end` starts to run.
        let sample = |position: i32, start: i32, end: i32, from: i32, to| {
            let size = end.abs_diff(start).cast_signed();
            let distance = if end < start {
                start - 1 - position
            } else {
                position - start
            };

            (0..size)
                .contains(&distance)
                .then(|| from + (2 * distance + 1) * (to - from) / (2 * size))
        };
        let source = block.source();
        let RectL { left, top, right, bottom } = block.oriented_destination();
        let (dx, dy) = block.offset();
        let pixel = |(x, y): (i32, i32)| {
            let x = sample(x - dx, left, right, source.left, source.right)?;
            let y = sample(y - dy, top, bottom, source.top, source.bottom)?;

            match (x, y) {
                (0, 0) => Some('1'),
                (1, 0) => Some('2'),
                (0, 1) => Some('3'),
                (1, 1) => Some('4'),
                _ => None,
            }
        };

        [(0, 0), (1, 0), (0, 1), (1, 1)]
            .map(|position| pixel(position).unwrap_or('.'))
            .iter()
            .collect()
    }

    /// The cases are from `test_StretchBlt` of Wine, which passes on Windows.
    #[test]
    fn stretch_blt_draws_the_pixels_of_gdi() {
        // (destination, source, expected)
        let cases = [
            ([0, 0, 2, 2], [0, 0, 2, 2], "1234"),
            ([0, 0, 1, 1], [0, 0, 1, 1], "1..."),
            ([0, 0, 2, 2], [0, 0, 1, 1], "1111"),
            ([0, 0, 1, 1], [0, 0, 2, 2], "1..."),
            ([0, 0, 2, 2], [1, 1, -2, -2], "4321"),
            ([1, 1, -2, -2], [0, 0, 2, 2], "4321"),
            ([1, 1, -2, -2], [1, 1, -2, -2], "1..."),
            ([1, 1, 2, 2], [0, 0, 2, 2], "...1"),
        ];

        for (destination, source, expected) in cases {
            let block = Block::stretched(
                rect(source),
                rect(destination),
                &PlaybackDeviceContext::default(),
            );

            assert_eq!(draw(&block), expected, "{destination:?} <- {source:?}");
        }
    }

    /// The cases are from `test_StretchDIBits` of Wine, which passes on
    /// Windows. Its bitmap is stored from the top to the bottom.
    #[test]
    fn stretch_dibits_draws_the_pixels_of_gdi() {
        // (destination, source, expected)
        let cases = [
            ([0, 0, 2, 2], [0, 0, 2, 2], "1234"),
            ([0, 0, 1, 1], [0, 0, 1, 1], "1..."),
            ([0, 0, 2, 2], [0, 0, 1, 1], "3333"),
            ([0, 0, 2, 2], [1, 1, -2, -2], "...."),
            ([1, 1, -2, -2], [1, 1, -2, -2], "...."),
            ([1, 1, 2, 2], [0, 0, 2, 2], "...1"),
            ([2, 2, 4, 4], [0, 0, 2, 2], "...."),
            ([-4, -4, 4, 4], [0, 0, 4, 4], "...."),
        ];

        for (destination, source, expected) in cases {
            let block = Block::of_dib(
                rect(source),
                -2,
                rect(destination),
                true,
                &PlaybackDeviceContext::default(),
            );

            assert_eq!(draw(&block), expected, "{destination:?} <- {source:?}");
        }
    }

    #[test]
    fn the_rows_of_a_dib_are_counted_like_in_gdi() {
        // (description, source, height, size of the destination, whether the
        // operation is SRCCOPY, expected edges)
        let cases = [
            ("Bottom up", [1, 0, 2, 1], 5, [9, 9], true, [1, 4, 3, 5]),
            ("Bottom up, another operation", [1, 0, 2, 1], 5, [9, 9], false, [
                1, 4, 3, 5,
            ]),
            ("Top down", [1, 0, 2, 1], -5, [9, 9], true, [1, 4, 3, 5]),
            ("Top down, another operation", [1, 0, 2, 1], -5, [9, 9], false, [
                1, 0, 3, 1,
            ]),
            ("From the origin", [0, 0, 2, 1], -5, [2, 1], true, [0, 0, 2, 1]),
            ("Another width", [0, 0, 2, 1], -5, [3, 1], true, [0, 4, 2, 5]),
            ("Another height", [0, 0, 2, 1], -5, [2, 2], true, [0, 4, 2, 5]),
            ("Another column", [1, 0, 2, 1], -5, [2, 1], true, [1, 4, 3, 5]),
            ("Another row", [0, 1, 2, 1], -5, [2, 1], true, [0, 3, 2, 4]),
            ("From the origin, bottom up", [0, 0, 2, 1], 5, [2, 1], true, [
                0, 4, 2, 5,
            ]),
        ];

        for (desc, source, height, [cx, cy], is_copy, expected) in cases {
            let block = Block::of_dib(
                rect(source),
                height,
                rect([0, 0, cx, cy]),
                is_copy,
                &PlaybackDeviceContext::default(),
            );

            assert_eq!(edges(&block.source()), expected, "{desc}");
            assert_eq!(block.offset(), (0, 0), "{desc}");
        }
    }

    #[test]
    fn rows_that_run_backwards_are_moved_to_the_edge_of_a_dib() {
        // (description, y and height of the source, expected top and bottom)
        let cases = [
            ("The whole bitmap", (4, -5), (0, 5)),
            ("The whole bitmap from its edge", (5, -5), (0, 5)),
            ("Inside", (4, -2), (2, 4)),
            ("Across the bottom", (2, -2), (3, 5)),
            ("Higher and across the bottom", (3, -4), (1, 5)),
            ("Right below", (1, -2), (5, 7)),
            ("At the top", (6, -2), (0, 2)),
            ("Across the top", (7, -4), (0, 4)),
            ("Across the top with its first row", (7, -2), (-1, 1)),
            ("Across the top with its second row", (7, -3), (0, 3)),
            ("Across the top with all rows", (8, -7), (0, 7)),
            ("Across both edges", (8, -9), (-4, 5)),
            ("Above", (8, -2), (-2, 0)),
            ("Forwards across the top", (3, 4), (-2, 2)),
            ("Forwards across the bottom", (-2, 4), (3, 7)),
        ];

        for (desc, (y, cy), (top, bottom)) in cases {
            for is_copy in [true, false] {
                let block = Block::of_dib(
                    rect([0, y, 3, cy]),
                    5,
                    rect([0, 0, 9, 9]),
                    is_copy,
                    &PlaybackDeviceContext::default(),
                );

                assert_eq!(
                    edges(&block.source()),
                    [0, top, 3, bottom],
                    "{desc}"
                );
            }
        }
    }

    #[test]
    fn destinations_are_moved_like_in_gdi() {
        let blt = |source, destination, context: &_| {
            Block::stretched(rect(source), rect(destination), context)
        };
        let dib = |is_copy: bool| {
            move |source, destination, context: &_| {
                Block::of_dib(
                    rect(source),
                    9,
                    rect(destination),
                    is_copy,
                    context,
                )
            }
        };
        let context = |[m11, m12, m21, m22]: [f32; 4]| PlaybackDeviceContext {
            xform: XForm { m11, m12, m21, m22, dx: 0.0, dy: 0.0 },
            ..PlaybackDeviceContext::default()
        };
        let upright = [1.0, 0.0, 0.0, 1.0];
        let y_up = [1.0, 0.0, 0.0, -1.0];
        let half = [0.5, 0.0, 0.0, 0.5];
        let turned = [0.0, 1.0, -1.0, 0.0];
        let sheared = [[1.0, 1.0, 0.0, 1.0], [1.0, 0.0, 1.0, 1.0]];
        // The sine of a half turn is not exactly zero.
        let sine = core::f32::consts::PI.sin();
        let half_turn = [-1.0, sine, -sine, -1.0];

        // (transform, source, destination, offset of EMR_STRETCHBLT, of
        // EMR_STRETCHDIBITS with SRCCOPY and with another operation)
        let cases = [
            (upright, [0, 0, 2, 3], [0, 0, 4, 6], (0, 0), (0, 0), (0, 0)),
            (upright, [0, 0, 2, 3], [0, 0, -4, 6], (1, 0), (1, 0), (1, 0)),
            (upright, [0, 0, 2, 3], [0, 0, 4, -6], (0, 1), (0, 1), (0, 1)),
            (upright, [2, 3, -2, -3], [0, 0, -4, -6], (1, 1), (1, 1), (1, 1)),
            // The size of an axis, or of both, is the same.
            (upright, [2, 3, -2, -3], [0, 0, -2, -3], (0, 0), (1, 1), (0, 0)),
            (upright, [2, 3, -2, -3], [0, 0, -2, -6], (1, 1), (1, 1), (0, 1)),
            (upright, [2, 3, -2, -3], [0, 0, -4, -3], (1, 1), (1, 1), (1, 0)),
            (upright, [0, 0, 2, 3], [0, 0, -2, -3], (1, 1), (1, 1), (1, 1)),
            // The size counts in pixels of the device.
            (y_up, [0, 0, 2, 3], [0, 0, 2, 3], (0, 1), (0, 1), (0, 1)),
            (y_up, [0, 3, 2, -3], [0, 0, 2, 3], (0, 0), (0, 1), (0, 0)),
            (y_up, [0, 0, 2, 3], [0, 0, 2, -3], (0, 0), (0, 0), (0, 0)),
            (half, [2, 3, -2, -3], [0, 0, -4, -6], (0, 0), (1, 1), (0, 0)),
            // Halves of the position are rounded up.
            (half, [2, 3, -2, -3], [1, 0, -3, -6], (0, 0), (1, 1), (0, 0)),
            (half, [2, 3, -2, -3], [0, 1, -4, -5], (0, 0), (1, 1), (0, 0)),
            (turned, [2, 3, -2, -3], [0, 0, -4, -6], (0, 0), (0, 0), (0, 0)),
            (sheared[0], [0, 0, 2, 3], [0, 0, -4, -6], (0, 0), (0, 0), (0, 0)),
            (sheared[1], [0, 0, 2, 3], [0, 0, -4, -6], (0, 0), (0, 0), (0, 0)),
            (half_turn, [0, 0, 2, 3], [0, 0, 4, 6], (1, 1), (1, 1), (1, 1)),
            (half_turn, [0, 0, 2, 3], [0, 0, -2, -3], (0, 0), (0, 0), (0, 0)),
        ];

        for (xform, source, destination, stretched, copied, combined) in cases {
            let context = context(xform);
            let offsets = [
                blt(source, destination, &context),
                dib(true)(source, destination, &context),
                dib(false)(source, destination, &context),
            ]
            .map(|block| block.offset());

            assert_eq!(
                offsets,
                [stretched, copied, combined],
                "{xform:?}: {destination:?} <- {source:?}",
            );
        }
    }

    #[test]
    fn sources_are_moved_like_in_gdi() {
        // (description, source, size of the destination, expected edges for
        // SRCCOPY and for another operation)
        let cases = [
            ("Columns", [2, 0, -2, 1], [-2, 9], [1, 4, 3, 5], [0, 4, 2, 5]),
            ("Rows", [0, 4, 3, -3], [9, -3], [0, 2, 3, 5], [0, 1, 3, 4]),
            // Rows across the bottom are not moved to it either.
            ("Rows at the edge", [0, 2, 3, -3], [9, -3], [0, 2, 3, 5], [
                0, 3, 3, 6,
            ]),
        ];

        for (desc, source, [cx, cy], copied, combined) in cases {
            let edges = [true, false].map(|is_copy| {
                let block = Block::of_dib(
                    rect(source),
                    5,
                    rect([0, 0, cx, cy]),
                    is_copy,
                    &PlaybackDeviceContext::default(),
                );

                edges(&block.source())
            });

            assert_eq!(edges, [copied, combined], "{desc}");
        }
    }

    #[test]
    fn the_last_pixels_are_left_out_like_in_gdi() {
        let half = PlaybackDeviceContext {
            xform: XForm { m11: 0.5, m22: 0.5, ..XForm::default() },
            ..PlaybackDeviceContext::default()
        };
        let quarter = PlaybackDeviceContext {
            xform: XForm { m11: 0.25, m22: 0.25, ..XForm::default() },
            ..PlaybackDeviceContext::default()
        };
        let turned = PlaybackDeviceContext {
            xform: XForm {
                m11: 0.0,
                m12: 1.0,
                m21: -1.0,
                m22: 0.0,
                ..XForm::default()
            },
            ..PlaybackDeviceContext::default()
        };
        let none = PlaybackDeviceContext::default();

        // (description, context, size of the destination, source, expected
        // edges for EMR_STRETCHBLT, for EMR_ALPHABLEND, and for
        // EMR_STRETCHDIBITS with SRCCOPY and with another operation)
        let cases = [
            ("Both axes", &none, [1, 1], [2, 3, 4, 4], [
                [2, 3, 5, 6],
                [2, 3, 6, 7],
                [2, 2, 6, 6],
                [2, 3, 5, 6],
            ]),
            ("Columns", &none, [1, 2], [2, 3, 4, 4], [
                [2, 3, 5, 7],
                [2, 3, 6, 7],
                [2, 2, 6, 6],
                [2, 2, 5, 6],
            ]),
            ("Rows", &none, [2, 1], [2, 3, 4, 4], [
                [2, 3, 6, 6],
                [2, 3, 6, 7],
                [2, 2, 6, 6],
                [2, 3, 6, 6],
            ]),
            ("Two pixels", &none, [1, 1], [2, 3, 2, 2], [
                [2, 3, 3, 4],
                [2, 3, 4, 5],
                [2, 4, 4, 6],
                [2, 5, 3, 6],
            ]),
            ("The only pixel", &none, [1, 1], [2, 3, 1, 1], [
                [2, 3, 3, 4],
                [2, 3, 3, 4],
                [2, 5, 3, 6],
                [2, 5, 3, 6],
            ]),
            ("A mirrored source", &none, [1, 1], [5, 6, -4, -4], [
                [2, 3, 6, 7],
                [2, 3, 6, 7],
                [2, 4, 6, 8],
                [2, 4, 6, 8],
            ]),
            ("A mirrored destination", &none, [-1, -1], [2, 3, 4, 4], [
                [2, 3, 6, 7],
                [2, 3, 6, 7],
                [2, 2, 6, 6],
                [2, 2, 6, 6],
            ]),
            ("Less than a pixel", &quarter, [1, 1], [2, 3, 4, 4], [
                [2, 3, 6, 7],
                [2, 3, 6, 7],
                [2, 2, 6, 6],
                [2, 2, 6, 6],
            ]),
            ("Turned", &turned, [1, 1], [2, 3, 4, 4], [
                [2, 3, 6, 7],
                [2, 3, 6, 7],
                [2, 2, 6, 6],
                [2, 2, 6, 6],
            ]),
            ("A pixel of the device", &half, [2, 2], [2, 3, 4, 4], [
                [2, 3, 5, 6],
                [2, 3, 6, 7],
                [2, 2, 6, 6],
                [2, 3, 5, 6],
            ]),
        ];

        for (desc, context, [cx, cy], source, expected) in cases {
            let source = || rect(source);
            let destination = || rect([0, 0, cx, cy]);
            let blocks = [
                Block::stretched(source(), destination(), context),
                Block::blended(source(), destination(), context),
                Block::of_dib(source(), 9, destination(), true, context),
                Block::of_dib(source(), 9, destination(), false, context),
            ];

            assert_eq!(
                blocks.map(|block| edges(&block.source())),
                expected,
                "{desc}",
            );
        }

        // The other axis is still moved, as the block is stretched.
        let block =
            Block::stretched(rect([0, 3, 2, -3]), rect([0, 0, 1, -3]), &none);
        assert_eq!(edges(&block.source()), [0, 1, 1, 4]);
        assert_eq!(block.offset(), (0, 1));
    }

    #[test]
    fn the_edges_of_a_source_stay_in_range() {
        const MAX: i32 = i32::MAX;
        const MIN: i32 = i32::MIN;

        for (left, right) in
            [(MAX, MIN), (MIN, MAX), (MAX, MAX - 1), (MIN, MIN)]
        {
            for (top, bottom) in [(MAX, MIN), (MIN, MAX), (MIN + 1, MIN)] {
                let source = RectL { left, top, right, bottom };
                let destination =
                    RectL { right: MIN, bottom: 0, ..source.clone() };

                for scale in [1.0, 1.0e30] {
                    let context = PlaybackDeviceContext {
                        xform: XForm {
                            m11: scale,
                            m22: scale,
                            ..XForm::default()
                        },
                        ..PlaybackDeviceContext::default()
                    };

                    Block::stretched(
                        source.clone(),
                        destination.clone(),
                        &context,
                    );

                    for height in [MIN, -1, 0, 1, MAX] {
                        for is_copy in [true, false] {
                            Block::of_dib(
                                source.clone(),
                                height,
                                destination.clone(),
                                is_copy,
                                &context,
                            );
                        }
                    }
                }
            }
        }
    }
}
