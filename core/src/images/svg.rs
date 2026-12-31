//! An SVG drawn, a stranger's, within bounds: a few kilobytes can ask for hours of work, or for
//! all the memory. Masks in masks are drawn once for each that uses them, a filter may say how
//! many billions of times it runs, and a deep enough one overflows the stack, which ends the app.
//! So what it takes is added up before each step: before its XML is read (`read`), before what it
//! uses is put in its place (`check_uses`), and before it's drawn (`Drawing`). Past any of the
//! limits it isn't drawn: it shows as an image that didn't load. What a logo or an illustration
//! needs is far under them.

use std::collections::{HashMap, HashSet};

use anyhow::{Result, anyhow, bail, ensure};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::roxmltree::{Document, Node, NodeId, ParsingOptions};
use resvg::usvg::{self, Paint, Tree};
use simplecss::{DeclarationTokenizer, Rule, StyleSheet};

/// The largest SVG read, in bytes.
const LARGEST: usize = 4 * 1024 * 1024;
/// The most attributes a tag has: each is compared with those before it.
const MOST_ATTRIBUTES: usize = 200;
/// The most elements once each thing used is in its place, a long attribute counted as more: a
/// kilobyte or so of memory each.
const MOST_ELEMENTS: usize = 100_000;
/// The most steps taken holding elements against the rules of its style sheets.
const MOST_MATCHES: usize = 50_000_000;
/// The most elements by how deep they go: each looks for what it doesn't say in all it's in.
const MOST_LOOKUPS: usize = 4_000_000;
/// A property this long counts again for each element it's on, or in one it's on.
const LONG: usize = 1024;
/// The most characters its entities may add.
const MOST_ENTITIES: usize = 128 * 1024 * 1024;
/// How deep elements go, one used in another further down. Reading and drawing them recurses, on
/// a stack this big (`on_a_stack`).
const DEEPEST: usize = 512;
const STACK: usize = 8 * 1024 * 1024;
/// The most steps drawing takes, about a nanosecond each, or a pixel filled with one color.
const MOST_STEPS: f64 = 1.5e9;
/// The most memory the layers and patterns being drawn at once take, in bytes.
const MOST_HELD: f64 = 256. * 1024. * 1024.;

/// What `work` gives, done on a stack that's big enough for the deepest SVG: Grand Central
/// Dispatch's threads, which the app loads images on, have 512 KB. Should it panic, an error.
pub(super) fn on_a_stack<T: Send>(work: impl FnOnce() -> Result<T> + Send) -> Result<T> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("svg".into())
            .stack_size(STACK)
            .spawn_scoped(scope, work)?
            .join()
            .map_err(|_| anyhow!("the SVG can't be drawn"))?
    })
}

/// The SVG in `bytes`, reaching for nothing outside itself: the default resolver reads files by
/// their paths. An image in it isn't drawn either, as its size would go unchecked.
pub(super) fn read(bytes: &[u8]) -> Result<Tree> {
    let text = std::str::from_utf8(bytes)?;
    ensure!(text.len() <= LARGEST, "too big an SVG");
    ensure!(
        (text.split('<')).all(|tag| tag.matches('=').count() <= MOST_ATTRIBUTES),
        "an SVG with too many attributes on an element"
    );
    check_entities(text)?;
    check_namespaces(text)?;
    let options = ParsingOptions {
        allow_dtd: true,
        nodes_limit: 2 * MOST_ELEMENTS as u32,
        ..Default::default()
    };
    let xml = Document::parse_with_options(text, options)?;
    check_uses(&xml)?;
    let options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _| None),
            resolve_data: Box::new(|_, _, _| None),
        },
        ..Default::default()
    };
    Ok(Tree::from_xmltree(&xml, &options)?)
}

/// Draws `tree` on `pixmap`, unless it takes too much.
pub(super) fn draw(tree: &Tree, place: Transform, pixmap: &mut Pixmap) -> Result<()> {
    // Filters have no bound.
    ensure!(tree.filters().is_empty(), "an SVG with filters");
    let (width, height) = (f64::from(pixmap.width()), f64::from(pixmap.height()));
    let mut drawing = Drawing {
        widest: (width * 5., height * 5.),
        steps_left: MOST_STEPS,
    };
    let canvas = Canvas {
        width,
        height,
        held: 0.,
        clips: false,
    };
    drawing.group(tree.root(), place, canvas)?;
    resvg::render(tree, place, &mut pixmap.as_mut());
    Ok(())
}

