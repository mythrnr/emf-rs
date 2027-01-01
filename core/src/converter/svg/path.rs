//! The path that the records of a path bracket construct.

use crate::{
    converter::svg::node::{Data, Node},
    imports::*,
};

/// The path of a device context. It has a current position of its own, which
/// does not follow a change of the transform.
#[derive(Clone, Debug, Default)]
pub(crate) struct Path {
    figures: Data,
    /// The moveto to the current position.
    position: Data,
    /// Whether a line from the current position begins a figure in any case,
    /// because nothing has been drawn since the position was moved there.
    begins_figure: bool,
    /// The moveto to the end of the last figure, while it can be continued or
    /// closed.
    end: Option<Data>,
    /// The `text` elements whose characters belong to the path. They have no
    /// paint of their own.
    texts: String,
    is_incomplete: bool,
}

impl Path {
    /// Adds the figures of a record that moves the current position to their
    /// end, or to the start of the last one if the record closes it.
    pub fn add_figures(&mut self, figures: &Data) {
        let moved_to = self.figures.append_figures(figures);

        if figures.has_segments() {
            self.end = self.figures.last_point();
            self.position = self
                .end
                .clone()
                .or_else(|| self.figures.last_start())
                .unwrap_or_default();
            self.begins_figure = false;
        }

        if let Some(position) = moved_to {
            self.move_to(position);
        }
    }

    /// Adds the glyphs of `text`, a `text` element without paint. Its
    /// characters are the numbers of glyphs in a font, which do not tell
    /// their outlines.
    pub fn add_glyphs(&mut self, text: &Node) {
        self.add_text(text);
        self.is_incomplete = true;
    }

    /// Adds the figures of a record that fails behind them, which moves the
    /// current position back.
    pub fn add_interrupted_figures(&mut self, figures: &Data) {
        let position = self.position.clone();

        self.add_figures(figures);
        self.position = position;
    }

    /// Adds the figures of a record that leaves the current position as it is.
    pub fn add_separate_figures(&mut self, figures: &Data) {
        if figures.has_segments() {
            self.figures.append_figures(figures);
            self.end = self.figures.last_point();
        }
    }

    /// Adds the characters of `text`, a `text` element without paint. Their
    /// outlines are closed.
    pub fn add_text(&mut self, text: &Node) {
        self.texts.push_str(&text.to_string());
        self.end = None;
    }

    /// Closes the last figure, unless it is closed already or characters come
    /// behind it.
    pub fn close_figure(&mut self) {
        if self.end.take().is_some() {
            self.figures = core::mem::take(&mut self.figures).close();
        }
    }

    /// Returns the path with a line from the end of each open figure to its
    /// start.
    pub fn close_open_figures(self) -> Self {
        Self { figures: self.figures.close_open_figures(), ..self }
    }

    /// Whether the path has a line or a character. A position alone does not
    /// add a point to the path of GDI.
    pub fn has_outlines(&self) -> bool {
        self.figures.has_segments() || self.has_texts()
    }

    pub fn has_texts(&self) -> bool {
        !self.texts.is_empty()
    }

    /// Returns the elements to paint. The one with the characters passes its
    /// attributes on to them.
    pub fn into_nodes(self) -> Vec<Node> {
        let mut nodes = vec![];

        if self.figures.has_segments() {
            nodes.push(Node::new("path").set("d", self.figures.to_string()));
        }

        if !self.texts.is_empty() {
            nodes.push(Node::new("g").add(Node::new_raw(self.texts)));
        }

        nodes
    }

    /// Returns the figures and the `text` elements.
    pub fn into_parts(self) -> (Data, String) {
        (self.figures, self.texts)
    }

    /// Whether GDI has outlines that are not known here: the ones of glyphs,
    /// or of a path that was too long to be saved.
    pub fn is_incomplete(&self) -> bool {
        self.is_incomplete
    }

    /// The number of bytes that the figures and the characters take up.
    pub fn len(&self) -> usize {
        self.figures.len().saturating_add(self.texts.len())
    }

    /// Moves the current position. `position` is the moveto to there.
    pub fn move_to(&mut self, position: Data) {
        self.position = position;
        self.begins_figure = true;
    }

    /// Returns what comes ahead of a line from the current position: a moveto,
    /// or nothing if the line continues the last figure.
    pub fn start(&self) -> Data {
        if !self.begins_figure && self.end.as_ref() == Some(&self.position) {
            Data::new()
        } else {
            self.position.clone()
        }
    }

    /// Takes the `text` elements out of the path.
    pub fn take_texts(&mut self) -> String {
        core::mem::take(&mut self.texts)
    }

    /// Returns what is left of a path that is too long to be saved, which is
    /// its current position.
    pub fn without_content(&self) -> Self {
        Self {
            position: self.position.clone(),
            is_incomplete: true,
            ..Self::default()
        }
    }
}
