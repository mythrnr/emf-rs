use crate::{converter::svg::node::Node, imports::*};

/// Steps of the coordinates of characters per pixel.
const HUNDREDTHS_PER_PIXEL: f64 = 100.0;

/// Returns a `text` element without a font that puts each character of
/// `string` at its place, or `None` if the string has to be drawn as a whole.
///
/// `places` are the offsets of the characters along the baseline and above
/// it, and the one of the end of the string behind them. `axes` are the
/// offsets in the coordinates of the element for a unit of either. The
/// fraction `share_ahead` of the string lies ahead of `reference`.
pub fn place_characters(
    string: &str,
    places: &[(f64, f64)],
    share_ahead: f64,
    axes: [(f64, f64); 2],
    reference: &wmf_core::parser::PointL,
) -> Option<Node> {
    let (end, starts) = places.split_last()?;

    // Only a record that has been parsed is sure to have a place for each
    // character.
    if starts.len() != string.chars().count()
        || !string.chars().all(stands_alone)
    {
        return None;
    }

    let [along_axis, above_axis] = axes;
    let mut content = String::with_capacity(string.len());
    let mut x = vec![];
    let mut y = vec![];

    for (c, start) in string.chars().zip(starts) {
        // The values of the attributes belong to the characters that are
        // left.
        if !Node::keeps(c) {
            continue;
        }

        let along = start.0 - share_ahead * end.0;
        let above = start.1 - share_ahead * end.1;

        // Some line breaks of two characters would become a single one.
        content.push(if c.is_ascii_whitespace() { ' ' } else { c });
        x.push(hundredths(
            f64::from(reference.x)
                + along * along_axis.0
                + above * above_axis.0,
        ));
        y.push(hundredths(
            f64::from(reference.y)
                + along * along_axis.1
                + above * above_axis.1,
        ));
    }

    // Without a value of its own, a character stays on the line of the former
    // one.
    if y.iter().all(|v| Some(v) == y.first()) {
        y.truncate(1);
    }

    let text = Node::new("text")
        .set("x", coordinates(&x)?)
        .set("y", coordinates(&y)?)
        .set("text-anchor", "start");
    // Otherwise, a viewer leaves out these spaces, and the other characters
    // take their places.
    let text = if content.starts_with(' ') || content.contains("  ") {
        text.set("xml:space", "preserve")
    } else {
        text
    };

    Some(text.add(Node::new_text(content)))
}

/// Whether a character looks the same at a place of its own. The others
/// change their form or their order along with their neighbors, or affect
/// those. Viewers also disagree on whether a character of two UTF-16 units
/// takes one or two values of an attribute.
fn stands_alone(c: char) -> bool {
    !matches!(
        c,
        // Combining marks
        '\u{0300}'..='\u{036F}'
        | '\u{FE20}'..='\u{FE2F}'
        // Hebrew, Arabic, the scripts of India and Southeast Asia, and
        // Mongolian
        | '\u{0590}'..='\u{109F}'
        | '\u{1780}'..='\u{18AF}'
        | '\u{1900}'..='\u{1CFF}'
        | '\u{A800}'..='\u{ABFF}'
        | '\u{FB1D}'..='\u{FDFF}'
        | '\u{FE70}'..='\u{FEFF}'
        // Parts of Korean syllables
        | '\u{1100}'..='\u{11FF}'
        | '\u{D7B0}'..='\u{D7FF}'
        // Characters that join others, or set their direction or variation
        | '\u{200B}'..='\u{200F}'
        | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{206F}'
        | '\u{FE00}'..='\u{FE0F}'
        | '\u{10000}'..
    )
}

/// Returns `value` in hundredths of a pixel, within the range of the other
/// coordinates.
fn hundredths(value: f64) -> i64 {
    let value = value.clamp(f64::from(i32::MIN), f64::from(i32::MAX));

    (value * HUNDREDTHS_PER_PIXEL).round() as i64
}

/// Returns the value of an attribute for a list of coordinates in hundredths
/// of a pixel, or `None` for an empty one.
fn coordinates(hundredths: &[i64]) -> Option<String> {
    let mut list = String::new();

    for value in hundredths {
        if !list.is_empty() {
            list.push(' ');
        }

        list.push_str(&(*value as f64 / HUNDREDTHS_PER_PIXEL).to_string());
    }

    (!list.is_empty()).then_some(list)
}