/// An entity (`<!ENTITY ns "http://…">`, as Illustrator writes) is put wherever its name is, and
/// may name others in turn.
fn check_entities(text: &str) -> Result<()> {
    let Some(last) = text.rfind("<!ENTITY") else {
        return Ok(());
    };
    // Those every XML has, and characters by their numbers, are a character each.
    const PLAIN: [&str; 6] = ["amp;", "lt;", "gt;", "quot;", "apos;", "#"];
    let named = |text: &str| {
        (text.split('&').skip(1))
            .filter(|name| !PLAIN.iter().any(|plain| name.starts_with(plain)))
            .count()
    };
    // Only the last one can have others in it, once: no longer than all of it, each time.
    let used = named(&text[last..]);
    ensure!(
        named(&text[..last]) == 0
            && used.saturating_mul(used).saturating_mul(text.len()) <= MOST_ENTITIES,
        "an SVG with too much in its entities"
    );
    Ok(())
}

/// A namespace is noted again on each element in the one that has it.
fn check_namespaces(text: &str) -> Result<()> {
    let names: HashSet<&str> = (text.split("xmlns:").skip(1))
        .filter_map(|rest| rest.split(['=', ' ', '\t', '\r', '\n']).next())
        .collect();
    ensure!(names.len() <= 32, "an SVG with too many namespaces");
    Ok(())
}

/// How an element uses another, by the property that says so.
#[derive(Clone, Copy, PartialEq)]
enum How {
    /// Drawn where it is, a clip path or a mask: once, whatever's in the element.
    Once,
    /// What the element's filled or outlined with, as is all that's in it.
    Color,
    /// A marker: on each of a path's points.
    Points,
}

/// How much an element comes to, with those in it and all they use: how many elements, and how
/// deep they go.
#[derive(Clone, Copy)]
struct Size {
    count: usize,
    height: usize,
}

/// What an SVG's elements use of one another, each of which is put in its place every time.
struct Uses<'s, 'a, 'input> {
    /// Those with an id: the first is used in some places, and the last in others.
    ids: HashMap<&'a str, Vec<Node<'a, 'input>>>,
    /// The rules by which elements may use others.
    rules: Vec<&'s Rule<'a>>,
    /// What each comes to; `None` while it's being counted.
    counted: HashMap<NodeId, Option<Size>>,
}

/// Whether `xml` comes to no more than an SVG may.
fn check_uses(xml: &Document) -> Result<()> {
    let mut nodes = 0;
    let mut deepest = 0;
    let mut depths = HashMap::new();
    let mut ids: HashMap<_, Vec<_>> = HashMap::new();
    let mut sheets = Vec::new();
    for node in xml.descendants() {
        nodes += 1;
        if !node.is_element() {
            continue;
        }
        let above = node.parent().and_then(|parent| depths.get(&parent.id()));
        let depth = above.map_or(1, |depth| depth + 1);
        ensure!(depth <= DEEPEST, "an SVG nested too deep");
        depths.insert(node.id(), depth);
        deepest = deepest.max(depth);
        for attribute in node.attributes().filter(|named| named.name() == "id") {
            ids.entry(attribute.value()).or_default().push(node);
        }
        if node.tag_name().name() == "style" {
            sheets.extend(node.text());
        }
    }
    let sheet = style_sheet(&sheets)?;
    let steps = (sheet.rules.iter())
        .map(|rule| steps_of(rule, deepest))
        .fold(0, usize::saturating_add);
    let check_rules = |elements: usize| {
        let steps = steps.saturating_mul(elements);
        ensure!(steps <= MOST_MATCHES, "an SVG with too many rules");
        Ok(())
    };
    check_rules(nodes)?;
    let mut uses = Uses {
        ids,
        rules: (sheet.rules.iter())
            .filter(|rule| {
                (rule.declarations.iter()).any(|declared| How::of(declared.name).is_some())
            })
            .collect(),
        counted: HashMap::new(),
    };
    let all = uses.size(xml.root_element(), 1)?;
    check_rules(nodes + all.count)?;
    let longest = (sheet.rules.iter())
        .flat_map(|rule| &rule.declarations)
        .map(|declared| declared.value.len())
        .max();
    ensure!(
        all.count * (1 + longest.unwrap_or(0) / LONG) <= MOST_ELEMENTS,
        "an SVG with too much in its style sheets"
    );
    // What an element doesn't say is looked for on all it's in.
    ensure!(
        all.count * all.height <= MOST_LOOKUPS,
        "an SVG with too much, too deep"
    );
    Ok(())
}

