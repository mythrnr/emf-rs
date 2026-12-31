use crate::{converter::svg::node::Node, imports::*};

/// The SVG document under construction.
///
/// Nodes are serialized as soon as they are added. A node tree takes
/// several times the memory of its markup, and a metafile can add an
/// element with a record of a few bytes.
#[derive(Clone, Debug, Default)]
pub(crate) struct Document {
    definitions: String,
    // Ids of the nodes that `identify` has handed out.
    content_ids: BTreeSet<String>,
    elements: String,
    // The `clip-path` attribute of the group that is open in `elements`.
    clip: Option<String>,
    // The markup of the areas that `lay_paper` has put below all elements.
    paper: BTreeSet<String>,
    // Tracks how many SVG elements have already been emitted under each
    // EMF record number. Records like POLYPOLYGON / POLYPOLYLINE expand
    // into multiple sub-shapes; without per-record counters they would
    // collide on the same `elem{record_number}` id and produce SVG that
    // violates the id-uniqueness constraint.
    record_element_counts: BTreeMap<usize, usize>,
}

impl Document {
    fn append(markup: &mut String, node: &Node) {
        use core::fmt::Write;

        write!(markup, "{node}").expect("writing to a String should not fail");
    }

    /// Hashes the markup of `node` with 64-bit FNV-1a, which is stable
    /// across platforms and releases, so the output is reproducible.
    fn content_hash(node: &Node) -> u64 {
        use core::fmt::Write;

        const OFFSET_BASIS: u64 = 0xCBF2_9CE4_8422_2325;
        const PRIME: u64 = 0x0000_0100_0000_01B3;

        struct Fnv1a(u64);

        impl Write for Fnv1a {
            fn write_str(&mut self, s: &str) -> core::fmt::Result {
                for byte in s.bytes() {
                    self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(PRIME);
                }

                Ok(())
            }
        }

        let mut hasher = Fnv1a(OFFSET_BASIS);
        write!(hasher, "{node}").expect("hashing should not fail");

        hasher.0
    }

    /// Adds `definition` to the `defs` element, unless it already
    /// contains an identical one, and returns the id.
    pub fn define(&mut self, definition: Node) -> String {
        let (id, definition) = self.identify(definition);

        if let Some(definition) = definition {
            Self::append(&mut self.definitions, &definition);
        }

        id
    }

    /// Gives `node` an id derived from its content. Returns the id with
    /// the node to insert into the document, or with `None` when an
    /// identical node was handed out before and can be referred to.
    ///
    /// SVGs that are inlined into one HTML page share a single id
    /// namespace, so with ids that are only unique within a document, a
    /// reference could resolve to a different node of another one.
    pub fn identify(&mut self, node: Node) -> (String, Option<Node>) {
        let id = format!("shared-{:016x}", Self::content_hash(&node));
        let is_new = self.content_ids.insert(id.clone());
        let node = is_new.then(|| node.set("id", &id));

        (id, node)
    }

