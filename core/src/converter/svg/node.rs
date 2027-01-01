use crate::imports::*;

#[derive(Clone, Debug)]
pub struct Node {
    typ: NodeType,
    inner: Vec<Node>,
    attrs: BTreeMap<String, String>,
}

#[derive(Clone, Debug)]
enum NodeType {
    Node(String),
    /// Markup that is already serialized, written without escaping.
    Raw(String),
    Text(String),
}

#[allow(clippy::needless_pass_by_value)]
impl Node {
    pub fn new(name: impl ToString) -> Self {
        Self {
            typ: NodeType::Node(name.to_string()),
            inner: vec![],
            attrs: BTreeMap::new(),
        }
    }

    /// Wraps markup produced by serializing other nodes.
    pub fn new_raw(markup: String) -> Self {
        Self {
            typ: NodeType::Raw(markup),
            inner: vec![],
            attrs: BTreeMap::new(),
        }
    }

    pub fn new_text(value: impl ToString) -> Self {
        Self {
            typ: NodeType::Text(value.to_string()),
            inner: vec![],
            attrs: BTreeMap::new(),
        }
    }
}

#[allow(clippy::needless_pass_by_value)]
impl Node {
    /// Whether this is an element called `name`.
    pub fn is_element(&self, name: &str) -> bool {
        matches!(&self.typ, NodeType::Node(v) if v == name)
    }

    pub fn add(mut self, node: Node) -> Self {
        if matches!(self.typ, NodeType::Node(_)) {
            self.inner.push(node);
        }

        self
    }

    pub fn set(mut self, name: impl ToString, value: impl ToString) -> Self {
        if matches!(self.typ, NodeType::Node(_)) {
            self.attrs.insert(name.to_string(), value.to_string());
        }

        self
    }

    /// Whether `c` stays in the text and the attributes of a document. The
    /// other characters would produce invalid SVG.
    pub fn keeps(c: char) -> bool {
        // The only control characters XML 1.0 permits are #x9 / #xA / #xD.
        let is_control = matches!(
            c,
            '\x00'..='\x08' | '\x0B' | '\x0C' | '\x0E'..='\x1F',
        );
        // Unicode noncharacters that XML 1.0 forbids: U+FDD0-U+FDEF and
        // U+xFFFE / U+xFFFF in each plane.
        let is_nonchar = matches!(c, '\u{FDD0}'..='\u{FDEF}')
            || (c as u32 & 0xFFFE) == 0xFFFE;

        !is_control && !is_nonchar
    }

    fn escape_text(value: impl ToString) -> String {
        let s = value.to_string();
        let mut out = String::with_capacity(s.len());

        for c in s.chars().filter(|c| Self::keeps(*c)) {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                _ => out.push(c),
            }
        }

        out
    }

    fn escape_attr(value: impl ToString) -> String {
        Self::escape_text(value).replace('"', "&quot;").replace('\'', "&apos;")
    }
}