/// The style sheets in `texts` as one, unless reading them takes too long: a rule's properties
/// are noted for each of its selectors, and all the rules put in order again after each sheet.
fn style_sheet<'a>(texts: &[&'a str]) -> Result<StyleSheet<'a>> {
    const MOST_NOTED: usize = 1_000_000;
    const MOST_PARSED: usize = 1_000_000_000;
    let length: usize = texts.iter().map(|text| text.len()).sum();
    let selectors = (texts.iter())
        .flat_map(|text| text.split('{'))
        .map(|between| 1 + between.matches(',').count())
        .max();
    let noted = length.saturating_mul(selectors.unwrap_or(0).max(texts.len())) / 4;
    let parsed: usize = texts.iter().map(|text| parsing(text)).sum();
    ensure!(
        noted <= MOST_NOTED && parsed <= MOST_PARSED,
        "an SVG with too much in its style sheets"
    );
    let mut sheet = StyleSheet::new();
    for text in texts {
        sheet.parse_more(text);
    }
    Ok(sheet)
}

/// How many steps reading the CSS in `text` takes: at the end of each property it's gone through
/// from its start, for the line to say something was wrong on.
fn parsing(text: &str) -> usize {
    text.len() * text.matches([':', ';', ',', '{', '}']).count()
}

/// How many steps holding an element against `rule` takes, in an SVG this deep.
fn steps_of(rule: &Rule, deepest: usize) -> usize {
    let selector = rule.selector.to_string();
    let parts = (selector.split([' ', '>', '+'])).filter(|part| !part.is_empty());
    // For each of its parts but the last, all that the element is in is gone through again.
    let around = u32::try_from(parts.count().saturating_sub(1)).unwrap_or(u32::MAX);
    let matching = (1 + selector.len() / 8).saturating_mul(deepest.saturating_pow(around));
    let declared: usize = (rule.declarations.iter())
        .map(|declared| match declared.name {
            // A dozen properties in one.
            "font" => 16,
            _ => 1 + declared.value.len() / 16,
        })
        .sum();
    matching.saturating_add(declared)
}

impl How {
    /// How the property `name` has an element use another, if it does.
    fn of(name: &str) -> Option<Self> {
        match name {
            "fill" | "stroke" => Some(Self::Color),
            "clip-path" | "mask" | "filter" => Some(Self::Once),
            name if name.starts_with("marker") => Some(Self::Points),
            _ => None,
        }
    }
}

impl<'a, 'input> Uses<'_, 'a, 'input> {
    fn size(&mut self, element: Node<'a, 'input>, depth: usize) -> Result<Size> {
        ensure!(depth <= DEEPEST, "an SVG nested too deep");
        match self.counted.insert(element.id(), None) {
            Some(Some(size)) => {
                self.counted.insert(element.id(), Some(size));
                return Ok(size);
            }
            Some(None) => bail!("an SVG with something in itself"),
            None => {}
        }
        let (mut length, mut parsed) = (0, 0);
        for attribute in element.attributes() {
            length += attribute.value().len();
            if attribute.name() == "style" {
                parsed += parsing(attribute.value());
            }
        }
        let mut size = Size {
            count: 1 + length / 32 + parsed / 10_000,
            height: 0,
        };
        size.check()?;
        let mut is_leaf = element.tag_name().name() != "use";
        for child in element.children().filter(Node::is_element) {
            is_leaf = false;
            let child = self.size(child, depth + 1)?;
            size.add(child, 1)?;
        }
        // All that's in it may read its attributes again: a long list of dashes, say.
        let inside = Size { height: 0, ..size };
        if !is_leaf {
            size.add(inside, length / LONG)?;
        }
        for (how, id) in self.used_by(element)? {
            size.count += 1;
            for used in self.ids.get(id).cloned().unwrap_or_default() {
                // What it does has no bound, and it's drawn on canvases of its own.
                ensure!(used.tag_name().name() != "filter", "an SVG with filters");
                ensure!(
                    is_leaf || how == How::Once || self.is_plain_gradient(used),
                    "an SVG with a pattern on more than a shape"
                );
                let times = match how {
                    // A point takes two characters of its path, or more.
                    How::Points => 2 + length / 2,
                    How::Once | How::Color => 1,
                };
                let used = self.size(used, depth + 1)?;
                size.add(used, times)?;
            }
        }
        size.height += 1;
        self.counted.insert(element.id(), Some(size));
        Ok(size)
    }

    /// Whether `used` is a gradient of not too many colors: it makes no difference on how many
    /// elements it is.
    fn is_plain_gradient(&self, used: Node<'a, 'input>) -> bool {
        let mut used = used;
        // One may have its colors from another, as Inkscape has them.
        for _ in 0..8 {
            if !matches!(used.tag_name().name(), "linearGradient" | "radialGradient")
                || used.children().nth(64).is_some()
            {
                return false;
            }
            let next = hrefs(used).find_map(|id| self.ids.get(id));
            match next.map(Vec::as_slice) {
                None => return true,
                Some(&[next]) => used = next,
                Some(_) => return false,
            }
        }
        false
    }

    /// What `element` itself uses: how, and its id.
    fn used_by(&self, element: Node<'a, 'input>) -> Result<Vec<(How, &'a str)>> {
        let mut used: Vec<_> = hrefs(element).map(|id| (How::Once, id)).collect();
        let mut note = |name: &str, value: &'a str| {
            if let Some(how) = How::of(name) {
                // The one its parent uses, which isn't looked for.
                ensure!(
                    how != How::Once || value.trim() != "inherit",
                    "an SVG with a clip path or a mask inherited"
                );
                used.extend(ids_in(value).map(|id| (how, id)));
            }
            Ok(())
        };
        for attribute in element.attributes() {
            if attribute.name() == "style" {
                for declared in DeclarationTokenizer::from(attribute.value()) {
                    note(declared.name, declared.value)?;
                }
            } else {
                note(attribute.name(), attribute.value())?;
            }
        }
        for rule in &self.rules {
            if rule.selector.matches(&Element(element)) {
                for declared in &rule.declarations {
                    note(declared.name, declared.value)?;
                }
            }
        }
        Ok(used)
    }
}