    /// Clips the elements that are added from here on to `clip`, the value
    /// of a `clip-path` attribute.
    ///
    /// The elements go into a group. An element with a transform would
    /// apply it to a clip path of its own as well.
    pub fn clip_to(&mut self, clip: Option<String>) {
        if self.clip == clip {
            return;
        }

        if self.clip.is_some() {
            self.elements.push_str("</g>");
        }

        if let Some(clip) = &clip {
            // A reference to an id needs no escaping.
            self.elements.push_str(r#"<g clip-path=""#);
            self.elements.push_str(clip);
            self.elements.push_str(r#"">"#);
        }

        self.clip = clip;
    }

    /// Makes the page white within `area`, below all elements.
    ///
    /// GDI combines colors with those of the page. A blend mode has nothing
    /// to combine with where the document is transparent, and shows the
    /// blended colors as they are.
    pub fn lay_paper(&mut self, area: Node, clip: Option<String>) {
        let area = area.set("fill", "#FFFFFF").set("stroke", "none");
        let area = match clip {
            Some(clip) => area.set("clip-path", clip),
            None => area,
        };

        self.paper.insert(area.to_string());
    }

    // The first emission for a record keeps `id="elem{N}"`; subsequent
    // emissions get `id="elem{N}-1"`, `id="elem{N}-2"`, ... The suffix
    // form lets call sites address individual sub-shapes (e.g. one
    // sub-polygon of a POLYPOLYGON) while keeping the prefix stable as
    // the EMF record identifier.
    pub fn push_element(&mut self, record_number: usize, element: Node) {
        let count =
            self.record_element_counts.entry(record_number).or_insert(0);
        let id = if *count == 0 {
            format!("elem{record_number}")
        } else {
            format!("elem{record_number}-{count}")
        };

        *count += 1;
        Self::append(&mut self.elements, &element.set("id", id));
    }

    /// Adds an element that is blended with everything below it.
    ///
    /// A group with a clip path is isolated from what is below, so the
    /// blend mode and `clip`, the value of a `clip-path` attribute, have to
    /// be on the same element.
    pub fn push_blended_element(
        &mut self,
        record_number: usize,
        element: Node,
        mode: &str,
        clip: Option<String>,
    ) {
        let group = Node::new("g")
            .set("style", format!("mix-blend-mode: {mode};"))
            .add(element);
        let group = match clip {
            Some(clip) => group.set("clip-path", clip),
            None => group,
        };

        self.clip_to(None);
        self.push_element(record_number, group);
    }

    /// Serializes the document with the given `viewBox` attribute.
    pub fn render(mut self, view_box: &str) -> String {
        self.clip_to(None);

        let mut root = Node::new("svg")
            .set("xmlns", "http://www.w3.org/2000/svg")
            .set("viewBox", view_box);

        if !self.definitions.is_empty() {
            root = root
                .add(Node::new("defs").add(Node::new_raw(self.definitions)));
        }

        for area in self.paper {
            root = root.add(Node::new_raw(area));
        }

        root.add(Node::new_raw(self.elements)).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pattern(width: u32) -> Node {
        Node::new("pattern").set("width", width.to_string())
    }

    #[test]
    fn renders_definitions_before_elements() {
        let mut document = Document::default();
        document.push_element(1, Node::new("rect"));
        // The id is the FNV-1a hash of `<pattern width="10"></pattern>`.
        document.define(pattern(10));

        assert_eq!(
            document.render("0 0 1 2"),
            concat!(
                r#"<svg viewBox="0 0 1 2" xmlns="http://www.w3.org/2000/svg">"#,
                r#"<defs><pattern id="shared-b2ce2338f9e8ec90" width="10">"#,
                r#"</pattern></defs><rect id="elem1"></rect></svg>"#,
            ),
        );
    }

    #[test]
    fn escapes_text_and_attributes_exactly_once() {
        let mut document = Document::default();
        document.push_element(
            1,
            Node::new("text").set("a", "<&\"").add(Node::new_text("<&>")),
        );

        assert!(document.render("0 0 1 2").contains(
            r#"<text a="&lt;&amp;&quot;" id="elem1">&lt;&amp;&gt;</text>"#
        ),);
    }

    #[test]
    fn omits_defs_without_definitions() {
        assert_eq!(
            Document::default().render("0 0 1 2"),
            r#"<svg viewBox="0 0 1 2" xmlns="http://www.w3.org/2000/svg"></svg>"#,
        );
    }

    #[test]
    fn shares_only_identical_definitions() {
        let mut document = Document::default();
        let narrow = document.define(pattern(10));
        let wide = document.define(pattern(20));

        assert_ne!(narrow, wide);
        assert_eq!(document.define(pattern(10)), narrow);
        assert_eq!(document.definitions.matches("<pattern ").count(), 2);
    }

    #[test]
    fn definition_ids_do_not_depend_on_the_document() {
        let mut first = Document::default();
        let mut second = Document::default();
        second.define(pattern(20));

        assert_eq!(first.define(pattern(10)), second.define(pattern(10)));
    }

    #[test]
    fn hands_out_identical_nodes_only_once() {
        let mut document = Document::default();
        let (id, first) = document.identify(pattern(10));
        let (repeated_id, repeated) = document.identify(pattern(10));
        let (other_id, other) = document.identify(pattern(20));

        let markup = first.expect("a new node must be returned").to_string();
        assert!(markup.contains(&format!(r#"id="{id}""#)), "{markup}");
        assert_eq!(repeated_id, id);
        assert!(repeated.is_none());
        assert_ne!(other_id, id);
        assert!(other.is_some());
        // Only `define` writes to the `defs` element.
        assert!(document.definitions.is_empty());
    }

    #[test]
    fn groups_elements_with_the_same_clip_path() {
        let mut document = Document::default();
        let clip = |id: &str| Some(format!("url(#{id})"));

        for (record_number, clip) in
            [(1, None), (2, clip("a")), (3, clip("a")), (4, clip("b"))]
        {
            document.clip_to(clip);
            document.push_element(record_number, Node::new("rect"));
        }

        assert!(document.render("0 0 1 2").ends_with(concat!(
            r#"<rect id="elem1"></rect>"#,
            r#"<g clip-path="url(#a)"><rect id="elem2"></rect>"#,
            r#"<rect id="elem3"></rect></g>"#,
            r#"<g clip-path="url(#b)"><rect id="elem4"></rect></g></svg>"#,
        )),);
    }

    #[test]
    fn blended_elements_are_not_isolated_by_a_clip_path() {
        let mut document = Document::default();
        let clip = Some("url(#a)".to_owned());
        document.clip_to(clip.clone());
        document.push_element(1, Node::new("rect"));
        document.push_blended_element(2, Node::new("image"), "screen", clip);
        document.push_blended_element(3, Node::new("image"), "screen", None);

        assert!(document.render("0 0 1 2").ends_with(concat!(
            r#"<g clip-path="url(#a)"><rect id="elem1"></rect></g>"#,
            r#"<g clip-path="url(#a)" id="elem2" "#,
            r#"style="mix-blend-mode: screen;"><image></image></g>"#,
            r#"<g id="elem3" style="mix-blend-mode: screen;">"#,
            r#"<image></image></g></svg>"#,
        )),);
    }

    #[test]
    fn paper_is_below_all_elements() {
        let mut document = Document::default();
        document.define(pattern(10));
        document.push_element(1, Node::new("path"));

        // Laying the same paper twice makes no difference.
        for _ in 0..2 {
            document.lay_paper(Node::new("rect"), None);
            document.lay_paper(Node::new("rect"), Some("url(#a)".to_owned()));
        }

        assert!(document.render("0 0 1 2").ends_with(concat!(
            r##"</defs><rect clip-path="url(#a)" fill="#FFFFFF" "##,
            r##"stroke="none"></rect><rect fill="#FFFFFF" stroke="none">"##,
            r#"</rect><path id="elem1"></path></svg>"#,
        )),);
    }

    #[test]
    fn numbers_the_elements_of_each_record() {
        let mut document = Document::default();
        for record_number in [1, 1, 2, 1] {
            document.push_element(record_number, Node::new("path"));
        }

        assert_eq!(
            document.elements,
            concat!(
                r#"<path id="elem1"></path>"#,
                r#"<path id="elem1-1"></path>"#,
                r#"<path id="elem2"></path>"#,
                r#"<path id="elem1-2"></path>"#,
            ),
        );
    }
}