impl core::fmt::Display for Node {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match &self.typ {
            NodeType::Node(name) => {
                write!(f, "<{name}")?;

                for (k, v) in &self.attrs {
                    write!(f, r#" {k}="{}""#, Self::escape_attr(v))?;
                }

                write!(f, ">")?;

                for child in &self.inner {
                    write!(f, "{child}")?;
                }

                write!(f, "</{name}>")
            }
            NodeType::Raw(markup) => f.write_str(markup),
            NodeType::Text(value) => {
                write!(f, "{}", Self::escape_text(value))
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Data(String);

impl Data {
    /// The commands of lines and curves.
    const SEGMENTS: [char; 2] = ['L', 'C'];

    pub fn new() -> Self {
        Self::default()
    }

    /// Whether there are lines or curves, and not only the positions at
    /// which figures start.
    pub fn has_segments(&self) -> bool {
        self.0.contains(Self::SEGMENTS)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The length of the path data in bytes.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    fn push_command(&mut self, cmd: char, param: &Parameters) {
        if !self.0.is_empty() {
            self.0.push(' ');
        }

        self.0.push(cmd);
        self.0.push(' ');
        self.0.push_str(&param.0);
    }

    /// Adds the commands of `other` behind those of `self`.
    pub fn append(mut self, other: &Self) -> Self {
        if !self.0.is_empty() && !other.0.is_empty() {
            self.0.push(' ');
        }

        self.0.push_str(&other.0);
        self
    }

    /// Adds the lines and curves of `other`, but not the positions behind them,
    /// at which no figure starts. Returns the moveto to the last of those.
    pub fn append_figures(&mut self, other: &Self) -> Option<Self> {
        let behind = other.0.rsplit(Self::SEGMENTS).next()?;
        let (figures, positions) = match behind.find('M') {
            Some(at) => other.0.split_at(other.0.len() - behind.len() + at),
            None => (other.0.as_str(), ""),
        };
        let figures = figures.trim_end();

        if !self.0.is_empty() && !figures.is_empty() {
            self.0.push(' ');
        }

        self.0.push_str(figures);

        Self(positions.to_owned()).last_start()
    }

    /// Closes the current figure. Empty path data has none, and a
    /// close command at its start would make it invalid.
    ///
    /// https://www.w3.org/TR/SVG/paths.html#PathDataClosePathCommand
    pub fn close(mut self) -> Self {
        if !self.0.is_empty() {
            self.0.push_str(" Z");
        }

        self
    }

    /// Closes every figure that is still open. A figure without lines and
    /// curves has nothing to close: with round or square line caps,
    /// closing it would make it visible as a dot.
    pub fn close_open_figures(&self) -> Self {
        self.0
            .split('M')
            .map(str::trim)
            .filter(|figure| !figure.is_empty())
            .fold(Self::new(), |data, figure| {
                let is_open =
                    figure.contains(Self::SEGMENTS) && !figure.ends_with('Z');
                let data = data.move_to(figure);

                if is_open { data.close() } else { data }
            })
    }

    /// Returns a moveto to the last point, or `None` if the last figure is
    /// closed.
    pub fn last_point(&self) -> Option<Self> {
        if self.0.ends_with('Z') {
            return None;
        }

        let mut values = self.0.rsplit(' ');
        let (y, x) = (values.next()?, values.next()?);

        Some(Self::new().move_to(format!("{x} {y}")))
    }

    /// Returns the moveto of the last figure.
    pub fn last_start(&self) -> Option<Self> {
        let (_, figure) = self.0.rsplit_once('M')?;
        let position = figure.split(Self::SEGMENTS).next()?;

        Some(Self::new().move_to(position.trim()))
    }

    /// https://www.w3.org/TR/SVG/paths.html#PathDataCubicBezierCommands
    pub fn curve_to(mut self, param: impl Into<Parameters>) -> Self {
        self.push_command('C', &param.into());
        self
    }

    /// https://www.w3.org/TR/SVG/paths.html#PathDataLinetoCommands
    pub fn line_to(mut self, param: impl Into<Parameters>) -> Self {
        self.push_command('L', &param.into());
        self
    }

    /// https://www.w3.org/TR/SVG/paths.html#PathDataMovetoCommands
    pub fn move_to(mut self, param: impl Into<Parameters>) -> Self {
        self.push_command('M', &param.into());
        self
    }
}

impl core::fmt::Display for Data {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug)]
pub struct Parameters(String);

impl From<String> for Parameters {
    fn from(v: String) -> Self {
        Self(v)
    }
}

impl From<&str> for Parameters {
    fn from(v: &str) -> Self {
        Self(v.to_owned())
    }
}

impl From<Vec<String>> for Parameters {
    fn from(v: Vec<String>) -> Self {
        Self(v.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_that_xml_forbids_are_left_out() {
        // (characters, whether they stay)
        let cases = [
            ("\u{0}\u{1}\u{8}", false),
            ("\t\n", true),
            ("\u{B}\u{C}", false),
            ("\r", true),
            ("\u{E}\u{1F}", false),
            (" ", true),
            ("\u{FDCF}", true),
            ("\u{FDD0}\u{FDEF}", false),
            ("\u{FDF0}\u{FFFD}", true),
            ("\u{FFFE}\u{FFFF}", false),
            ("\u{10000}", true),
            ("\u{1FFFE}\u{1FFFF}", false),
            ("\u{10FFFE}\u{10FFFF}", false),
        ];

        for (string, stays) in cases {
            let expected = if stays { string } else { "" };

            for c in string.chars() {
                assert_eq!(Node::keeps(c), stays, "{c:?}");
            }

            assert_eq!(
                Node::new_text(string).to_string(),
                expected,
                "{string:?}",
            );
        }
    }
}