impl Size {
    /// With `other` in it, as many `times`.
    fn add(&mut self, other: Self, times: usize) -> Result<()> {
        self.count = (self.count).saturating_add(other.count.saturating_mul(times));
        self.height = self.height.max(other.height);
        self.check()
    }

    fn check(&self) -> Result<()> {
        ensure!(self.count <= MOST_ELEMENTS, "an SVG with too much in it");
        Ok(())
    }
}

/// An element as `usvg` holds it against a rule.
struct Element<'a, 'input>(Node<'a, 'input>);

impl simplecss::Element for Element<'_, '_> {
    fn parent_element(&self) -> Option<Self> {
        self.0.parent_element().map(Element)
    }

    fn prev_sibling_element(&self) -> Option<Self> {
        self.0.prev_sibling_element().map(Element)
    }

    fn has_local_name(&self, name: &str) -> bool {
        self.0.tag_name().name() == name
    }

    fn attribute_matches(&self, name: &str, operator: simplecss::AttributeOperator) -> bool {
        (self.0.attribute(name)).is_some_and(|value| operator.matches(value))
    }

    fn pseudo_class_matches(&self, class: simplecss::PseudoClass) -> bool {
        matches!(class, simplecss::PseudoClass::FirstChild)
            && self.0.prev_sibling_element().is_none()
    }
}

/// The ids of what `element` links to, but a link to follow (`<a>`).
fn hrefs<'a>(element: Node<'a, '_>) -> impl Iterator<Item = &'a str> {
    (element.attributes())
        .filter(move |attribute| attribute.name() == "href" && element.tag_name().name() != "a")
        .filter_map(|attribute| attribute.value().trim().strip_prefix('#'))
        .filter_map(|id| id.split(' ').next())
}

/// The ids a property's value refers to: `url(#id)`, the id in quotes or not.
fn ids_in(value: &str) -> impl Iterator<Item = &str> {
    value.match_indices("url(").filter_map(|(at, url)| {
        let rest = value[at + url.len()..].trim_start();
        let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''));
        let id = rest.trim_start_matches(['"', '\'']).trim_start();
        let id = id.strip_prefix('#')?;
        match quote {
            Some(quote) => id.split(quote).next().map(str::trim_end),
            None => id.split([' ', ')']).next(),
        }
    })
}

/// Adds up what drawing an SVG takes, going through it as `resvg` does.
struct Drawing {
    /// The most a layer is across and down: it may go past the canvas (`resvg`).
    widest: (f64, f64),
    steps_left: f64,
}

/// What's drawn on: its size in pixels, the memory held as it is, and whether it's a clip path's.
#[derive(Clone, Copy)]
struct Canvas {
    width: f64,
    height: f64,
    held: f64,
    clips: bool,
}

impl Canvas {
    fn pixels(&self) -> f64 {
        self.width * self.height
    }

    /// Another, `width` by `height`, while this one's drawn.
    fn over(self, width: f64, height: f64, clips: bool) -> Result<Self> {
        let held = self.held + width * height * 4.;
        ensure!(held <= MOST_HELD, "an SVG that takes too much memory");
        Ok(Self {
            width,
            height,
            held,
            clips,
        })
    }
}

impl Drawing {
    fn take(&mut self, steps: f64) -> Result<()> {
        self.steps_left -= steps;
        // Nor is what's no number.
        ensure!(self.steps_left >= 0., "an SVG that takes too long to draw");
        Ok(())
    }

    fn nodes(&mut self, group: &usvg::Group, place: Transform, canvas: Canvas) -> Result<()> {
        for node in group.children() {
            self.take(50.)?;
            match node {
                usvg::Node::Group(group) => self.group(group, place, canvas)?,
                usvg::Node::Path(path) => self.path(path, place, canvas)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn group(&mut self, group: &usvg::Group, place: Transform, canvas: Canvas) -> Result<()> {
        let place = place.pre_concat(group.transform());
        if !group.should_isolate() {
            return self.nodes(group, place, canvas);
        }
        let Some(bounds) = group.layer_bounding_box().transform(place) else {
            return Ok(());
        };
        let layer = match canvas.clips {
            true => canvas.over(canvas.width, canvas.height, true)?,
            false => canvas.over(
                (f64::from(bounds.width()) + 4.).min(self.widest.0),
                (f64::from(bounds.height()) + 4.).min(self.widest.1),
                false,
            )?,
        };
        self.take(layer.pixels() * 10.)?;
        self.nodes(group, place, layer)?;
        // Each clip path or mask has a canvas of its own, held while those on it are drawn.
        let mut held = layer;
        let mut clip = group.clip_path();
        while let Some(path) = clip {
            held = held.over(layer.width, layer.height, true)?;
            self.take(layer.pixels() * 10.)?;
            self.nodes(path.root(), place.pre_concat(path.transform()), held)?;
            clip = path.clip_path();
        }
        let mut held = layer;
        let mut mask = group.mask();
        while let Some(this) = mask {
            held = held.over(layer.width, layer.height, false)?;
            self.take(layer.pixels() * 10.)?;
            self.nodes(this.root(), place, held)?;
            mask = this.mask();
        }
        Ok(())
    }

    fn path(&mut self, path: &usvg::Path, place: Transform, canvas: Canvas) -> Result<()> {
        if !path.is_visible() {
            return Ok(());
        }
        // The lines of the canvas its edges cross, and its length before it's put in its place.
        let (mut crossed, mut length) = (0., 0.);
        let points = path.data().points();
        for [from, to] in points.array_windows() {
            let (x, y) = (f64::from(to.x - from.x), f64::from(to.y - from.y));
            let down = x * f64::from(place.ky) + y * f64::from(place.sy);
            crossed += down.abs().min(canvas.height);
            length += x.hypot(y);
        }
        let covered = (path.stroke_bounding_box().transform(place)).map_or(0., |bounds| {
            f64::from(bounds.width()).min(canvas.width)
                * f64::from(bounds.height()).min(canvas.height)
        });
        let points = points.len() as f64;
        if let Some(fill) = path.fill() {
            self.take(crossed * 16. + points * 50.)?;
            self.paint(fill.paint(), covered, place, canvas)?;
        }
        if let Some(stroke) = path.stroke() {
            let (across, down) = place.get_scale();
            let width = f64::from(stroke.width().get() * across.max(down)).min(canvas.height);
            // Past a million dashes, there's no stroke.
            let dashes = stroke.dasharray().map_or(0., |dashes| {
                let dash = dashes.iter().sum::<f32>() / dashes.len() as f32;
                (length / f64::from(dash)).min(1e6)
            });
            self.take(crossed * 40. + (points + dashes) * (100. + width * 32.))?;
            self.paint(stroke.paint(), covered, place, canvas)?;
        }
        Ok(())
    }

    /// Fills `covered` pixels.
    fn paint(
        &mut self,
        paint: &Paint,
        covered: f64,
        place: Transform,
        canvas: Canvas,
    ) -> Result<()> {
        match paint {
            Paint::Color(_) => self.take(covered),
            Paint::LinearGradient(_) | Paint::RadialGradient(_) => self.take(covered * 5.),
            Paint::Pattern(pattern) => {
                let (across, down) = place.pre_concat(pattern.transform()).get_scale();
                let rect = pattern.rect();
                let tile = canvas.over(
                    f64::from(rect.width() * across).round(),
                    f64::from(rect.height() * down).round(),
                    false,
                )?;
                self.take(covered * 15. + tile.pixels())?;
                self.nodes(pattern.root(), Transform::from_scale(across, down), tile)
            }
        }
    }
}
