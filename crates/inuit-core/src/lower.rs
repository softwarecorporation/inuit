//! The reader that turns View IR into a [`Screen`].
//!
//! View IR is what `crepus native ir` writes and what Space puts into its
//! guest. The reader takes it with the JSON object that binds it and resolves
//! every `if`, every `forEach` and every bound text, so the layout engine
//! never meets a binding.

use core::fmt::Write as _;

use crate::color;
use crate::json::{self, Json, JsonError, Model};
use crate::scratch::{Full, Scratch, ScratchVec};
use crate::edit;
use crate::theme;
use crate::tree::{
    unknown_kind, unsupported_expression, Align, Axis, Caret, Edges, Family, Fit, FontAxes, Justify, Kind, Node, ReadError,
    Role, Row, Screen, Selection, Semantics, Size, Style, Warning, MAX_SCALE, MAX_TRIANGLES, ROOT, VIEW_IR_VERSION,
};

// A style can come from View IR or from the model's interaction state. Read
// either in place: copying the overrides would grow the frame's arena.
#[derive(Clone, Copy)]
enum StyleSource<'a> {
    View(Json<'a>),
    State(Model<'a>),
}

impl<'a> StyleSource<'a> {
    fn field(self, key: &str) -> Option<Self> {
        match self {
            Self::View(v) => v.field(key).map(Self::View),
            Self::State(v) => v.field(key).map(Self::State),
        }
    }

    fn fields(self) -> impl Iterator<Item = (&'a str, Self)> {
        let (ir, model) = match self {
            Self::View(v) => (v.fields(), &[][..]),
            Self::State(Model::Obj(fields)) => (&[][..], fields),
            _ => (&[][..], &[][..]),
        };
        ir.iter().map(|f| (f.key, Self::View(f.value)))
            .chain(model.iter().map(|&(key, v)| (key, Self::State(v))))
    }

    fn classes(self) -> impl Iterator<Item = &'a str> {
        let (ir, model) = match self {
            Self::View(v) => (v.arr(), &[][..]),
            Self::State(v) => (&[][..], v.arr()),
        };
        ir.iter().filter_map(|c| c.str()).chain(model.iter().filter_map(|c| c.str()))
    }

    fn scalar(self) -> Json<'a> {
        match self {
            Self::View(v) => v,
            Self::State(v) => v.scalar(),
        }
    }
}

fn pressed_fill(base: Json<'_>, hover: Option<StyleSource<'_>>) -> color::Color {
    #[inline(never)]
    fn background(style: StyleSource<'_>) -> Option<color::Color> {
        color_through(style.field("backgroundColor")?.scalar().str()?).filter(|&c| color::alpha(c) != 0)
    }
    let fill = background(StyleSource::View(base)).or_else(|| hover.and_then(background));
    inuit_inaug::pressed_ink(fill.unwrap_or(0))
}

/// Logical width selects adaptive classes before lengths become device pixels.
#[derive(Clone, Copy)]
pub struct Viewport {
    pub width: f32,
    pub scale: f32,
}

impl From<f32> for Viewport {
    fn from(scale: f32) -> Self { Self { width: 0., scale } }
}

/// Reads View IR version 7 with the context that binds it.
///
/// `context` is a JSON object, or `None`. Passing just a scale in device
/// pixels per point selects the narrowest width. Everything lives in `scratch`. Strings
/// of the screen are borrowed from the two documents, which must live as long.
pub fn read_view_ir<'a>(
    ir: &'a [u8],
    context: Option<&'a [u8]>,
    viewport: impl Into<Viewport>,
    scratch: &mut Scratch<'a>,
) -> Result<Screen<'a>, ReadError> {
    read_for_cache(ir, context, viewport, scratch).map(|(screen, _)| screen)
}

/// Also report whether replacing a nonempty string with another nonempty
/// string can affect drawing only through directly bound text. Conditions
/// see the same truth value and events do not participate in drawing.
/// Meshes always return false because snapshots omit their geometry classes.
pub fn read_for_cache<'a>(
    ir: &'a [u8],
    context: Option<&'a [u8]>,
    viewport: impl Into<Viewport>,
    scratch: &mut Scratch<'a>,
) -> Result<(Screen<'a>, bool), ReadError> {
    read(ir, context, viewport.into(), scratch, false, None, None, None, &mut |_, _, _| Ok(()))
}

/// Give the editor the resolved binding before masking. No clear value is
/// stored in the display tree, its debug output or a retained layout.
pub fn read_with_fields<'a>(
    ir: &'a [u8], context: Option<&'a [u8]>, viewport: impl Into<Viewport>, scratch: &mut Scratch<'a>,
    secure_field: &mut dyn FnMut(&'a str, &'a str),
) -> Result<(Screen<'a>, bool), ReadError> {
    read_for_measurement(ir, context, viewport.into(), scratch, None, None, secure_field)
}

/// Live controls also need their loop scopes. Keep this metadata out of
/// headless replay and the guest's fixed layout arena.
#[cfg(not(target_os = "none"))]
pub fn read_with_rows<'a>(
    ir: &'a [u8], context: Option<&'a [u8]>, viewport: impl Into<Viewport>, scratch: &mut Scratch<'a>,
    rows: &mut &'a [Row<'a>],
    secure_field: &mut dyn FnMut(&'a str, &'a str),
) -> Result<(Screen<'a>, bool), ReadError> {
    read_for_measurement(ir, context, viewport.into(), scratch, Some(rows), None, secure_field)
}

/// Optionally report just the em sizes that cannot be recovered from device
/// pixels. Indices refer to the grouped tree, not the order in the document.
#[doc(hidden)]
pub fn read_for_measurement<'a>(
    ir: &'a [u8], context: Option<&'a [u8]>, viewport: Viewport, scratch: &mut Scratch<'a>,
    rows: Option<&mut &'a [Row<'a>]>, points: Option<&mut &'a [(u32, f32)]>,
    secure_field: &mut dyn FnMut(&'a str, &'a str),
) -> Result<(Screen<'a>, bool), ReadError> {
    read_with_source(ir, context, viewport, scratch, rows, points, None, secure_field)
}

/// As `read_for_measurement`, optionally reporting escaped model values,
/// their body offsets and encoded byte lengths while parsing the context.
#[doc(hidden)]
pub fn read_with_source<'a>(
    ir: &'a [u8], context: Option<&'a [u8]>, viewport: Viewport, scratch: &mut Scratch<'a>,
    rows: Option<&mut &'a [Row<'a>]>, points: Option<&mut &'a [(u32, f32)]>,
    escaped: Option<&mut dyn FnMut(&'a str, usize, usize)>, secure_field: &mut dyn FnMut(&'a str, &'a str),
) -> Result<(Screen<'a>, bool), ReadError> {
    read(ir, context, viewport, scratch, true, rows, points, escaped, &mut |path, text, _| {
        secure_field(path, text);
        Ok(())
    })
}

/// Resolve a secure editor by its final node index. Grouping siblings changes
/// those indices, so keep the bindings by path until grouping has finished.
pub fn read_for_edit<'a>(
    ir: &'a [u8], context: Option<&'a [u8]>, viewport: impl Into<Viewport>, scratch: &mut Scratch<'a>, focused: u32,
) -> Result<(Screen<'a>, Option<&'a str>), ReadError> {
    let mut fields = ScratchVec::with_capacity(scratch, 0)?;
    let (screen, _) = read(ir, context, viewport.into(), scratch, false, None, None, None, &mut |path, text, arena| fields.push(arena, (path, text)))?;
    let source = screen.node(focused).and_then(|node| fields.into_slice().iter()
        .find(|(path, _)| *path == node.path).map(|(_, text)| *text));
    Ok((screen, source))
}

type SecureField<'a, 'f> = dyn FnMut(&'a str, &'a str, &mut Scratch<'a>) -> Result<(), Full> + 'f;

fn read<'a>(
    ir: &'a [u8], context: Option<&'a [u8]>, Viewport { width, scale }: Viewport, scratch: &mut Scratch<'a>,
    live: bool,
    rows: Option<&mut &'a [Row<'a>]>,
    points: Option<&mut &'a [(u32, f32)]>,
    escaped: Option<&mut dyn FnMut(&'a str, usize, usize)>,
    secure_field: &mut SecureField<'a, '_>,
) -> Result<(Screen<'a>, bool), ReadError> {
    if !(scale > 0.0 && scale <= MAX_SCALE) {
        return Err(ReadError::BadScale(scale));
    }
    let ir = json::parse(ir, scratch)?;
    let version = ir.field("version").and_then(Json::num).ok_or(ReadError::NoVersion)?;
    if version != f64::from(VIEW_IR_VERSION) {
        return Err(ReadError::OtherVersion(version));
    }
    let root = match ir.field("root") {
        Some(Json::Arr(nodes)) => nodes,
        _ => return Err(ReadError::NoRoot),
    };
    let context = match context {
        Some(bytes) if bytes.iter().any(|byte| !byte.is_ascii_whitespace()) => {
            json::model_with_source(bytes, scratch, escaped)?
        }
        _ => Model::Null,
    };
    // The data of a screen is one JSON object. A screen is refused for
    // anything else; a binding it lacks only draws nothing.
    if !matches!(context, Model::Obj(_) | Model::Null) {
        return Err(ReadError::NotAnObject);
    }

    let producer = ir.field("producer").and_then(Json::str);
    let mut lower = Lower {
        secure_field,
        points: if points.is_some() { Some(ScratchVec::with_capacity(scratch, 0)?) } else { None },
        action: Action::default(),
        nodes: ScratchVec::with_capacity(scratch, root.len().saturating_add(1))?,
        warnings: ScratchVec::new(scratch)?,
        pictures: ScratchVec::new(scratch)?,
        paths: ScratchVec::with_capacity(scratch, 0)?,
        context,
        scale,
        tier: inuit_inaug::viewport_tier(width) as u8,
        dark: context.field("inuit").and_then(|v| v.field("appearance")).and_then(Model::str) == Some("dark"),
        template: producer == Some("inuit-crepus"),
        gpui: cfg!(feature = "gpui-press") && producer == Some("inuit-gpui"),
        fixed_row: false,
        mesh_classes: false,
        #[cfg(not(target_os = "none"))]
        styles: RowStyles::default(),
        #[cfg(not(target_os = "none"))]
        location: rows.is_some().then_some([0; json::MAX_DEPTH as usize]),
        rows: ScratchVec::with_capacity(scratch, 0)?,
        inherited: Inherited::default(),
        // Live frames insert empty interaction maps even before any input.
        live,
        direct: context.field("inuit").is_none_or(|state| live && matches!(state,
            Model::Obj([] | [("fields", Model::Obj([]))]))),
    };
    lower.nodes.push(scratch, root_node(scale))?;
    for (index, node) in root.iter().enumerate() {
        lower.node(*node, None, ROOT, 1, index as u32, None, None, root, scratch)?;
    }
    // Only the indices need the old order. Give the grouping space back
    // before allocating the label links that stay with the screen.
    let (len, map) = group_children(lower.nodes.as_mut_slice(), &mut scratch.temporary())?;
    if let Some(sizes) = &mut lower.points {
        for (index, _) in sizes.as_mut_slice() { *index = map[*index as usize]; }
        sizes.as_mut_slice().sort_unstable_by_key(|p| p.0);
    }
    for row in lower.rows.as_mut_slice() { row.index = map[row.index] as usize; }
    let paths = lower.paths.as_mut_slice();
    for (index, _) in paths.iter_mut() { *index = map[*index as usize]; }
    paths.sort_unstable_by_key(|p| p.0);
    link_labels(&mut lower.nodes.as_mut_slice()[..len], scratch)?;
    if let (Some(out), Some(sizes)) = (points, lower.points) { *out = sizes.into_slice(); }
    if let Some(rows) = rows { *rows = lower.rows.into_slice(); }
    let nodes = &lower.nodes.into_slice()[..len];
    let screen = Screen { nodes, images: lower.pictures.into_slice(), paths: lower.paths.into_slice(), warnings: lower.warnings.into_slice(), scale };
    let has_mesh = lower.mesh_classes && validate_meshes(nodes)?;
    Ok((screen, lower.direct && !has_mesh))
}

fn validate_meshes(nodes: &[Node<'_>]) -> Result<bool, ReadError> {
    let mut has_mesh = false;
    for (index, node) in nodes.iter().enumerate() {
        let at = index as u32;
        if node.classes.is_empty() { continue; }
        if node.is_mesh_object() && !nodes.get(node.parent as usize).is_some_and(Node::is_mesh) {
            return Err(ReadError::BadField { at, field: "triangle" });
        }
        if node.checked_camera().map_err(|field| ReadError::BadField { at, field })?.is_none() {
            continue;
        }
        has_mesh = true;
        if node.kind != Kind::Stack || node.child_count == 0 || node.style.corners.is_some() {
            return Err(ReadError::BadField { at, field: "mesh-3d" });
        }
        let mut count = 0;
        for at in node.children() {
            let object = nodes.get(at as usize).ok_or(ReadError::BadField { at, field: "mesh object" })?;
            let faces = object.triangle_count();
            if faces == 0 || faces > MAX_TRIANGLES - count || object.triangles().count() != faces {
                return Err(ReadError::BadField { at, field: "triangle" });
            }
            count += faces;
            if object.child_count != 0 || !matches!(object.kind, Kind::Stack | Kind::Button | Kind::Spacer)
                || object.style.isolated() || object.style.gradient.is_some()
                || object.style.background.map(color::alpha) != Some(255) {
                return Err(ReadError::BadField { at, field: "mesh object" });
            }
            for class in object.classes {
                let class = class.str().ok_or(ReadError::BadField { at, field: "classes" })?;
                if let Some((name, values)) = class.split_once("-[") && name != "triangle" && values.contains(',') {
                    return Err(ReadError::BadField { at, field: "mesh shape" });
                }
            }
        }
    }
    Ok(has_mesh)
}

/// Puts the children of every node next to each other.
///
/// Nodes are read in the order a person reads the tree, and there the children
/// of a node are separated by the families of earlier children. The layout
/// engine wants the children of a node in one run. Assign their final indices
/// before moving any node so the traversal can still use the original indices.
fn group_children<'a>(source: &mut [Node<'_>], scratch: &mut Scratch<'a>) -> Result<(usize, &'a [u32]), ReadError> {
    if source.is_empty() { return Err(ReadError::NoRoot); }
    // Prepending children in reverse keeps siblings in document order without
    // storing a tail for every parent.
    let first = scratch.filled(source.len(), u32::MAX)?;
    let next = scratch.filled(source.len(), u32::MAX)?;
    for (index, node) in source.iter().enumerate().skip(1).rev() {
        let parent = node.parent as usize;
        // A child is read after its parent, and the root's own children have
        // the screen's role nowhere else.
        if node.role == Role::Screen || parent >= index {
            continue;
        }
        next[index] = first[parent];
        first[parent] = index as u32;
    }
    let map = scratch.filled(source.len(), u32::MAX)?;
    map[0] = 0;
    let mut position = 1u32;
    // The work is kept on an explicit stack so that a deep tree cannot overflow
    // the call stack.
    let stack = scratch.filled(source.len(), 0u32)?;
    let mut depth = 0usize;
    stack[depth] = ROOT;
    depth += 1;
    while depth > 0 {
        depth -= 1;
        let at = stack[depth];
        let parent = map[at as usize];
        let first_child = position;
        let mut child = first[at as usize];
        while child != u32::MAX {
            map[child as usize] = position;
            source[child as usize].parent = parent;
            position += 1;
            stack[depth] = child;
            depth += 1;
            child = next[child as usize];
        }
        source[at as usize].first_child = first_child;
        source[at as usize].child_count = position - first_child;
    }
    // Keep the map for paths, rows and point sizes. The traversal stack is
    // free to track each node's destination as we swap it into place.
    let destinations = stack;
    destinations.copy_from_slice(map);
    for i in 0..source.len() {
        while destinations[i] != u32::MAX && destinations[i] as usize != i {
            let to = destinations[i] as usize;
            source.swap(i, to);
            destinations.swap(i, to);
        }
    }
    Ok((position as usize, map))
}

// Resolve after grouping: forward references are legal and grouping changes IDs.
fn link_labels<'a>(nodes: &mut [Node<'a>], scratch: &mut Scratch<'a>) -> Result<(), Full> {
    for i in 1..nodes.len() {
        let Some(label) = nodes[i].semantics.filter(|s| !s.html_for.is_empty()) else { continue };
        // A raw expression keeps the label's wrapper around its text.
        if nodes[i].role == Role::Group && nodes[i].name.is_empty() && nodes[i].child_count == 1 {
            let child = &nodes[nodes[i].first_child as usize];
            let name = child.name.trim();
            if child.role == Role::Text && !name.is_empty() {
                nodes[i].name = name;
            }
        }
        let key = label.html_for.strip_prefix('#').unwrap_or(label.html_for);
        let mut candidates = nodes.iter().enumerate().filter(|(_, n)| {
            matches!(n.role, Role::Input | Role::Button) && n.key == key
        });
        let Some((first, _)) = candidates.next() else { continue };
        let target = if nodes[first].parent == nodes[i].parent { first } else {
            candidates.find(|(_, n)| n.parent == nodes[i].parent).map_or(first, |(j, _)| j)
        };
        let control = nodes[target].semantics.copied().unwrap_or_default();
        if control.labelled_by != 0 { continue; }
        nodes[i].semantics = scratch.filled(1, Semantics { label_for: target as u32, ..*label })?.first();
        nodes[target].semantics = scratch.filled(1, Semantics { labelled_by: i as u32, ..control })?.first();
        if !nodes[i].name.trim().is_empty() && !control.explicit_name {
            nodes[target].name = nodes[i].name;
        }
    }
    Ok(())
}

/// The node that holds the whole screen: a column that fills the viewport.
fn root_node(scale: f32) -> Node<'static> {
    Node {
        kind: Kind::Stack,
        role: Role::Screen,
        semantics: None,
        axis: Axis::Column,
        spacing: 0.0,
        align: Align::Stretch,
        justify: Justify::Start,
        style: Style {
            width: Size::Fill,
            height: Size::Fill,
            background: Some(theme::SCREEN_BACKGROUND),
            ..Style::plain_text(scale)
        },
        classes: &[],
        disabled: false,
        name: "",
        focused: false,
        focus_ring: false,
        pressed: false,
        scroll: 0.0,
        text: "",
        inline: &[],
        muted: false,
        multiline: false,
        placeholder_color: None,
        src: "",
        bind: "",
        event: "",
        key: "screen",
        path: "screen",
        caret: None,
        parent: ROOT,
        first_child: 1,
        child_count: 0,
    }
}

struct Lower<'a, 'f> {
    secure_field: &'f mut SecureField<'a, 'f>,
    points: Option<ScratchVec<'a, (u32, f32)>>,
    action: Action<'a>,
    nodes: ScratchVec<'a, Node<'a>>,
    warnings: ScratchVec<'a, Warning<'a>>,
    pictures: ScratchVec<'a, crate::tree::Image<'a>>,
    paths: ScratchVec<'a, (u32, &'a [inuit_inaug::PathCommand])>,
    context: Model<'a>,
    scale: f32,
    tier: u8,
    dark: bool,
    template: bool,
    gpui: bool,
    /// The first turn has not encountered anything that can change its node count.
    fixed_row: bool,
    mesh_classes: bool,
    #[cfg(not(target_os = "none"))]
    styles: RowStyles<'a>,
    #[cfg(not(target_os = "none"))]
    location: Option<[u32; json::MAX_DEPTH as usize]>,
    rows: ScratchVec<'a, Row<'a>>,
    /// What the nodes around this one have said about text, which reaches the
    /// text inside them as a stylesheet's do.
    inherited: Inherited,
    live: bool,
    direct: bool,
}

#[cfg(not(target_os = "none"))]
type RowStyle<'a> = (&'a [json::Field<'a>], Kind, Style, Inherited);

// A small working set for alternating templates, local to one read. Keep
// these copies off the freestanding guest's fixed stack.
#[cfg(not(target_os = "none"))]
#[derive(Default)]
struct RowStyles<'a> {
    recent: [Option<RowStyle<'a>>; 4],
    next: usize,
}

/// What a node's style names about text. A child that names nothing about one
/// of these takes it from the nearest node above that names it, as `font-semibold`
/// or `text-red-500` on a box reaches the text inside the box.
#[derive(Clone, Copy, Default)]
struct Inherited {
    /// Points, validated before scaling.
    font_size: Option<f32>,
    font_weight: Option<u16>,
    axes: FontAxes,
    letter_spacing: Option<f32>,
    family: Option<Family>,
    color: Option<crate::color::Color>,
    line_height: Option<Leading>,
}

impl FontAxes {
    fn inherit(self, outer: Self) -> Self {
        Self {
            width: self.width.or(outer.width),
            slant: self.slant.or(outer.slant),
            optical_size: self.optical_size.or(outer.optical_size),
            italic: self.italic.or(outer.italic),
        }
    }
}

/// What a class that names a leading gives: a number of points, or a multiple
/// of the size of the font.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Leading {
    /// This many points.
    Points(f32),
    /// This many times the size of the font.
    Multiple(f32),
}

impl Leading {
    // Classless IR loses the unit. Native's named multiples end at loose (2),
    // while the ordinary spacing scale starts at 4 points.
    fn numeric(value: f32) -> Self {
        if value > 2.0 { Self::Points(value) } else { Self::Multiple(value) }
    }
}

// Native writes both spacing values and font multiples to the same numeric
// field. The retained class distinguishes even leading-px from leading-none.
/// Reads a class that names a leading, as `leading-5` or `leading-[1.5]`.
pub fn leading(class: &str) -> Option<Leading> {
    let value = class.strip_prefix("leading-")?;
    let height = match value {
        "none" => Leading::Multiple(1.0),
        "tight" => Leading::Multiple(1.25),
        "snug" => Leading::Multiple(1.375),
        "normal" => Leading::Multiple(1.5),
        "relaxed" => Leading::Multiple(1.625),
        "loose" => Leading::Multiple(2.0),
        "px" => Leading::Points(1.0),
        _ => {
            if let Some(inner) = value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
                if let Some(px) = inner.strip_suffix("px") {
                    Leading::Points(px.parse().ok()?)
                } else {
                    Leading::numeric(inner.parse().ok()?)
                }
            } else {
                Leading::Points(value.parse::<f32>().ok()? * 4.0)
            }
        }
    };
    let (Leading::Points(n) | Leading::Multiple(n)) = height;
    n.is_finite().then_some(height)
}

/// One turn of a `forEach` loop, which says how the nodes of its body are
/// named. `alone` says that the node is the only child of the body, which
/// then takes the name of the item itself, as `rows[1]` is. The other children
/// of a body are named from the item and their own place in it, as
/// `rows[1].#0` is.
#[derive(Clone, Copy)]
struct Turn<'a> {
    /// The binding of the list the loop runs over, as the template writes it.
    list: &'a str,
    position: usize,
    alone: bool,
}

/// A loop item or a read-only declaration. Both shadow earlier names, but
/// only a loop item supplies a row identity and a writable model address.
struct Scope<'a, 'p> {
    local: bool,
    name: &'a str,
    #[cfg(not(target_os = "none"))]
    items: &'a [(&'a str, usize)],
    value: Model<'a>,
    path: &'a str,
    enumerations: usize,
    parent: Option<&'p Scope<'a, 'p>>,
}

impl<'a, 'p> Scope<'a, 'p> {
    fn row(&self) -> Option<&Scope<'a, 'p>> {
        if self.local { self.parent.and_then(Self::row) } else { Some(self) }
    }

    /// The scope that gives `name` its meaning: the nearest one that has it.
    fn holding(&self, name: &str) -> Option<&Scope<'a, 'p>> {
        if self.name == name {
            Some(self)
        } else {
            self.parent.and_then(|parent| parent.holding(name))
        }
    }

    fn find(&self, name: &str) -> Option<Model<'a>> {
        self.holding(name).map(|scope| scope.value)
    }
}

impl<'a> Lower<'a, '_> {
    /// Keeps the pixels of a picture the context holds.
    fn picture(&mut self, name: &'a str, from: Model<'a>, scratch: &mut Scratch<'a>) -> Result<(), ReadError> {
        let bad = || ReadError::BadField { at: 1, field: "rgba" };
        let dimension = |key| {
            let value = from.field(key)?.num()?;
            let n = value as u32;
            (n > 0 && f64::from(n) == value).then_some(n)
        };
        let width = dimension("width").ok_or_else(bad)?;
        let height = dimension("height").ok_or_else(bad)?;
        let samples = from.field("rgba").map(Model::arr).unwrap_or(&[]);
        let size = (width as usize).checked_mul(height as usize).and_then(|n| n.checked_mul(4));
        if size != Some(samples.len()) { return Err(bad()); }
        let pixels = scratch.alloc(samples.len(), 1)?;
        for (byte, sample) in pixels.iter_mut().zip(samples) {
            *byte = sample.num().filter(|v| (0.0..=255.0).contains(v)).ok_or_else(bad)? as u8;
        }
        self.pictures.push(scratch, crate::tree::Image { name, width, height, pixels })?;
        Ok(())
    }

    /// Notes something, naming a word of the View IR in the middle.
    fn warn_around(
        &mut self,
        node: u32,
        before: &str,
        middle: &str,
        after: &str,
        scratch: &mut Scratch<'a>,
    ) -> Result<(), ReadError> {
        let text = concat_through(scratch, &[before, middle, after])?;
        self.warnings.push(scratch, Warning { node, text })?;
        Ok(())
    }

    /// Reads one View IR node and everything under it into the screen.
    ///
    /// `index` is the node's place among `siblings`, the children it is read
    /// with. `turn` is the turn of a loop that stands over the node.
    /// `named` is the key a conditional or loop chose for the node, which
    /// comes before the name the node would otherwise take, and after an `id`
    /// of its own.
    #[allow(clippy::too_many_arguments)]
    fn node(
        &mut self,
        node: Json<'a>,
        scope: Option<&Scope<'a, '_>>,
        parent: u32,
        depth: u8,
        index: u32,
        turn: Option<Turn<'a>>,
        named: Option<&'a str>,
        siblings: &'a [Json<'a>],
        scratch: &mut Scratch<'a>,
    ) -> Result<(), ReadError> {
        if depth >= json::MAX_DEPTH {
            return Err(ReadError::Json(JsonError::TooDeep));
        }
        let at = (self.nodes.len() as u32).max(1);
        #[cfg(not(target_os = "none"))]
        if let Some(location) = &mut self.location { location[depth as usize] = index; }
        let kind = node.field("kind").and_then(Json::str).ok_or(ReadError::NoKind { at })?;

        if matches!(kind, "if" | "let") {
            self.fixed_row = false;
            let local;
            let (branches, scope) = if kind == "let" {
                // A changed context can supply a missing default or change
                // which value a later declaration captures. Never rebind in place.
                self.direct = false;
                let name = node.field("name").and_then(Json::str).filter(|s| !s.is_empty())
                    .ok_or(ReadError::BadField { at, field: "name" })?;
                if node.field("default").and_then(Json::bool) == Some(true) && self.lookup(name, scope).is_ok() {
                    ("children", scope)
                } else {
                    let value = match (node.field("literal"), node.field("bind").and_then(Json::str)) {
                        (Some(Json::Str(s)), None) => Model::Str(s),
                        (Some(Json::Bool(b)), None) => Model::Bool(b),
                        (Some(Json::Null), None) => Model::Null,
                        (None, Some(path)) => self.declaration(path, scope, at, scratch)?,
                        _ => return Err(ReadError::BadField { at, field: "let" }),
                    };
                    local = Scope { local: true, name, value, path: "", enumerations: 0, parent: scope,
                        #[cfg(not(target_os = "none"))]
                        items: scope.map_or(&[], |s| s.items),
                    };
                    ("children", Some(&local))
                }
            } else {
                let condition = node.field("condition").and_then(Json::str).unwrap_or("");
                let chosen = self.condition(condition, scope, at, scratch)?;
                #[cfg(not(target_os = "none"))]
                if !chosen && let Some(location) = &mut self.location { location[depth as usize] |= 1 << 31; }
                (if chosen { "thenChildren" } else { "elseChildren" }, scope)
            };
            let children = node.field(branches).map(Json::arr).unwrap_or(&[]);
            // A conditional leaves its children where it stood. Each takes the
            // name of a direct child at its place in the branch, and the only
            // child of a loop's only child takes the name of the item. A name
            // is not free when a direct sibling has it, or when a node already
            // read under the same parent took it. The child then takes the
            // name of the conditional itself, a dot, and its own, as `#1.#0`
            // does for the first child of a conditional that is the second
            // child of its parent. A conditional under another one is such a
            // child: it keeps the name chosen for it, and the names it gives
            // its children start from that name. A name that is taken as well
            // is lengthened by the child's own until it is free.
            let alone = children.len() == 1 && turn.is_some_and(|turn| turn.alone);
            for (position, child) in children.iter().enumerate() {
                let turn = if children.len() == 1 { turn } else { turn.map(|turn| Turn { alone: false, ..turn }) };
                let direct = siblings.get(position).is_some_and(|sibling| {
                    position != index as usize
                        && !matches!(sibling.field("kind").and_then(Json::str), Some("if" | "forEach" | "let"))
                        && id_of(*sibling).is_none()
                });
                let chosen = if alone {
                    None
                } else {
                    let plain = unnamed_through(scratch, position as u32, turn)?;
                    if !(direct || self.taken(parent, plain)) {
                        None
                    } else {
                        let own = match named {
                            Some(own) => own,
                            None => unnamed_through(scratch, index, turn)?,
                        };
                        let plain = unnamed_through(scratch, position as u32, None)?;
                        let mut key = concat_through(scratch, &[own, ".", plain])?;
                        while self.taken(parent, key) {
                            key = concat_through(scratch, &[key, ".", plain])?;
                        }
                        Some(key)
                    }
                };
                self.node(*child, scope, parent, depth + 1, position as u32, turn, chosen, children, scratch)?;
            }
            return Ok(());
        }

        if kind == "forEach" {
            // A nested list may be shorter on the next turn of its parent.
            self.fixed_row = false;
            let bind = node.field("bind").and_then(Json::str).unwrap_or("");
            let item_name = node.field("itemName").and_then(Json::str).unwrap_or("item");
            // A loop over a list the data does not hold has no items.
            let items = match self.held(bind, scope, at, scratch)? {
                Some(Model::Arr(items)) => items,
                Some(_) => return Err(unsupported_expression(at, bind)),
                None => &[],
            };
            let body = node.field("itemBody").map(Json::arr).unwrap_or(&[]);
            // Each item is named by where its list lies in the context and by
            // its position in it, so that a binding inside the loop can be
            // written to: `rows[1]` for the second item of `rows`.
            let (source, enumerations) = list_source_through(bind.trim());
            let list = self.address(source, scope, scratch)?;
            // The keys of the body name the list as the template writes it,
            // as `rows[1]` does, and that name is unique under the parent while
            // no other loop stands over this one. A loop read in the body of
            // another loop lands under a parent that every turn of that loop
            // shares, so `group.tags[0]` would come back for every group. Its
            // keys then name the list by where it lies in the context, as
            // `groups[1].tags[0]` does, or by the item of the outer loop when
            // the list is the context's own.
            let named = match (turn, scope.and_then(Scope::row)) {
                // A shared middle list has one model address but several
                // visible copies. Carry its display name into the next loop.
                (Some(turn), Some(outer)) if outer.parent.and_then(Scope::row).is_some() => {
                    let key = unnamed_through(scratch, 0, Some(Turn { alone: true, ..turn }))?;
                    match list.strip_prefix(outer.path) {
                        Some("") => key,
                        Some(rest) if rest.starts_with('.') => concat_through(scratch, &[key, rest])?,
                        _ => concat_through(scratch, &[key, ".", bind])?,
                    }
                }
                (Some(_), Some(_)) if list != source => list,
                (Some(_), Some(outer)) => concat_through(scratch, &[outer.path, ".", bind])?,
                _ => bind,
            };
            // A conditional can expand into several keys. Let it choose its
            // own names even when it is the only child in the template.
            let only = match body { [child] => child.field("kind").and_then(Json::str), _ => None };
            let reuse = only.is_some() && named == list && !matches!(only, Some("if" | "let"));
            // Inline pictures need the item's address even without a writable field.
            let needs_path = reuse || only != Some("text");
            let first = self.nodes.len();
            let count = items.len();
            // Path-specific style overrides can hide later rows.
            self.fixed_row = count > 1 && self.context.field("inuit").is_none_or(|state| {
                ["hover", "focus", "pressed", "disabled"].iter().all(|group| state.field(group).is_none())
            });
            for (position, item) in items.iter().enumerate() {
                let path = if needs_path { item_address_through(scratch, list, position)? } else { "" };
                #[cfg(not(target_os = "none"))]
                let items: &[_] = if self.location.is_some() {
                    let outer = scope.map_or(&[][..], |s| s.items);
                    scratch.init_with(outer.len() + 1, |i| if i == 0 { (list, position) } else { outer[i - 1] })?
                } else { &[] };
                let scope = Scope { local: false, name: item_name, value: *item, path, enumerations, parent: scope,
                    #[cfg(not(target_os = "none"))]
                    items,
                };
                let turn = Turn { list: named, position, alone: body.len() == 1 };
                // Nested arrays use a dot for the model and brackets for the key.
                let key = (reuse && path.ends_with(']')).then_some(path);
                for (index, child) in body.iter().enumerate() {
                    self.node(*child, Some(&scope), parent, depth + 1, index as u32, Some(turn), key, body, scratch)?;
                }
                if self.fixed_row {
                    self.fixed_row = false;
                    let per_item = self.nodes.len() - first;
                    self.nodes.skip_growth(scratch, first.saturating_add(count.saturating_mul(per_item)))?;
                }
            }
            return Ok(());
        }

        let source = kind;
        let (kind, role) = match kind.as_bytes() {
            b"progress" | b"picker" | b"tabs" | b"stack" => (Kind::Stack, Role::Group),
            // GPUI's invisible leaves still measure as text, but contribute
            // neither a reader row nor a name to an enclosing button.
            #[cfg(feature = "gpui-layout-text")]
            b"text" if node.field("_gpuiLayoutOnly").and_then(Json::bool) == Some(true) => (Kind::Text, Role::Group),
            b"text" => (Kind::Text, Role::Text),
            b"button" => (Kind::Button, Role::Button),
            b"spacer" => (Kind::Spacer, Role::Group),
            b"divider" => (Kind::Divider, Role::Group),
            b"scroll" => (Kind::Scroll, Role::List),
            b"list" => (Kind::List, Role::List),
            b"listItem" => (Kind::ListItem, Role::ListItem),
            b"input" => (Kind::Input, Role::Input),
            b"image" => (Kind::Image, Role::Image),
            _ => return Err(unknown_kind(at, kind)),
        };

        let id = id_of(node);
        let key = match (id.or(named), turn, scope.and_then(Scope::row)) {
            (Some(id), _, _) => Some(id),
            (None, None, _) => None,
            // A conditional may still yield one child. Its item address is
            // the display key only for the same list and bracket notation.
            (None, Some(Turn { list, alone: true, .. }), Some(item))
                if item.path.ends_with(']') && item.path.rsplit_once('[').is_some_and(|(base, _)| base == list) => Some(item.path),
            _ => Some(unnamed_through(scratch, index, turn)?),
        };
        let parent_path = self.nodes.as_slice().get(parent as usize).map_or("", |parent| parent.path);
        let (separator, suffix) = match key {
            Some(name) => ("/", name),
            None => ("/#", decimal_through(scratch, index as usize)?),
        };
        let path = concat_through(scratch, &[parent_path, separator, suffix])?;
        // Authored ids (including decoded ones) and positional keys belong
        // to this path. Keep a loop's own item address when it supplies the key.
        let key = match (id, key) {
            (None, Some(item)) => item,
            _ => &path[parent_path.len() + 1..],
        };
        let outer = self.inherited;
        let Some((mut semantics, spoken)) = self.push_node(node, scope, parent, at, kind, role, key, path, scratch)? else {
            return Ok(());
        };
        if matches!(kind, Kind::Stack | Kind::Scroll | Kind::List | Kind::ListItem) {
            let children = match source {
                "progress" => self.progress(node, at, scope, &mut semantics, scratch)?,
                "picker" | "tabs" => {
                    self.direct = false;
                    let bind = node.field("bind").and_then(Json::str).unwrap_or("");
                    if !bind.is_empty() && !is_path_through(bind) {
                        return Err(unsupported_expression(at, bind));
                    }
                    let selected = self.lookup(bind, scope).ok().and_then(Model::str);
                    let event = node.field("onChange").and_then(Json::str).unwrap_or(self.address(bind, scope, scratch)?);
                    let field = if source == "tabs" { "tabs" } else { "options" };
                    let Some(Json::Arr(options)) = node.field(field) else {
                        return Err(ReadError::BadField { at, field: if source == "tabs" { "tabs array" } else { "options array" } });
                    };
                    let choices = scratch.filled(options.len(), ("", "", ""))?;
                    let mut count = 0;
                    let mut active_tab = None;
                    for (index, option) in options.iter().enumerate() {
                        let label = if option.field("labelParts").is_some() {
                            self.label(*option, None, scope, at, scratch)?
                        } else { self.choice_text(*option, "label", scope, at)? };
                        let icon = if option.field("icon").is_some() {
                            self.choice_text(*option, "icon", scope, at)?
                        } else { "" };
                        let value = if option.field("valueFromLabel").and_then(Json::bool) == Some(true) {
                            let key = option_value(label, scratch)?;
                            if key.is_empty() && !label.trim().is_empty() {
                                unnamed(scratch, index as u32, None)?
                            } else { key }
                        } else { self.choice_text(*option, "value", scope, at)? };
                        if value.trim().is_empty() { continue; }
                        if source == "tabs" && (count == 0 || selected == Some(value)) {
                            active_tab = Some((value, *option));
                        }
                        choices[count] = (value, label, icon);
                        count += 1;
                    }
                    let choices = &choices[..count];
                    let disabled = self.nodes.as_slice()[at as usize].disabled || event.trim().is_empty();
                    {
                        let mut temporary = scratch.temporary();
                        let keys = temporary.init_with(choices.len(), |i| choices[i].0)?;
                        keys.sort_unstable();
                        if keys.windows(2).any(|pair| pair[0] == pair[1]) {
                            let field = if source == "tabs" { "unique tab values" } else { "duplicate picker value" };
                            return Err(ReadError::BadField { at, field });
                        }
                    }
                    if source == "tabs" {
                        let value = active_tab.map(|(key, _)| key);
                        let buttons = choice_buttons(choices, value, event, disabled, "", scratch)?;
                        let header = Json::Obj(scratch.put_slice(&[
                            json::Field { key: "kind", value: Json::Str("stack") },
                            json::Field { key: "axis", value: Json::Str("row") },
                            json::Field { key: "role", value: Json::Str("tablist") },
                            json::Field { key: "children", value: Json::Arr(buttons) },
                        ])?);
                        let panel = match active_tab.and_then(|(_, tab)| tab.field("children")) {
                            Some(Json::Arr(panel)) => panel,
                            None => &[],
                            _ => return Err(ReadError::BadField { at, field: "tab children array" }),
                        };
                        &*scratch.init_with(panel.len() + 1, |i| if i == 0 { header } else { panel[i - 1] })?
                    } else {
                        choice_buttons(choices, selected, event, disabled, "radio", scratch)?
                    }
                }
                _ => node.field("children").map(Json::arr).unwrap_or(&[]),
            };
            for (index, child) in children.iter().enumerate() {
                self.node(*child, scope, at, depth + 1, index as u32, None, None, children, scratch)?;
            }
        } else if kind == Kind::Button {
            self.button_content(node, scope, at, depth, scratch)?;
        }
        self.inherited = outer;
        if let Some(entry) = self.nodes.as_mut_slice().get_mut(at as usize) {
            // Match empty strings by length instead of calling general string
            // equality for every field of every ordinary node.
            let authored = !matches!(semantics, Semantics {
                explicit_name: false, role: "", icon: "", form_name: "", input_type: "", value: "",
                min: "", max: "", step: "", required: false, invalid: false, html_for: "",
                label_for: 0, labelled_by: 0, edit_events: ["", ""], progress: false,
            });
            #[cfg(not(target_os = "none"))]
            if let Some(location) = &self.location
                && (semantics.edit_events != ["", ""]
                    // A declared handler can temporarily resolve to an empty event.
                    || (kind == Kind::Input && ["onInput", "onChange"].iter().any(|key| node.field(key).and_then(Json::str).is_some()))
                    || entry.inline.iter().any(|run| run.link.is_some()) || (scope.and_then(Scope::row).is_some()
                    && (matches!(role, Role::Button | Role::Input | Role::Text | Role::Image) || authored))) {
                // Even outside lists, links and edit handlers can share an id.
                let template = scratch.put_slice(&location[1..=depth as usize])?;
                let items = scope.map_or(&[][..], |scope| scope.items);
                self.rows.push(scratch, Row { index: at as usize, template, items })?;
            }
            if !spoken.is_empty() { entry.name = spoken; }
            if authored {
                entry.semantics = scratch.filled(1, semantics)?.first();
            }
        }
        Ok(())
    }

    // Finish constructing the node before descending, so each ancestor does
    // not keep a full Node and its style temporaries on the guest stack.
    #[allow(clippy::too_many_arguments)]
    fn push_node(
        &mut self,
        node: Json<'a>,
        scope: Option<&Scope<'a, '_>>,
        parent: u32,
        at: u32,
        kind: Kind,
        role: Role,
        key: &'a str,
        path: &'a str,
        scratch: &mut Scratch<'a>,
    ) -> Result<Option<(Semantics<'a>, &'a str)>, ReadError> {
        // The compiler writes complete presentations in increasing width order.
        // Bindings, identity, events and children always come from the original.
        let visual = node.field("adaptive").and_then(|list| list.arr().iter().rev().find(|v| {
            v.field("tier").and_then(Json::num).is_some_and(|n| n <= f64::from(self.tier))
                && v.field("dark").and_then(Json::bool).is_none_or(|dark| dark == self.dark)
        })).copied().unwrap_or(node);
        let base = visual.field("style").unwrap_or(Json::Null);
        let disabled = match node.field("disabled") {
            Some(Json::Bool(flag)) => flag,
            Some(Json::Str(condition)) => {
                self.fixed_row = false;
                self.condition(condition, scope, at, scratch)?
            }
            _ => false,
        };
        let control = matches!(kind, Kind::Input | Kind::Button);
        let state = self.context.field("inuit").unwrap_or(Model::Null);
        let pressed = control && !disabled && state.field("pressPath").and_then(Model::str) == Some(path);
        let style_for = |group| self.state(group, path).map(StyleSource::State);
        // Explicit ids can repeat. The host resolves a single stop in reading
        // order before the children are grouped for layout.
        let focusable = control && !disabled && state.field("focusNode").and_then(Model::num).is_none_or(|n| n == at as f64);
        let focus = if focusable { style_for("focus") } else { None };
        let (hover, active) = if disabled {
            (None, style_for("disabled").or_else(|| visual.field("disabledStyle").map(StyleSource::View)))
        } else {
            (style_for("hover"), style_for("pressed"))
        };
        let (mut style, named) = self.style(base, [hover, focus, active], scope, at, kind, scratch)?;
        // Inuit's fixed overlay uses the leading margins as offsets from its origin.
        if (style.margin.left < 0.0 || style.margin.top < 0.0)
            && self.nodes.as_slice().get(parent as usize).is_some_and(|node| node.style.overlay)
        {
            return Err(ReadError::BadField { at, field: "overlay offset" });
        }
        // Clickable GPUI divs use button input without a native pressed fill.
        if pressed && active.is_none() && !(self.gpui && kind == Kind::Button) {
            style.background = Some(pressed_fill(base, hover));
        }
        if style.hidden {
            return Ok(None);
        }
        if style.isolated() {
            let mut ancestor = parent;
            let mut groups = 0;
            let mut filtered = false;
            while ancestor != ROOT {
                let node = &self.nodes.as_slice()[ancestor as usize];
                groups += usize::from(node.style.isolated());
                filtered |= node.style.blur != 0;
                ancestor = node.parent;
            }
            if groups >= 8 {
                self.warn_around(at, "more than eight nested groups: ", "group effects", " ignored", scratch)?;
                style.opacity = 1.;
                style.blur = 0;
                style.rotate = 0.;
                style.scale = [1.; 2];
            } else if style.blur > 64 || (filtered && style.blur != 0) {
                let reason = if filtered { "nested blur" } else { "blur above 64 device pixels" };
                self.warn_around(at, "", reason, " ignored", scratch)?;
                style.blur = 0;
            }
        }
        // Text inherits each property, including each axis, independently.
        let outer = self.inherited;
        style.axes = named.axes.inherit(outer.axes);
        style.letter_spacing = named.letter_spacing.or(outer.letter_spacing).unwrap_or(0.0);
        if matches!(kind, Kind::Text | Kind::Input | Kind::Button) {
            if let Some(points) = named.font_size.or(outer.font_size) {
                style.font_size = points * self.scale;
            }
            style.font_weight = named.font_weight.or(outer.font_weight).unwrap_or(style.font_weight);
            if let Some(family) = named.family.or(outer.family) {
                style.family = family;
            }
            if let Some(color) = named.color.or(outer.color) {
                style.color = color;
            }
        }
        if let Some(height) = named.line_height.or(outer.line_height) {
            style.line_height = Some(match height {
                Leading::Points(points) => self.pixels(points, at)?,
                Leading::Multiple(n) => {
                    let pixels = n * style.font_size;
                    if !pixels.is_finite() || pixels < 0.0 {
                        return Err(ReadError::BadField { at, field: "lineHeight" });
                    }
                    pixels
                }
            });
        }
        self.inherited = Inherited {
            font_size: named.font_size.or(outer.font_size),
            font_weight: named.font_weight.or(outer.font_weight),
            axes: style.axes,
            letter_spacing: named.letter_spacing.or(outer.letter_spacing),
            family: named.family.or(outer.family),
            color: named.color.or(outer.color),
            line_height: named.line_height.or(outer.line_height),
        };

        let mut out = Node {
            kind,
            role,
            semantics: None,
            axis: Axis::Column,
            spacing: 0.0,
            align: Align::Stretch,
            justify: Justify::Start,
            style,
            classes: base.field("classes").map(Json::arr).unwrap_or(&[]),
            disabled,
            name: "",
            focused: focusable && state.field("focusPath").and_then(Model::str) == Some(path),
            focus_ring: focus.is_some(),
            pressed,
            scroll: 0.0,
            text: "",
            inline: &[],
            muted: false,
            multiline: kind == Kind::Input && node.field("multiline").and_then(Json::bool) == Some(true),
            placeholder_color: None,
            src: "",
            bind: "",
            event: "",
            key,
            path,
            caret: None,
            parent,
            first_child: 0,
            child_count: 0,
        };

        let mut semantics = Semantics::default();
        let mut spoken = "";
        let progress = node.field("kind").and_then(Json::str) == Some("progress");
        for field in base.fields().iter().chain(node.fields()) {
            let dest = match field.key {
                "value" | "max" if progress => continue,
                "ariaLabel" | "aria-label" => &mut spoken,
                "role" => &mut semantics.role,
                "formName" => &mut semantics.form_name,
                "inputType" => &mut semantics.input_type,
                "formMin" | "min" => &mut semantics.min,
                "formMax" | "max" => &mut semantics.max,
                "formStep" | "step" => &mut semantics.step,
                "formValue" | "value" => &mut semantics.value,
                "htmlFor" | "for" => &mut semantics.html_for,
                "required" | "ariaRequired" | "aria-required" | "invalid" | "ariaInvalid" | "aria-invalid" => {
                    let value = self.semantic_value(field.value, scope);
                    let yes = truth(value.scalar())
                        || matches!(value, Model::Str("" | "true" | "required" | "invalid" | "grammar" | "spelling"));
                    if matches!(field.key, "required" | "ariaRequired" | "aria-required") {
                        semantics.required = yes;
                    } else { semantics.invalid = yes; }
                    continue;
                }
                _ => continue,
            };
            let value = self.semantic_value(field.value, scope);
            *dest = self.value_text(value, scratch)?;
        }
        if spoken.trim().is_empty() { spoken = ""; }
        semantics.explicit_name = !spoken.is_empty() || !self.attribute(node, "label", scope).is_empty();
        match kind {
            Kind::Stack | Kind::Scroll | Kind::List | Kind::ListItem => {
                if node.field("kind").and_then(Json::str) == Some("tabs") {
                    out.axis = Axis::Column;
                    out.align = Align::Stretch;
                    if !spoken.is_empty() && semantics.role.is_empty() { semantics.role = "group"; }
                } else if node.field("kind").and_then(Json::str) == Some("picker") {
                    out.axis = Axis::Row;
                    out.align = Align::Stretch;
                    if semantics.role.is_empty() { semantics.role = "radiogroup"; }
                    out.name = self.attribute(node, "label", scope);
                } else if progress {
                    out.axis = Axis::Column;
                    out.align = Align::Stretch;
                    if semantics.role.is_empty() { semantics.role = "progressbar"; }
                    semantics.min = "0";
                    out.name = if node.field("labelParts").is_some() {
                        self.label(node, None, scope, at, scratch)?
                    } else if node.field("label").is_some() {
                        self.choice_text(node, "label", scope, at)?
                    } else { "" };
                    semantics.explicit_name |= !out.name.is_empty();
                } else if kind == Kind::Stack && visual.field("axis").and_then(Json::str) == Some("overlay") {
                    if !matches!(style.width, Size::Points(_)) || !matches!(style.height, Size::Points(_)) {
                        return Err(ReadError::BadField { at, field: "overlay width and height" });
                    }
                    out.style.overlay = true;
                } else if matches!(kind, Kind::Stack | Kind::Scroll) {
                    out.axis = self.axis(visual, at)?;
                    out.align = self.align_of(StyleSource::View(visual), "alignItems", at, Align::Stretch)?;
                    out.justify = self.justify_of(visual, at)?;
                }
                out.spacing = match self.spacing(visual, at)? {
                    Some(spacing) => spacing,
                    None if kind == Kind::List => theme::LIST_SPACING * self.scale,
                    None => 0.0,
                };
                if matches!(kind, Kind::Scroll | Kind::List) {
                    out.style.clip = true;
                    out.scroll = self.state("scroll", path).and_then(Model::num).unwrap_or(0.0) as f32 * self.scale;
                }
            }
            Kind::Text => {
                out.text = self.text(node, &mut out, scope, at, scratch)?;
                out.name = out.text;
                #[cfg(not(target_os = "none"))]
                if !out.inline.is_empty() && !disabled {
                    out.focused = state.field("focusPath").and_then(Model::str) == Some(path);
                    if out.focused || state.field("focusPath").is_none() {
                        out.caret = self.caret(key, out.text);
                        out.focused |= out.caret.is_some();
                    }
                }
            }
            Kind::Input => {
                self.direct = false;
                for (event, key) in semantics.edit_events.iter_mut().zip(["onInput", "onChange"]) {
                    if let Some(handler) = node.field(key).and_then(Json::str) {
                        *event = self.event(handler, scope, at, scratch)?;
                    }
                }
                let placeholder = self.attribute(node, "placeholder", scope);
                let label = self.attribute(node, "label", scope);
                out.name = if label.is_empty() {
                    if placeholder.is_empty() { key } else { placeholder }
                } else {
                    label
                };
                // An input shows what it is bound to, or its placeholder when
                // that is empty. Whoever draws the screen may also say, in the
                // context, where the caret of the field that has the focus is.
                let bind = node.field("bind").and_then(Json::str).unwrap_or("");
                if !bind.is_empty() && !is_path_through(bind) {
                    return Err(unsupported_expression(at, bind));
                }
                // A binding with no value yet leaves the field empty.
                let value = self.lookup(bind, scope).unwrap_or(Model::Str(semantics.value));
                let text = self.value_text(value, scratch)?;
                out.muted = text.is_empty();
                // A field that hides its text, as one for a password does, draws
                // a mark for each unit of its text, as a keyboard counts them,
                // so that the caret keeps its place. The text itself is kept by
                // the program behind the screen and is drawn nowhere.
                let secure = node.field("secure").and_then(Json::bool).unwrap_or(false) || semantics.input_type == "password";
                if secure { semantics.value = ""; }
                let hidden = secure && !out.muted;
                out.text = if hidden { self.masked(text, scratch)? } else { text };
                if out.muted {
                    // Inuit's own lowering keeps a placeholder that is bound
                    // to the data as the label of the field, when the parser
                    // keeps `:placeholder` among the classes.
                    out.text = if placeholder.is_empty() { label } else { placeholder };
                }
                out.placeholder_color = visual.field("placeholderColor").and_then(Json::str).and_then(color_through);
                if !disabled {
                    // Whoever keeps the state of the field writes its text back
                    // through the binding, so an input inside a loop keeps the
                    // path of its value, as `rows[1].label`, and not `item.label`.
                    out.bind = self.address(bind.trim(), scope, scratch)?;
                    if secure { (self.secure_field)(out.path, text, scratch)?; }
                    // The caret stands in the text itself, and is placed among
                    // the marks that a field which hides it draws for it. The
                    // caret kept by key is taken only by the input that has the
                    // focus when the context says which one does, because two
                    // inputs can share a key.
                    if out.focused || state.field("focusPath").is_none() {
                        out.caret = self.caret(out.key, if out.muted { out.text } else { text }).map(|caret| if hidden { caret_in_hidden_through(caret, text) } else { caret });
                        out.focused |= out.caret.is_some();
                    }
                }
                out.style.clip = true;
            }
            Kind::Button => {
                semantics.icon = node.field("icon").and_then(Json::str).unwrap_or("");
                if semantics.role == "radio" && let Some(checked) = node.field("checked").and_then(Json::bool) {
                    out.pressed = checked;
                }
                // A button lays its content out in a row, as a flex button does,
                // and the template's classes say where the content sits. View IR
                // from Crepuscularity gives a button a label in place of
                // content, which a native control centres; such a button starts
                // centred, and the classes move it from there.
                out.axis = match visual.field("axis").and_then(Json::str) {
                    Some("column") => Axis::Column,
                    _ => Axis::Row,
                };
                out.align = self.align_of(StyleSource::View(visual), "alignItems", at, Align::Center)?;
                out.justify = self.justify_of(visual, at)?;
                // A gap named for what the button holds, as `gap-3` is, keeps
                // its content apart, as it does in a row.
                out.spacing = self.spacing(visual, at)?.unwrap_or(0.0);
                let children = node.field("children").map(Json::arr).unwrap_or(&[]);
                let generated = self.button_label(children);
                if let Some(child) = generated && out.is_mesh_object() {
                    out.name = self.text(child, &mut out, scope, at, scratch)?;
                } else if !children.is_empty() {
                    let label = self.attribute(node, "label", scope);
                    out.name = if generated.is_some() { label.trim() } else { label };
                }
                if (children.is_empty() || generated.is_some()) && visual.field("justifyContent").is_none() {
                    out.justify = Justify::Center;
                }
                if !disabled {
                    let handler = node.field("onClick").and_then(Json::str).unwrap_or("");
                    out.event = self.event(handler, scope, at, scratch)?;
                }
            }
            Kind::Image => {
                self.direct = false;
                let alt = if node.field("alt").is_some() { node } else { base };
                out.name = self.attribute(alt, "alt", scope).trim();
                if matches!(semantics.role, "none" | "presentation") || (alt.field("alt").is_some() && out.name.is_empty()) {
                    out.name = "";
                    spoken = "";
                }
                // A picture comes from a file, or from pixels the context holds.
                let name = node.field("srcBind").and_then(Json::str).unwrap_or("");
                if !name.is_empty() && node.field("src").and_then(Json::str).is_some_and(|s| !s.is_empty()) {
                    return Err(ReadError::BadField { at, field: "src and srcBind" });
                }
                // A picture the data does not hold is not drawn.
                let from = if name.is_empty() {
                    Model::Null
                } else {
                    self.held(name, scope, at, scratch)?.unwrap_or(Model::Null)
                };
                if from.field("rgba").is_some() {
                    // The node and picture share a slice, never a filename's bytes.
                    // A scoped address is already in scratch. The original binding
                    // may also be read as a filename if IR and context overlap.
                    let binding = name.trim();
                    let name = self.address(binding, scope, scratch)?;
                    let name = if core::ptr::eq(name, binding) { scratch.put_str(name)? } else { name };
                    self.picture(name, from, scratch)?;
                    out.src = name;
                } else if name.is_empty() {
                    out.src = node.field("src").and_then(Json::str).unwrap_or("");
                } else {
                    out.src = self.value_text(from, scratch)?;
                }
                if out.src.starts_with("path:") {
                    let bad = || ReadError::BadField { at, field: "image path:v1:" };
                    let text = out.src.strip_prefix("path:v1:").ok_or_else(bad)?;
                    if text.len() > 131072 { return Err(bad()); }
                    let count = text.bytes().filter(u8::is_ascii_uppercase).take(4097).count();
                    if !(1..=4096).contains(&count) { return Err(bad()); }
                    let commands = scratch.filled(count, inuit_inaug::PathCommand::close())?;
                    let n = inuit_inaug::path_read(text.as_bytes(), commands).map_err(|_| bad())?;
                    let commands = commands.get_mut(..n).ok_or_else(bad)?;
                    for cmd in commands.iter_mut() {
                        *cmd = cmd.scaled(self.scale).map_err(|_| bad())?;
                    }
                    self.paths.push(scratch, (self.nodes.len() as u32, commands))?;
                }
                out.style.clip = out.style.fit == Fit::Cover;
            }
            Kind::Spacer => {
                if let Some(size) = self.length(node.field("size"), at)? {
                    out.style.width = Size::Points(size);
                    out.style.height = Size::Points(size);
                } else if out.style.flex_grow == 0.0 && out.style.width == Size::Auto {
                    out.style.flex_grow = 1.0;
                }
            }
            Kind::Divider => {
                out.axis = match node.field("axis").and_then(Json::str) {
                    Some("row") => Axis::Row,
                    _ => Axis::Column,
                };
                if out.style.border_color == 0 {
                    out.style.border_color = theme::DIVIDER;
                }
            }
        }
        if matches!(kind, Kind::Input | Kind::Text) {
            self.record_em(out.style.font_size, scratch)?;
        }
        self.nodes.push(scratch, out)?;
        Ok(Some((semantics, spoken)))
    }

    fn record_em(&mut self, px: f32, scratch: &mut Scratch<'a>) -> Result<(), Full> {
        if let Some(sizes) = &mut self.points {
            let points = self.inherited.font_size.unwrap_or(theme::FONT_SIZE);
            if px / self.scale != points {
                sizes.push(scratch, (self.nodes.len() as u32, points))?;
            }
        }
        Ok(())
    }

    fn semantic_value(&mut self, value: Json<'a>, scope: Option<&Scope<'a, '_>>) -> Model<'a> {
        if let Some(path) = value.str().and_then(|v| v.strip_prefix('{')).and_then(|v| v.strip_suffix('}')) {
            self.direct = false;
            return self.lookup(path, scope).unwrap_or(Model::Null);
        }
        match value {
            Json::Str(s) => Model::Str(s),
            Json::Num(n) => Model::Num(n),
            Json::Bool(b) => Model::Bool(b),
            _ => Model::Null,
        }
    }

    fn button_label(&self, children: &[Json<'a>]) -> Option<Json<'a>> {
        match children {
            [child, ..] if self.template && child.field("kind").and_then(Json::str) == Some("text")
                && child.field("buttonLabel").and_then(Json::bool) == Some(true) => Some(*child),
            _ => None,
        }
    }

    /// Lays the content of a button under it.
    ///
    /// Inuit's own lowering writes a button's content as its children. View IR
    /// from Crepuscularity writes a label instead, as parts that are either
    /// literal text or a binding.
    fn button_content(
        &mut self,
        node: Json<'a>,
        scope: Option<&Scope<'a, '_>>,
        at: u32,
        depth: u8,
        scratch: &mut Scratch<'a>,
    ) -> Result<(), ReadError> {
        let children = node.field("children").map(Json::arr).unwrap_or(&[]);
        if !children.is_empty() {
            // An authored child must still reach mesh validation, even if its binding is empty.
            let skip_label = self.button_label(children).is_some()
                && self.nodes.as_slice().get(at as usize).is_some_and(Node::is_mesh_object);
            for (index, child) in children.iter().enumerate().skip(usize::from(skip_label)) {
                self.node(*child, scope, at, depth + 1, index as u32, None, None, children, scratch)?;
            }
        } else {
            // A bound label can be empty and omit its text node.
            self.fixed_row = false;
            let label = self.label(node, None, scope, at, scratch)?;
            if !label.is_empty() {
                let parent = self.nodes.as_mut_slice().get_mut(at as usize).ok_or(ReadError::NoKind { at })?;
                parent.name = label;
                let style = parent.style;
                let path = parent.path;
                let text = Node {
                    kind: Kind::Text,
                    role: Role::Text,
                    semantics: None,
                    text: label,
                    parent: at,
                    path,
                    style: Style {
                        font_size: style.font_size,
                        font_weight: style.font_weight,
                        axes: style.axes,
                        letter_spacing: style.letter_spacing,
                        line_height: style.line_height,
                        line_clamp: style.line_clamp,
                        family: style.family,
                        color: style.color,
                        text_align: if style.text_align == Align::Start {
                            Align::Center
                        } else {
                            style.text_align
                        },
                        ..Style::plain_text(self.scale)
                    },
                    axis: Axis::Column,
                    spacing: 0.0,
                    align: Align::Start,
                    justify: Justify::Start,
                    classes: &[],
                    disabled: false,
                    name: label,
                    focused: false,
                    focus_ring: false,
                    pressed: false,
                    scroll: 0.0,
                    inline: &[],
                    muted: false,
                    multiline: false,
                    placeholder_color: None,
                    src: "",
                    bind: "",
                    event: "",
                    key: "",
                    caret: None,
                    first_child: 0,
                    child_count: 0,
                };
                self.record_em(style.font_size, scratch)?;
                self.nodes.push(scratch, text)?;
            }
        }
        Ok(())
    }

    /// Whether a node already read under `parent` has the key `key`.
    fn taken(&self, parent: u32, key: &str) -> bool {
        self.nodes.as_slice().get(parent as usize + 1..).is_some_and(|nodes| {
            nodes.iter().any(|node| node.parent == parent && node.key == key)
        })
    }

    /// Crepus properties depend on the receiver: `row.len` may be a field,
    /// while `row.name.len` counts characters, not UTF-8 bytes.
    fn declaration(
        &self, path: &'a str, scope: Option<&Scope<'a, '_>>, at: u32, scratch: &mut Scratch<'a>,
    ) -> Result<Model<'a>, ReadError> {
        let mut parts = path.split('.');
        let name = parts.next().unwrap_or_default();
        if !is_path_through(path) { return Err(unsupported_expression(at, path)); }
        let mut value = self.lookup(name, scope).unwrap_or(Model::Null);
        for property in parts {
            value = match (value, property) {
                (Model::Obj(_), _) => value.field(property).unwrap_or(Model::Null),
                (Model::Str(s), "trim") => Model::Str(s.trim()),
                (Model::Str(s), "upper") => {
                    let mut bytes = ScratchVec::with_capacity(scratch, s.len())?;
                    for c in s.chars().flat_map(char::to_uppercase) {
                        push(&mut bytes, c.encode_utf8(&mut [0; 4]), scratch)?;
                    }
                    Model::Str(core::str::from_utf8(bytes.into_slice()).map_err(|_| unsupported_expression(at, path))?)
                }
                (Model::Str(s), "len" | "length") => Model::Num(s.chars().count() as f64),
                (Model::Arr(rows), "len" | "length") => Model::Num(rows.len() as f64),
                _ => Model::Null,
            };
        }
        match value {
            Model::Obj(_) | Model::Arr(_) => Err(unsupported_expression(at, path)),
            _ => Ok(value),
        }
    }

    /// Check every term, even after a false one, so unsupported syntax is
    /// reported with the whole condition regardless of the current data.
    fn condition(
        &mut self,
        condition: &'a str,
        scope: Option<&Scope<'a, '_>>,
        at: u32,
        scratch: &mut Scratch<'a>,
    ) -> Result<bool, ReadError> {
        let mut result = true;
        let mut rest = condition;
        loop {
            let (left, comparison, next) = condition_term(rest);
            let equality = comparison.starts_with(['=', '!']);
            let mut quoted = false;
            let mut operand = |name: &'a str| {
                let name = name.trim();
                if equality && name.starts_with('"') && name.ends_with('"') {
                    quoted = true;
                    // Crepus preserves unknown escapes, including JSON's Unicode escapes.
                    let mut bytes = name.bytes();
                    while let Some(byte) = bytes.next() {
                        if byte == b'\\' && !matches!(bytes.next(), Some(b'"' | b'\\' | b'n' | b't')) {
                            return Err(unsupported_expression(at, condition));
                        }
                    }
                    return json::model(name.as_bytes(), scratch).map_err(|error| match error {
                        JsonError::Full(full) => ReadError::Scratch(full),
                        _ => unsupported_expression(at, condition),
                    });
                }
                match name {
                    "true" => return Ok(Model::Bool(true)),
                    "false" => return Ok(Model::Bool(false)),
                    "null" | "Null" | "none" | "None" => return Ok(Model::Null),
                    _ => {}
                }
                if matches!(name.as_bytes().first(), Some(b'-' | b'0'..=b'9')) {
                    return json::numeric_literal(name.as_bytes())
                        .ok_or_else(|| unsupported_expression(at, condition));
                }
                self.held(name, scope, at, scratch)
                    .map(|value| value.unwrap_or(Model::Null))
                    .map_err(|error| match error {
                        ReadError::UnsupportedExpression { .. } => unsupported_expression(at, condition),
                        _ => error,
                    })
            };
            if equality {
                let (a, b) = (operand(left)?, operand(&comparison[2..])?);
                // Compare scalars as text only for quoted comparisons. Bare paths
                // keep their typed equality and collections never equal a string.
                let equal = match (a, b) {
                    (Model::Arr(_) | Model::Obj(_), _) | (_, Model::Arr(_) | Model::Obj(_)) => a == b,
                    (Model::Num(_) | Model::Integer(..), _) | (_, Model::Num(_) | Model::Integer(..)) if quoted => {
                        return Err(unsupported_expression(at, condition));
                    }
                    _ if quoted => self.value_text(a, scratch)? == self.value_text(b, scratch)?,
                    _ => a == b,
                };
                result &= equal != comparison.starts_with('!');
                self.direct = false;
            } else if !comparison.is_empty() {
                let width = if comparison.as_bytes().get(1) == Some(&b'=') { 2 } else { 1 };
                let (operator, right) = comparison.split_at(width);
                let Some(order) = operand(left)?.compare(operand(right)?) else {
                    return Err(unsupported_expression(at, condition));
                };
                result &= match operator {
                    "<" => order.is_lt(),
                    "<=" => order.is_le(),
                    ">" => order.is_gt(),
                    ">=" => order.is_ge(),
                    _ => return Err(unsupported_expression(at, condition)),
                };
            } else {
                let term = left.trim();
                let name = term.strip_prefix('!').unwrap_or(term);
                let truth = match operand(name)? {
                    Model::Null => false,
                    Model::Bool(flag) => flag,
                    Model::Num(number) => number != 0.0,
                    Model::Str(text) => !text.is_empty(),
                    Model::Arr(items) => !items.is_empty(),
                    Model::Integer(..) | Model::Obj(_) => true,
                };
                result &= truth != term.starts_with('!');
            }
            let Some(tail) = next else { break; };
            rest = tail;
        }
        Ok(result)
    }

    /// Resolve the receiver in the current loop before applying calls. A
    /// missing path still draws nothing, but never hides an unknown method.
    fn held(
        &mut self,
        bind: &'a str,
        scope: Option<&Scope<'a, '_>>,
        at: u32,
        scratch: &mut Scratch<'a>,
    ) -> Result<Option<Model<'a>>, ReadError> {
        let bind = bind.trim();
        let refused = || unsupported_expression(at, bind);
        let Some((head, _)) = bind.split_once('(') else {
            return match self.lookup(bind, scope) {
                Ok(value) => Ok(Some(value)),
                Err(()) if is_path_through(bind) => Ok(None),
                Err(()) => Err(refused()),
            };
        };
        let (path, _) = head.rsplit_once('.').ok_or_else(refused)?;
        // Derived text and line boundaries can change even when a string
        // stays nonempty. The guest must resolve the screen again.
        self.direct = false;
        let mut value = if path.starts_with(['[', '"']) {
            Some(json::model(path.as_bytes(), scratch).map_err(|error| match error {
                JsonError::Full(full) => ReadError::Scratch(full),
                _ => refused(),
            })?)
        } else if is_path_through(path) {
            self.lookup(path, scope).ok()
        } else {
            return Err(refused());
        };
        let calls = bind.strip_prefix(path).and_then(|s| s.strip_prefix('.')).ok_or_else(refused)?;
        for (depth, method) in calls.split('.').enumerate() {
            if depth == usize::from(json::MAX_DEPTH) {
                return Err(refused());
            }
            value = Some(match (method.trim(), value) {
                ("is_some()", v) => Model::Bool(!matches!(v, None | Some(Model::Null))),
                ("unwrap_or_default()", None | Some(Model::Null)) => Model::Str(""),
                ("unwrap_or_default()", Some(v)) => v,
                ("is_empty()", Some(Model::Str(s))) => Model::Bool(s.is_empty()),
                ("is_empty()", Some(Model::Arr(a))) => Model::Bool(a.is_empty()),
                ("len()", Some(Model::Str(s))) => Model::Num(s.len() as f64),
                ("len()", Some(Model::Arr(a))) => Model::Num(a.len() as f64),
                ("iter()", Some(v @ Model::Arr(_))) => v,
                ("enumerate()", Some(Model::Arr(items))) => {
                    let pairs = scratch.init_with(items.len(), |i| [Model::Num(i as f64), items[i]])?;
                    Model::Arr(scratch.init_with(items.len(), |i| Model::Arr(&pairs[i]))?)
                }
                ("lines()", Some(Model::Str(s))) => {
                    let mut lines = ScratchVec::new(scratch)?;
                    for line in s.lines() {
                        lines.push(scratch, Model::Str(line))?;
                    }
                    Model::Arr(lines.into_slice())
                }
                ("to_lowercase()", Some(Model::Str(s))) => {
                    let mut bytes = ScratchVec::with_capacity(scratch, s.len())?;
                    for c in s.chars().flat_map(char::to_lowercase) {
                        push(&mut bytes, c.encode_utf8(&mut [0; 4]), scratch)?;
                    }
                    Model::Str(core::str::from_utf8(bytes.into_slice()).map_err(|_| refused())?)
                }
                ("to_string()", Some(v @ (Model::Str(_) | Model::Num(_) | Model::Integer(..) | Model::Bool(_)))) => {
                    Model::Str(self.value_text(v, scratch)?)
                }
                ("is_empty()" | "len()" | "iter()" | "enumerate()" | "lines()" | "to_lowercase()" | "to_string()", None) => continue,
                _ => return Err(refused()),
            });
        }
        Ok(value)
    }

    fn progress(&mut self, node: Json<'a>, at: u32, scope: Option<&Scope<'a, '_>>,
        semantics: &mut Semantics<'a>, scratch: &mut Scratch<'a>) -> Result<&'a [Json<'a>], ReadError> {
        let mut number = |field: &'static str, default: f64| {
            let bad = ReadError::BadField { at, field };
            let expr = match node.field(field) {
                Some(Json::Num(n)) => return Ok(n),
                Some(Json::Str(text)) => text.strip_prefix('{').and_then(|s| s.strip_suffix('}')).ok_or(bad)?,
                _ => return Err(bad),
            };
            self.direct = false;
            let mut sum = 0.0;
            for term in expr.split('+').map(str::trim) {
                sum += if let Ok(n) = term.parse::<f64>() {
                    n
                } else {
                    if !is_path(term) { return Err(unsupported_expression(at, expr)); }
                    match self.lookup(term, scope) {
                        Ok(Model::Null) | Err(()) => return Ok(default),
                        Ok(Model::Str(text)) => text.trim().parse::<f64>().map_err(|_| bad)?,
                        Ok(value) => value.num().ok_or(bad)?,
                    }
                };
            }
            if !sum.is_finite() { return Err(bad); }
            Ok(sum)
        };
        let value = number("value", 0.0)?;
        let max = number("max", 100.0)?;
        if max <= 0.0 { return Err(ReadError::BadField { at, field: "positive max" }); }
        if node.field("label").is_some_and(|label| label.str().is_none()) {
            return Err(ReadError::BadField { at, field: "label" });
        }
        let value = value.clamp(0.0, max);
        semantics.value = self.value_text(Model::Num(value), scratch)?;
        semantics.max = self.value_text(Model::Num(max), scratch)?;
        semantics.progress = true;
        progress_children(value, max, self.nodes.as_slice()[at as usize].name, scratch)
    }

    fn choice_text(&mut self, item: Json<'a>, field: &'static str, scope: Option<&Scope<'a, '_>>, at: u32) -> Result<&'a str, ReadError> {
        let bad = ReadError::BadField { at, field };
        let text = item.field(field).and_then(Json::str).ok_or(bad)?;
        let Some(path) = text.strip_prefix('{').and_then(|s| s.strip_suffix('}')) else { return Ok(text) };
        if !is_path(path) { return Err(unsupported_expression(at, path)); }
        if self.live { self.direct = false; }
        match self.lookup(path, scope) {
            Ok(value) => value.str().ok_or(bad),
            Err(()) => Ok(""),
        }
    }

    fn attribute(&mut self, node: Json<'a>, field: &str, scope: Option<&Scope<'a, '_>>) -> &'a str {
        let text = node.field(field).and_then(Json::str).unwrap_or("");
        match text.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
            Some(path) => {
                if self.live { self.direct = false; }
                self.lookup(path.trim(), scope).ok().and_then(Model::str).unwrap_or("")
            }
            None => text,
        }
    }

    /// Where a binding names its value in the context, as whoever keeps the
    /// state of a field can write to it.
    ///
    /// The first name of the binding is looked up in the open scopes, as
    /// [`Self::lookup`] does. When a scope holds it, the value is an item of a
    /// loop, and is named by where that item lies in the context, as
    /// `groups[0].rows[1]` is; the rest of the binding follows it. A binding
    /// that no scope holds is already such a path.
    fn address(
        &self,
        binding: &'a str,
        scope: Option<&Scope<'a, '_>>,
        scratch: &mut Scratch<'a>,
    ) -> Result<&'a str, ReadError> {
        let Some(scope) = scope else { return Ok(binding) };
        let (first, mut rest) = binding.split_once('.').map_or((binding, None), |(first, rest)| (first, Some(rest)));
        let (name, mut index) = split_index(first);
        let Some(item) = scope.holding(name) else { return Ok(binding) };
        if item.local { return Err(unsupported_expression(self.nodes.len() as u32, binding)); }
        // Each enumerate() wraps the original value in [position, value].
        // Neither the pair nor its generated position is writable.
        let mut pairs = item.enumerations;
        if pairs != 0 && let Some(position) = index.take() {
            if position != 1 { return Ok(""); }
            pairs -= 1;
        }
        if pairs != 0 {
            let Some(suffix) = value_suffix_through(rest.unwrap_or_default(), pairs) else { return Ok("") };
            rest = suffix.strip_prefix('.');
        }
        let path = match index {
            Some(position) => item_address_through(scratch, item.path, position)?,
            None => item.path,
        };
        match rest {
            Some(rest) => Ok(concat_through(scratch, &[path, ".", rest])?),
            None => Ok(path),
        }
    }

    fn state(&self, group: &str, key: &str) -> Option<Model<'a>> {
        self.context.field("inuit")?.field(group)?.field(key)
    }

    /// Where the caret of an input is, from the state the context holds for it.
    ///
    /// Whoever draws the screen keeps the state of the field that has the focus,
    /// and puts it into the context under `inuit.fields`, by the key of its
    /// input:
    ///
    /// ```json
    /// {"query":"files","inuit":{"fields":{"#0":{"caret":5,"anchor":0,"marked":[0,2]}}}}
    /// ```
    ///
    /// Every position is a byte offset in the text of the input. `caret` is
    /// needed for a caret to be drawn. `anchor` is the other end of the
    /// selection, and is the caret when it is left out. `marked` is the text an
    /// input method is composing, as its first byte and the byte after its last.
    /// A position that does not start a character, or that lies beyond the text,
    /// is taken as the nearest one before it.
    fn caret(&self, key: &str, text: &str) -> Option<Caret> {
        let state = self.state("fields", key)?;
        let position = |value: Model<'a>| value.num().map(|at| edit::boundary(text, at.max(0.0) as usize));
        let caret = position(state.field("caret")?)?;
        let anchor = state.field("anchor").and_then(position).unwrap_or(caret);
        let marked = state.field("marked").map(Model::arr).and_then(|range| {
            let start = position(*range.first()?)?;
            let end = position(*range.get(1)?)?;
            (start < end).then_some((start, end))
        });
        Some(Caret { selection: Selection { caret, anchor }, marked })
    }

    /// The text of a field that hides its text: one bullet for each unit of the
    /// text in the way a keyboard counts, so that the caret is drawn where it
    /// stands in the text itself.
    fn masked(&mut self, text: &str, scratch: &mut Scratch<'a>) -> Result<&'a str, ReadError> {
        hidden_text_through(text, scratch).map_err(ReadError::from)
    }

    /// The value that a binding names.
    ///
    /// A binding is a plain path such as `item.label`. The first name is looked
    /// up in the open scopes and then in the context. Every later name is a
    /// field of what came before. An item of a list is named by its position
    /// after the name, in brackets or after a dot, as in `items[1]` and
    /// `items.1`.
    fn lookup(&self, binding: &str, scope: Option<&Scope<'a, '_>>) -> Result<Model<'a>, ()> {
        let binding = binding.trim();
        let mut names = binding.split('.');
        let first = names.next().ok_or(())?;
        let (name, index) = parse_step_through(first).ok_or(())?;
        if name.is_empty() {
            return Err(());
        }
        let mut value = match scope.and_then(|scope| scope.find(name)) {
            Some(value) => value,
            None => self.context.field(name).ok_or(())?,
        };
        if let Some(position) = index {
            value = item_at(value, position)?;
        }
        for name in names {
            value = self.step(value, name.trim())?;
        }
        Ok(value)
    }

    /// Follows one step of a binding: a field, an item of a list written as
    /// `name[position]`, or an item of a list named by its position alone, as
    /// `0` is in `items.0`.
    fn step(&self, value: Model<'a>, step: &str) -> Result<Model<'a>, ()> {
        let (name, index) = parse_step_through(step).ok_or(())?;
        let value = if name.is_empty() { value } else { value.field(name).ok_or(())? };
        match index {
            Some(position) => item_at(value, position),
            None => Ok(value),
        }
    }

    /// The text of a text node: its bound value, or else its literal content.
    fn text(
        &mut self,
        node: Json<'a>,
        out: &mut Node<'a>,
        scope: Option<&Scope<'a, '_>>,
        at: u32,
        scratch: &mut Scratch<'a>,
    ) -> Result<&'a str, ReadError> {
        // Inuit's own lowering writes a text that mixes words and bindings as
        // parts, in the same shape as a button label.
        let parts = node.field("parts").map(Json::arr).unwrap_or(&[]);
        if !parts.is_empty() {
            return self.label(node, Some(out), scope, at, scratch);
        }
        let bind = node.field("bind").and_then(Json::str).unwrap_or("");
        if bind.is_empty() {
            return Ok(node.field("content").and_then(Json::str).unwrap_or(""));
        }
        // A text bound to a value the data does not hold is empty.
        let value = self.held(bind, scope, at, scratch)?.unwrap_or(Model::Null);
        if matches!(value, Model::Null) {
            self.warn_around(at, "binding `", bind, "` has no value, so an empty text is drawn", scratch)?;
        }
        let text = self.value_text(value, scratch)?;
        if self.template && node.field("buttonLabel").and_then(Json::bool) == Some(true) {
            self.direct = false;
            return Ok(text.trim());
        }
        Ok(text)
    }

    /// What a control reports, with each `{name}` replaced by
    /// the value it names.
    fn event(
        &mut self,
        handler: &'a str,
        scope: Option<&Scope<'a, '_>>,
        at: u32,
        scratch: &mut Scratch<'a>,
    ) -> Result<&'a str, ReadError> {
        let repeat = core::ptr::eq(handler, self.action.handler);
        if handler.is_empty() || (repeat && self.action.holes[0].start == 0) { return Ok(handler); }
        self.action.handler = handler;
        // Three prefix/value pairs and the final suffix fit one native join.
        const PAIR_SLOTS: usize = ACTION_HOLES * 2;
        let mut pieces = [""; PAIR_SLOTS + 1];
        let mut count = 0;
        let mut out = ScratchVec::with_capacity(scratch, 0)?;
        let mut rest = handler;
        while !rest.is_empty() {
            let slot = self.action.holes.get_mut(count / 2);
            let hole = match slot {
                Some(range) if repeat => range.clone(),
                _ => {
                    let range = action_hole(rest).unwrap_or(0..0);
                    if let Some(slot) = slot { *slot = range.clone(); }
                    range
                }
            };
            if hole.start == 0 { break; }
            let tail = rest.get(hole.end + 1..).ok_or_else(|| unsupported_expression(at, handler))?;
            let prefix = &rest[..hole.start - 1];
            let name = &rest[hole];
            let value = self.held(name, scope, at, scratch)?.unwrap_or(Model::Null);
            // A live frame also exposes the resolved event to its caller.
            if self.live && matches!(value, Model::Str(_)) { self.direct = false; }
            let text = self.value_text(value, scratch)?;
            if count == 0 && prefix.is_empty() && tail.is_empty() { return Ok(text); }
            if count < PAIR_SLOTS {
                pieces[count] = prefix;
                pieces[count + 1] = text;
            } else {
                if count == PAIR_SLOTS {
                    for piece in &pieces[..PAIR_SLOTS] { push(&mut out, piece, scratch)?; }
                }
                push(&mut out, prefix, scratch)?;
                push(&mut out, text, scratch)?;
            }
            count += 2;
            rest = tail;
        }
        if count == 0 { return Ok(handler); }
        if count <= PAIR_SLOTS {
            pieces[count] = rest;
            return Ok(concat_through(scratch, &pieces[..=count])?);
        }
        push(&mut out, rest, scratch)?;
        Ok(core::str::from_utf8(out.into_slice()).unwrap_or(""))
    }

    /// Resolve bindings before recording the byte ranges of inline styles.
    fn label(
        &mut self,
        node: Json<'a>,
        target: Option<&mut Node<'a>>,
        scope: Option<&Scope<'a, '_>>,
        at: u32,
        scratch: &mut Scratch<'a>,
    ) -> Result<&'a str, ReadError> {
        let parts = node.field("labelParts").or_else(|| node.field("parts")).map(Json::arr).unwrap_or(&[]);
        if parts.is_empty() {
            return Ok(node.field("label").and_then(Json::str).unwrap_or(""));
        }
        self.direct = false;
        let mut out = ScratchVec::with_capacity(scratch, 0)?;
        let mut single = "";
        // A styled anchor repeats its handler on every part in this scope.
        let (mut last_handler, mut event) = ("", "");
        let mut inline = match target {
            Some(target) if parts.iter().any(|part| part.field("style").is_some() || part.field("link").is_some()) => {
                Some((target, ScratchVec::<crate::tree::Inline>::with_capacity(scratch, parts.len())?))
            }
            _ => None,
        };
        for part in parts {
            let value = part.field("value").and_then(Json::str).unwrap_or("");
            let text = match part.field("kind").and_then(Json::str) {
                Some("literal") => value,
                Some("expr") => {
                    let found = self.held(value, scope, at, scratch)?.unwrap_or(Model::Null);
                    self.value_text(found, scratch)?
                }
                _ => return Err(ReadError::BadField { at, field: "labelParts" }),
            };
            let end = if parts.len() == 1 {
                single = text;
                text.len()
            } else {
                push(&mut out, text, scratch)?;
                out.len()
            };
            if let Some((target, runs)) = &mut inline && !text.is_empty() {
                let source = part.field("style").unwrap_or(Json::Null);
                let (_, named) = self.style(source, [None; 3], scope, at, Kind::Text, scratch)?;
                let link = if let Some(key) = part.field("link").and_then(Json::str).filter(|s| !s.is_empty()) {
                    let handler = part.field("onClick").and_then(Json::str).unwrap_or("");
                    if handler != last_handler {
                        event = self.event(handler, scope, at, scratch)?;
                        last_handler = handler;
                    }
                    if event.is_empty() {
                        None
                    } else if let Some(previous) = runs.as_slice().last().and_then(|r| r.link)
                        && previous.key == key && previous.event == event {
                        Some(previous)
                    } else {
                        let path = concat_through(scratch, &[target.path, "/", key])?;
                        let label = self.attribute(*part, "ariaLabel", scope).trim();
                        let label = (!label.is_empty()).then_some(label);
                        scratch.put_slice(&[crate::tree::Link { key, path, event, label }])?.first()
                    }
                } else { None };
                let run = crate::tree::Inline {
                    end,
                    link,
                    focused: false,
                    family: named.family.unwrap_or(target.style.family),
                    font_weight: named.font_weight.unwrap_or(target.style.font_weight),
                    font_size: named.font_size.map_or(target.style.font_size, |points| points * self.scale),
                    axes: named.axes.inherit(target.style.axes),
                    letter_spacing: named.letter_spacing.unwrap_or(target.style.letter_spacing),
                    color: named.color.unwrap_or(target.style.color),
                };
                if let Some(last) = runs.as_mut_slice().last_mut()
                    && *last == (crate::tree::Inline { end: last.end, ..run })
                {
                    last.end = run.end;
                } else {
                    runs.push(scratch, run)?;
                }
            }
        }
        if let Some((target, mut runs)) = inline {
            // Apply the host's selector to the entire anchor, including all
            // styled runs. A path alone can address more than one anchor.
            if !target.disabled && let Some(focus) = self.context.field("inuit").and_then(|s| s.field("focus")) {
                for group in runs.as_mut_slice().chunk_by_mut(|a, b| a.link == b.link) {
                    let Some(state) = group[0].link.and_then(|link| focus.field(link.path)) else { continue };
                    // `at` is the node's reading order before group_children.
                    // Older callers supplied only a path or an anchor end.
                    if state.field("linkNode").and_then(Model::num).is_some_and(|node| node != at as f64) { continue; }
                    let end = state.field("linkEnd").and_then(Model::num);
                    if end.is_none_or(|end| end == group.last().unwrap().end as f64) {
                        for run in group { run.focused = true; }
                    }
                }
            }
            target.inline = runs.into_slice();
        }
        if parts.len() == 1 { return Ok(single); }
        Ok(core::str::from_utf8(out.into_slice()).unwrap_or(""))
    }

    /// A value as the text that stands in its place.
    fn value_text(&mut self, value: Model<'a>, scratch: &mut Scratch<'a>) -> Result<&'a str, ReadError> {
        match value {
            Model::Str(text) => Ok(text),
            Model::Bool(true) => Ok("true"),
            Model::Bool(false) => Ok("false"),
            // Retained frames treat any text borrowed from the model as a
            // rebindable JSON string. Integer digits are not a string slot.
            Model::Integer(digits, _) => Ok(scratch.put_str(digits)?),
            Model::Num(number) => {
                // Above 2^53 the shortest decimal can differ from the exact
                // integer. Test the sign separately so -0 retains its minus.
                let magnitude = number.abs();
                let integer = magnitude as usize;
                if magnitude <= 9_007_199_254_740_992.0 && magnitude == integer as f64 {
                    if number.is_sign_negative() {
                        // Stage at most 16 digits so the sign and magnitude fit or fail together.
                        let mut bytes = [0; 16];
                        let digits = decimal_through(&mut Scratch::new(&mut bytes), integer)?;
                        return Ok(concat_through(scratch, &["-", digits])?);
                    }
                    return Ok(decimal_through(scratch, integer)?);
                }
                let mut out = ScratchVec::<u8>::new(scratch)?;
                let mut sink = Sink { out: &mut out, scratch, full: None };
                // The write fails only when the arena has no room left, and the
                // sink keeps how much room that was.
                let _ = core::write!(sink, "{number}");
                if let Some(full) = sink.full {
                    return Err(ReadError::Scratch(full));
                }
                Ok(core::str::from_utf8(out.into_slice()).unwrap_or(""))
            }
            _ => Ok(""),
        }
    }

    fn axis(&self, node: Json<'a>, at: u32) -> Result<Axis, ReadError> {
        match node.field("axis").and_then(Json::str) {
            Some("row") => Ok(Axis::Row),
            Some("column") => Ok(Axis::Column),
            _ => Err(ReadError::BadField { at, field: "axis" }),
        }
    }

    fn align_of(
        &self,
        node: StyleSource<'a>,
        field: &'static str,
        at: u32,
        fallback: Align,
    ) -> Result<Align, ReadError> {
        match node.field(field).and_then(|v| v.scalar().str()) {
            None => Ok(fallback),
            Some("start" | "leading") => Ok(Align::Start),
            Some("center") => Ok(Align::Center),
            Some("end" | "trailing") => Ok(Align::End),
            Some("stretch") => Ok(Align::Stretch),
            Some(_) => Err(ReadError::BadField { at, field }),
        }
    }

    fn justify_of(&self, node: Json<'a>, at: u32) -> Result<Justify, ReadError> {
        match node.field("justifyContent").and_then(Json::str) {
            None | Some("start") => Ok(Justify::Start),
            Some("center") => Ok(Justify::Center),
            Some("end") => Ok(Justify::End),
            Some("between") => Ok(Justify::Between),
            Some(_) => Err(ReadError::BadField { at, field: "justifyContent" }),
        }
    }

    /// The gap between a stack's children, and `None` when the node names none.
    fn spacing(&self, node: Json<'a>, at: u32) -> Result<Option<f32>, ReadError> {
        match node.field("spacing") {
            None => Ok(None),
            Some(value) => self.length(Some(value), at),
        }
    }

    /// A length in View IR, in points, as device pixels. `None` when the field
    /// is missing.
    fn length(&self, value: Option<Json<'a>>, at: u32) -> Result<Option<f32>, ReadError> {
        let Some(value) = value else { return Ok(None) };
        let Some(number) = value.num() else {
            return Err(ReadError::BadField { at, field: "a length" });
        };
        self.pixels(number as f32, at).map(Some)
    }

    fn pixels(&self, points: f32, at: u32) -> Result<f32, ReadError> {
        let length = points * self.scale;
        if !length.is_finite() || length < 0.0 {
            return Err(ReadError::BadField { at, field: "a length" });
        }
        Ok(length)
    }

    fn signed_factor(&self, value: Json<'a>, field: &'static str, at: u32) -> Result<f32, ReadError> {
        value.num().map(|n| n as f32).filter(|n| n.is_finite()).ok_or(ReadError::BadField { at, field })
    }

    fn factor(&self, value: Json<'a>, field: &'static str, at: u32) -> Result<f32, ReadError> {
        let factor = self.signed_factor(value, field, at)?;
        if factor < 0.0 {
            return Err(ReadError::BadField { at, field });
        }
        Ok(factor)
    }

    // A uniform utility resets all four corners or sides, including earlier overrides.
    fn apply_edges(uniform: &mut f32, edges: &mut Option<[f32; 4]>, mask: u8, value: f32) {
        if mask == 0b1111 {
            *uniform = value;
            *edges = None;
        } else {
            for (i, edge) in edges.get_or_insert([*uniform; 4]).iter_mut().enumerate() {
                if mask & (1 << i) != 0 { *edge = value; }
            }
        }
    }

    /// The style of a node, in device pixels, with Inuit's defaults where the
    /// node is silent.
    fn style(
        &mut self,
        base: Json<'a>,
        overrides: [Option<StyleSource<'a>>; 3],
        scope: Option<&Scope<'a, '_>>,
        at: u32,
        kind: Kind,
        scratch: &mut Scratch<'a>,
    ) -> Result<(Style, Inherited), ReadError> {
        // Within this read the scale and defaults are fixed. Compare the
        // actual IR slice, before inheritance and the pressed fill are applied.
        #[cfg(not(target_os = "none"))]
        let mut cache_at = if scope.is_some() && overrides.iter().all(Option::is_none) {
            for (fields, saved_kind, style, named) in self.styles.recent.iter().flatten() {
                if *saved_kind == kind && core::ptr::eq(*fields, base.fields()) {
                    return Ok((*style, *named));
                }
            }
            // Warnings belong to individual nodes, even for a repeated style.
            Some(self.warnings.len())
        } else { None };
        let mut style = Style::plain_text(self.scale);
        // Crepus flex items shrink by default. Bare View IR retains its
        // content-sized rows unless it explicitly requests shrink.
        if self.template {
            style.flex_shrink = 1.0;
        }
        let mut named = Inherited::default();
        // Apply host overrides last, before defaults and text inheritance.
        let mut padded = false;
        let sources = core::iter::once(StyleSource::View(base)).chain(overrides.into_iter().flatten());
        let mut rounded = false;
        let mut truncate = false;
        for source in sources.clone() {
            // View IR keeps directional utilities only in the ordered class list.
            if let Some(radius) = self.length(source.field("cornerRadius").map(StyleSource::scalar), at)? {
                Self::apply_edges(&mut style.corner_radius, &mut style.corners, 15, radius);
                rounded = true;
            }
            if let Some(width) = self.length(source.field("borderWidth").map(StyleSource::scalar), at)? {
                Self::apply_edges(&mut style.border_width, &mut style.border_sides, 15, width);
            }
            let mut height = None;
            for class in source.field("classes").into_iter().flat_map(StyleSource::classes) {
                // Dispatch once on the utility prefix. In particular, text-*
                // needs neither the triangle reader nor a native line-limit call.
                let Some(prefix) = class.as_bytes().first_chunk::<2>() else { continue };
                match prefix {
                    b"ro" => if let Some((mask, points)) = rounding_through(class) {
                        Self::apply_edges(&mut style.corner_radius, &mut style.corners, mask, self.pixels(points, at)?);
                        rounded = true;
                    },
                    b"bo" if class == "border-dashed" => style.border_dashed = true,
                    b"bo" if class == "border-solid" => style.border_dashed = false,
                    b"bo" => if let Some((mask, points)) = border_through(class) {
                        Self::apply_edges(&mut style.border_width, &mut style.border_sides, mask, self.pixels(points, at)?);
                    },
                    // Notice orphan declarations too. Only then must the grouped
                    // tree check each camera against its resolved children.
                    b"me" if class == "mesh-3d" => self.mesh_classes = true,
                    b"ca" if class.starts_with("camera-[") => self.mesh_classes = true,
                    b"tr" if class.starts_with("triangle-[") => self.mesh_classes = true,
                    b"le" => height = leading_through(class).or(height),
                    b"li" | b"tr" => match inuit_inaug::line_limit_of(class) {
                        Some(0) => truncate = true,
                        Some(n) => style.line_clamp = n,
                        None => {}
                    },
                    _ => {}
                }
            }
            if height.is_none() && let Some(value) = source.field("lineHeight") {
                height = Some(Leading::numeric(self.factor(value.scalar(), "lineHeight", at)?));
            }
            named.line_height = height.or(named.line_height);
            if let Some(value) = source.field("lineClamp") {
                let n = value.scalar().num().ok_or(ReadError::BadField { at, field: "lineClamp" })?;
                if n != n as i32 as f64 {
                    return Err(ReadError::BadField { at, field: "lineClamp" });
                }
                style.line_clamp = n as u32;
            }
            if let Some(value) = source.field("textOverflow") {
                truncate = value.scalar().str() == Some("truncate");
            }
        }
        if truncate {
            style.line_clamp = 1;
        }
        let (mut direction, mut from, mut to) = (None, None, None);
        let (mut blur, mut offset, mut shadow_color) = (None, [0.; 2], None);
        let mut shadow_none = false;
        for (source, (name, field)) in sources.flat_map(|source| {
            source.fields().map(move |field| (source, field))
        }) {
            padded |= name.starts_with("padding");
            let value = field.scalar();
            let length = |this: &Self, value: Json<'a>| {
                this.length(Some(value), at).map(|length| length.unwrap_or(0.0))
            };
            // Margins offset the cursor and may pull the next child back.
            let margin = || value.num().map(|n| n as f32 * self.scale)
                .filter(|n| n.is_finite()).ok_or(ReadError::BadField { at, field: "margin" });
            let factor = |this: &Self, value: Json<'a>| this.factor(value, "a number", at);
            let color = |value: Json<'a>| {
                value
                    .str()
                    .and_then(color_through)
                    .ok_or(ReadError::BadField { at, field: "a colour" })
            };
            match name.as_bytes() {
                b"padding" => style.padding = Edges::all(length(self, value)?),
                b"paddingHorizontal" => {
                    let value = length(self, value)?;
                    style.padding.left = value;
                    style.padding.right = value;
                }
                b"paddingVertical" => {
                    let value = length(self, value)?;
                    style.padding.top = value;
                    style.padding.bottom = value;
                }
                b"paddingTop" => style.padding.top = length(self, value)?,
                b"paddingRight" => style.padding.right = length(self, value)?,
                b"paddingBottom" => style.padding.bottom = length(self, value)?,
                b"paddingLeft" => style.padding.left = length(self, value)?,
                b"margin" => style.margin = Edges::all(margin()?),
                b"marginHorizontal" => {
                    let value = margin()?;
                    style.margin.left = value;
                    style.margin.right = value;
                }
                b"marginVertical" => {
                    let value = margin()?;
                    style.margin.top = value;
                    style.margin.bottom = value;
                }
                b"marginTop" => style.margin.top = margin()?,
                b"marginRight" => style.margin.right = margin()?,
                b"marginBottom" => style.margin.bottom = margin()?,
                b"marginLeft" => style.margin.left = margin()?,
                b"width" => style.width = self.size(value, at)?,
                b"height" => style.height = self.size(value, at)?,
                b"widthBind" | b"heightBind" => {
                    #[cfg(not(target_os = "none"))]
                    { cache_at = None; }
                    let path = value.str().ok_or(ReadError::BadField { at, field: "a size binding" })?;
                    if !is_path_through(path) {
                        return Err(unsupported_expression(at, path));
                    }
                    if let Some(points) = self.lookup(path, scope).ok().and_then(Model::num) {
                        let size = Size::Points(self.pixels(points as f32, at)?);
                        if name == "widthBind" {
                            style.width = size;
                        } else {
                            style.height = size;
                        }
                    }
                }
                b"minWidth" => {
                    style.min_width = length(self, value)?;
                    style.explicit_min_width = true;
                }
                b"minHeight" => {
                    style.min_height = length(self, value)?;
                    style.explicit_min_height = true;
                }
                b"maxWidth" => style.max_width = self.limit(value, at)?,
                b"maxHeight" => style.max_height = self.limit(value, at)?,
                b"fontSize" => {
                    let points = self.factor(value, "a length", at)?;
                    style.font_size = self.pixels(points, at)?;
                    named.font_size = Some(points);
                }
                b"fontWeight" => {
                    style.font_weight = value.num().filter(|&n| (1.0..=1000.0).contains(&n) && n == n as u16 as f64)
                        .ok_or(ReadError::BadField { at, field: "fontWeight" })? as u16;
                    named.font_weight = Some(style.font_weight);
                }
                b"fontWidth" => named.axes.width = Some(font_axis(value, at, "fontWidth")?),
                b"fontSlant" => named.axes.slant = Some(font_axis(value, at, "fontSlant")?),
                b"fontOpticalSizing" => named.axes.optical_size = Some(font_axis(value, at, "fontOpticalSizing")?),
                b"fontStyle" => named.axes.italic = Some(match value.str() {
                    Some("normal") => 0,
                    Some("italic") => 1 << 16,
                    _ => return Err(ReadError::BadField { at, field: "fontStyle" }),
                }),
                // Native View IR spells the same choice as a boolean.
                b"italic" => {
                    let italic = value.bool().ok_or(ReadError::BadField { at, field: "italic" })?;
                    named.axes.italic = Some(i32::from(italic) << 16);
                }
                b"letterSpacing" => {
                    let pixels = value.num().map(|n| n as f32 * self.scale).filter(|n| n.is_finite())
                        .ok_or(ReadError::BadField { at, field: "letterSpacing" })?;
                    named.letter_spacing = Some(pixels);
                }
                // A family names which font a text is drawn with: the host's
                // monospace font, or its sans font for a sans or a serif family.
                // A family Inuit does not know is said so.
                b"fontFamily" => {
                    style.family = match value.str() {
                        Some("sans") => Family::Sans,
                        Some("serif") => Family::Serif,
                        Some("mono") => Family::Mono,
                        _ => {
                            self.undrawn(at, name, scratch)?;
                            continue;
                        }
                    };
                    named.family = Some(style.family);
                }
                b"lineHeight" | b"lineClamp" | b"textOverflow" => {}
                b"textAlign" => style.text_align = self.align_of(source, "textAlign", at, Align::Start)?,
                b"objectFit" => {
                    style.fit = match value.str() {
                        Some("fill") => Fit::Fill,
                        Some("cover") => Fit::Cover,
                        Some("contain") => Fit::Contain,
                        _ => return Err(ReadError::BadField { at, field: "objectFit" }),
                    }
                }
                b"alt" => {}
                b"foregroundColor" => {
                    style.color = color(value)?;
                    named.color = Some(style.color);
                }
                b"backgroundColor" => style.background = Some(color(value)?),
                b"shadowColor" => shadow_color = Some(color(value)?),
                b"shadowRadius" => blur = Some(length(self, value)?),
                b"shadowOffsetX" | b"shadowOffsetY" => {
                    offset[usize::from(name == "shadowOffsetY")] = value.num()
                        .map(|n| n as f32 * self.scale).filter(|n| n.is_finite())
                        .ok_or(ReadError::BadField { at, field: "shadow offset" })?;
                }
                b"classes" => {
                    for class in field.classes() {
                        if class.starts_with("blur") {
                            if let Some(radius) = inuit_inaug::group_blur(class) {
                                style.blur = (radius * self.scale + 0.5) as u8;
                            }
                        } else if class.starts_with("origin-") {
                            if let Some(origin) = inuit_inaug::group_origin(class) { style.origin = origin; }
                        } else if class == "bg-gradient-radial" {
                            direction = Some([0, 0]);
                        } else if class == "shadow-none" {
                            shadow_none = true;
                        } else if let Some(hex) = class.strip_prefix("shadow-[").and_then(|s| s.strip_suffix(']')) {
                            // Native 0.7 keeps literal hex shadows only in the class list.
                            shadow_color = color_through(hex).or(shadow_color);
                        }
                    }
                }
                b"backgroundGradientFrom" => from = Some(color(value)?),
                b"backgroundGradientTo" => to = Some(color(value)?),
                b"backgroundGradientDirection" => direction = Some(match value.str() {
                    Some("to-r") => [1, 0],
                    Some("to-l") => [-1, 0],
                    Some("to-t") => [0, -1],
                    Some("to-b") => [0, 1],
                    Some("to-tr") => [1, -1],
                    Some("to-tl") => [-1, -1],
                    Some("to-br") => [1, 1],
                    Some("to-bl") => [-1, 1],
                    Some("radial") => [0, 0],
                    _ => return Err(ReadError::BadField { at, field: "backgroundGradientDirection" }),
                }),
                b"cornerRadius" => {}
                b"borderWidth" => {}
                b"borderColor" => style.border_color = color(value)?,
                b"flexGrow" => style.flex_grow = factor(self, value)?,
                b"flexShrink" => style.flex_shrink = factor(self, value)?,
                b"flexBasis" if value.str() == Some("0%") => style.flex_basis_zero = true,
                b"alignSelf" => style.align_self = Some(self.align_of(source, "alignSelf", at, Align::Start)?),
                b"overflowHidden" => style.clip = truth(value),
                b"hidden" => style.hidden = truth(value),
                b"flexWrap" => style.wrap = truth(value),
                b"opacity" => style.opacity = factor(self, value)?.min(1.),
                b"rotate" => style.rotate = self.signed_factor(value, "rotate", at)?,
                b"scaleX" => style.scale[0] = self.signed_factor(value, "scaleX", at)?,
                b"scaleY" => style.scale[1] = self.signed_factor(value, "scaleY", at)?,

                b"id" | b"flexDirection" | b"htmlTag" | b"htmlDisplayContents" | b"htmlFor" | b"formName"
                | b"formValue" | b"inputType" | b"formMin" | b"formMax" | b"formStep" | b"required"
                | b"ariaLabel" | b"invalid" | b"ariaInvalid" | b"ariaRequired" | b"role"
                | b"aria-label" | b"aria-invalid" | b"aria-required" | b"cursor" | b"userSelect" => {}
                _ => self.undrawn(at, name, scratch)?,
            }
        }
        if let (Some(direction), Some(from), Some(to)) = (direction, from, to) {
            style.gradient = Some(crate::tree::Gradient { direction, from, to });
        }
        if let Some(blur) = blur {
            let color = shadow_color.unwrap_or(0x00000040);
            if (blur > 0. || (!shadow_none && offset != [0.; 2])) && color & 255 != 0 {
                style.shadow = Some(crate::tree::Shadow { blur, offset, color });
            }
        } else if shadow_color.is_some() {
            self.undrawn(at, "shadowColor", scratch)?;
        }
        let style = self.finish_style(style, kind, padded, rounded);
        #[cfg(not(target_os = "none"))]
        if cache_at == Some(self.warnings.len())
            && let Some(slot) = self.styles.recent.get_mut(self.styles.next)
        {
            *slot = Some((base.fields(), kind, style, named));
            self.styles.next = (self.styles.next + 1) % self.styles.recent.len();
        }
        Ok((style, named))
    }

    fn undrawn(&mut self, at: u32, name: &str, scratch: &mut Scratch<'a>) -> Result<(), ReadError> {
        self.warn_around(at, "style `", name, "` is not drawn yet and is ignored", scratch)
    }

    /// Fills in what a kind of node needs and its style does not say.
    fn finish_style(&self, mut style: Style, kind: Kind, padded: bool, rounded: bool) -> Style {
        if kind == Kind::Input {
            if !padded {
                style.padding = Edges { left: 12.0 * self.scale, right: 12.0 * self.scale, top: 8.0 * self.scale, bottom: 8.0 * self.scale };
            }
            if style.background.is_none() {
                style.background = Some(theme::BUTTON_BACKGROUND);
            }
            if !rounded {
                style.corner_radius = theme::INPUT_RADIUS * self.scale;
            }
        }
        if matches!(kind, Kind::Text | Kind::Input) {
            if !(style.font_size > 0.0) {
                style.font_size = theme::FONT_SIZE * self.scale;
            }
            if style.color == 0 {
                style.color = theme::TEXT;
            }
        }
        if kind == Kind::Button {
            if !padded {
                style.padding = Edges::all(theme::BUTTON_PADDING * self.scale);
            }
            if style.background.is_none() {
                style.background = Some(theme::BUTTON_BACKGROUND);
            }
            if !rounded {
                style.corner_radius = theme::BUTTON_RADIUS * self.scale;
            }
        }
        style
    }

    /// A size in View IR. A positive number is a length in points. `-1` means
    /// fill and `-2` means fit the content.
    fn size(&self, value: Json<'a>, at: u32) -> Result<Size, ReadError> {
        let number = value.num().ok_or(ReadError::BadField { at, field: "a size" })?;
        Ok(match number {
            -1.0 => Size::Fill,
            -2.0 => Size::Fit,
            value if value > 0.0 => Size::Points(value as f32 * self.scale),
            _ => Size::Auto,
        })
    }

    /// A maximum size in View IR. `-1` means that there is no maximum.
    fn limit(&self, value: Json<'a>, at: u32) -> Result<f32, ReadError> {
        match value.num() {
            Some(-1.0) => Ok(f32::INFINITY),
            Some(_) => self.length(Some(value), at).map(|length| length.unwrap_or(f32::INFINITY)),
            None => Err(ReadError::BadField { at, field: "a size" }),
        }
    }
}

/// A border utility of a width: the sides it names, as a bit each, and its
/// width in points. A colour or a style of border names no width.
/// Reads a class that names a border: the sides it names, as a bit each, and
/// its width in points.
pub fn border(class: &str) -> Option<(u8, f32)> {
    if class == "border" {
        return Some((0b1111, 1.0));
    }
    let name = class.strip_prefix("border-")?;
    let (sides, size) = name.split_once('-').unwrap_or((name, ""));
    let mask = match sides {
        "t" => 0b0001,
        "r" => 0b0010,
        "b" => 0b0100,
        "l" => 0b1000,
        "x" => 0b1010,
        "y" => 0b0101,
        "s" => 0b1000,
        "e" => 0b0010,
        // `border-2` and `border-[2px]` name every side.
        _ => return border_width(name).map(|width| (0b1111, width)),
    };
    border_width(size).map(|width| (mask, width))
}

/// The width a border utility names, in points.
/// Reads the width a border utility names, in points.
pub fn border_width(size: &str) -> Option<f32> {
    let points = match size {
        "" => 1.0,
        "0" => 0.0,
        "2" => 2.0,
        "4" => 4.0,
        "8" => 8.0,
        _ => {
            let value = size.strip_prefix('[')?.strip_suffix(']')?;
            value.strip_suffix("px").unwrap_or(value).parse::<f32>().ok().filter(|value| value.is_finite() && *value >= 0.0)?
        }
    };
    Some(points)
}

// Match Crepus's slug_option_value after substituting the current frame's label.
fn option_value<'a>(label: &str, scratch: &mut Scratch<'a>) -> Result<&'a str, Full> {
    let mut bytes = ScratchVec::with_capacity(scratch, label.len())?;
    let mut separator = false;
    for c in label.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            if separator { bytes.push(scratch, b'_')?; }
            bytes.push(scratch, c as u8)?;
            separator = false;
        } else {
            separator = !bytes.is_empty();
        }
    }
    Ok(core::str::from_utf8(bytes.into_slice()).unwrap_or(""))
}

fn choice_buttons<'a>(options: &[(&'a str, &'a str, &'a str)], selected: Option<&str>, event: &'a str, disabled: bool, role: &'a str,
    scratch: &mut Scratch<'a>) -> Result<&'a [Json<'a>], ReadError> {
    use Json::{Bool, Num, Obj, Str};
    let buttons = scratch.filled(options.len(), Json::Null)?;
    let field = |key, value| json::Field { key, value };
    for (button, &(value, label, icon)) in buttons.iter_mut().zip(options) {
        let active = selected == Some(value);
        let (background, ink) = match (disabled, active) {
            (true, true) => ("#cbd5e1", "#475569"),
            (true, false) => ("#f1f5f9", "#64748b"),
            (false, true) => ("#1d4ed8", "#ffffff"),
            (false, false) => ("#e2e8f0", "#1e293b"),
        };
        let style = Obj(scratch.put_slice(&[
            field("id", Str(value)), field("flexGrow", Num(1.0)), field("width", Num(0.0)),
            field("minHeight", Num(44.0)), field("padding", Num(4.0)), field("fontSize", Num(14.0)),
            field("backgroundColor", Str(background)), field("foregroundColor", Str(ink)),
        ])?);
        *button = Obj(scratch.put_slice(&[field("kind", Str("button")), field("label", Str(label)),
            field("icon", Str(icon)), field("value", Str(if active { "Selected" } else { "" })),
            field("role", Str(role)), field("checked", Bool(active)),
            field("style", style), field("onClick", Str(event)), field("disabled", Bool(disabled))])?);
    }
    Ok(buttons)
}

// Resolve the fraction before layout, but let the row distribute the actual
// available width, including when a phone rotates or a parent adds padding.
fn progress_children<'a>(value: f64, max: f64, label: &'a str, scratch: &mut Scratch<'a>) -> Result<&'a [Json<'a>], ReadError> {
    use Json::{Arr, Num, Obj, Str};
    let share = value / max;
    let field = |key, value| json::Field { key, value };
    let mut parts = [Json::Null; 2];
    for (part, (grow, color)) in parts.iter_mut().zip([(share, "#2563eb"), (1.0 - share, "transparent")]) {
        let style = Obj(scratch.put_slice(&[field("flexGrow", Num(grow)), field("width", Num(0.0)),
            field("height", Num(8.0)), field("backgroundColor", Str(color))])?);
        *part = Obj(scratch.put_slice(&[field("kind", Str("stack")), field("axis", Str("column")), field("style", style)])?);
    }
    let parts = Arr(scratch.put_slice(&parts)?);
    // A fractional fill edge must blend with the track, not the page underneath.
    let style = Obj(scratch.put_slice(&[field("backgroundColor", Str("#dbe3ef"))])?);
    let track = Obj(scratch.put_slice(&[field("kind", Str("stack")), field("axis", Str("row")),
        field("style", style), field("children", parts)])?);
    if label.is_empty() { return Ok(scratch.put_slice(&[track])?); }
    let style = Obj(scratch.put_slice(&[field("fontSize", Num(14.0)), field("lineHeight", Num(22.0))])?);
    let text = Obj(scratch.put_slice(&[field("kind", Str("text")), field("content", Str(label)), field("style", style)])?);
    Ok(scratch.put_slice(&[text, track])?)
}

/// A colour written as `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa` or
/// `transparent`, through Inauguration when the build has linked
/// `inaug/scene/color.in` and through the Rust otherwise. The Rust function stays
/// as it is, as the measure of the part written in Inauguration.
fn color_through(text: &str) -> Option<color::Color> {
    inuit_inaug::color()
        .and_then(|inaug| inaug.from_hex_of(text))
        .or_else(|| color::from_hex(text))
}

/// The leading a class names, through Inauguration when the build has linked
/// `inaug/layout/style.in` and through the Rust otherwise. The functions above stay
/// as they are, as the measure of the part written in Inauguration.
fn leading_through(class: &str) -> Option<Leading> {
    let read = inuit_inaug::style().and_then(|inaug| match inaug.leading_of(class) {
        Some((1, value)) => Some(Leading::Points(value)),
        Some((_, value)) => Some(Leading::Multiple(value)),
        None => None,
    });
    read.or_else(|| leading(class))
}

/// The border a class names, through Inauguration when the build has linked
/// `inaug/layout/style.in` and through the Rust otherwise.
fn border_through(class: &str) -> Option<(u8, f32)> {
    inuit_inaug::style()
        .and_then(|inaug| inaug.border_of(class))
        .or_else(|| border(class))
}

/// The radius a class names, through Inauguration when the build has linked
/// `inaug/layout/style.in` and through the Rust otherwise.
fn rounding_through(class: &str) -> Option<(u8, f32)> {
    inuit_inaug::style()
        .and_then(|inaug| inaug.rounding_of(class))
        .or_else(|| rounding(class))
}

/// Crepuscularity Native 0.7's radius scale. Bit zero is top left, then clockwise.
/// Reads a class that names a radius: the corners it names, as a bit each,
/// and the radius in points.
pub fn rounding(class: &str) -> Option<(u8, f32)> {
    if class == "rounded" {
        return Some((0b1111, 6.0));
    }
    let name = class.strip_prefix("rounded-")?;
    let (mask, size) = match name.split_once('-') {
        Some(("t", size)) => (0b0011, size),
        Some(("r", size)) => (0b0110, size),
        Some(("b", size)) => (0b1100, size),
        Some(("l", size)) => (0b1001, size),
        Some(("tl", size)) => (0b0001, size),
        Some(("tr", size)) => (0b0010, size),
        Some(("br", size)) => (0b0100, size),
        Some(("bl", size)) => (0b1000, size),
        _ => (0b1111, name),
    };
    let radius = match size {
        "none" => 0.0,
        "sm" => 2.0,
        "md" => 6.0,
        "lg" => 8.0,
        "xl" => 12.0,
        "2xl" => 16.0,
        "3xl" => 24.0,
        "full" => 9999.0,
        _ => {
            let value = size.strip_prefix('[')?.strip_suffix(']')?;
            value.strip_suffix("px").unwrap_or(value).parse::<f32>().ok().filter(|v| v.is_finite())?
        }
    };
    Some((mask, radius))
}

/// The text of a field that hides its text, through Inauguration when the
/// build has linked `inaug/input/mask.in` and through the Rust otherwise. The Rust
/// functions here stay as they are, as the measure of the part written in
/// Inauguration.
fn hidden_text_through<'a>(text: &str, scratch: &mut Scratch<'a>) -> Result<&'a str, Full> {
    match inuit_inaug::mask() {
        Some(inaug) => crate::through::hidden_text(inaug, scratch, text),
        None => hidden_text(text, scratch),
    }
}

/// A caret among the marks of a field that hides its text, through Inauguration
/// when the build has linked `inaug/input/mask.in` and through the Rust otherwise.
fn caret_in_hidden_through(caret: Caret, text: &str) -> Caret {
    match inuit_inaug::mask() {
        Some(inaug) => crate::through::caret_in_hidden(inaug, caret, text),
        None => caret_in_hidden(caret, text),
    }
}

/// The text of a field that hides its text: one bullet for each unit of the
/// text in the way a keyboard counts, so that the caret is drawn where it
/// stands in the text itself.
pub fn hidden_text<'a>(text: &str, scratch: &mut Scratch<'a>) -> Result<&'a str, Full> {
    let bytes = text.encode_utf16().count().saturating_mul("•".len());
    let out = scratch.alloc(bytes, 1)?;
    for bullet in out.chunks_exact_mut("•".len()) {
        bullet.copy_from_slice("•".as_bytes());
    }
    Ok(core::str::from_utf8(out).unwrap_or(""))
}

/// Byte of the bullet that represents this source position.
pub fn hidden_byte(text: &str, end: usize) -> usize {
    text.get(..end).unwrap_or(text).encode_utf16().count() * "•".len()
}

/// Source grapheme at a byte in the displayed bullets.
pub fn source_byte(text: &str, byte: usize) -> usize {
    edit::grapheme_boundary(text, edit::scalar_offset(text, byte / "•".len()))
}

/// A caret of the text of a field, placed among the marks that stand for its
/// characters when the field hides it: each unit of the text is one mark of
/// three bytes. It is used for a field that hides its text alone.
pub fn caret_in_hidden(caret: Caret, text: &str) -> Caret {
    let units = |end| hidden_byte(text, end);
    Caret {
        selection: Selection { caret: units(caret.selection.caret), anchor: units(caret.selection.anchor) },
        marked: caret.marked.map(|(start, end)| (units(start), units(end))),
    }
}

fn decimal_through<'a>(scratch: &mut Scratch<'a>, integer: usize) -> Result<&'a str, Full> {
    match inuit_inaug::address() {
        Some(inaug) => crate::through::decimal(inaug, scratch, integer),
        None => decimal(scratch, integer),
    }
}

const ACTION_HOLES: usize = 3;

/// Repeated rows share handler bytes, never their resolved values. Ranges
/// are relative to each remaining suffix. Zero start means no opening brace.
#[derive(Default)]
struct Action<'a> {
    handler: &'a str,
    holes: [core::ops::Range<usize>; ACTION_HOLES],
}

fn action_hole(text: &str) -> Option<core::ops::Range<usize>> {
    if let Some(binding) = inuit_inaug::binding() { return binding.action_hole(text); }
    let start = text.find('{')? + 1;
    let end = text[start..].find('}').map_or(text.len(), |offset| start + offset);
    Some(start..end)
}

/// Joins pieces of text in the arena, through Inauguration when the build has
/// linked `inaug/data/address.in` and through the Rust otherwise, which also joins
/// them when there are more than eight pieces.
fn concat_through<'a>(scratch: &mut Scratch<'a>, parts: &[&str]) -> Result<&'a str, Full> {
    inuit_inaug::address()
        .and_then(|inaug| crate::through::concat(inaug, scratch, parts))
        .unwrap_or_else(|| concat(scratch, parts))
}

/// Where the item at a position of a list lies in the context, through
/// Inauguration when the build has linked `inaug/data/address.in` and through the
/// Rust otherwise.
fn item_address_through<'a>(scratch: &mut Scratch<'a>, list: &'a str, position: usize) -> Result<&'a str, Full> {
    match inuit_inaug::address() {
        Some(inaug) => crate::through::item(inaug, scratch, list, position),
        None => item_address(scratch, list, position),
    }
}

/// The name a node takes when it has none of its own, through Inauguration when
/// the build has linked `inaug/data/address.in` and through the Rust otherwise.
fn unnamed_through<'a>(scratch: &mut Scratch<'a>, index: u32, turn: Option<Turn<'a>>) -> Result<&'a str, Full> {
    match inuit_inaug::address() {
        Some(inaug) => crate::through::unnamed(inaug, scratch, index, turn.map(|Turn { list, position, alone }| (list, position, alone))),
        None => unnamed(scratch, index, turn),
    }
}

/// Writes a whole number as text in the arena.
pub fn decimal<'a>(scratch: &mut Scratch<'a>, value: usize) -> Result<&'a str, Full> {
    let mut digits = [b'0'; 20];
    let mut len = 0;
    let mut left = value;
    loop {
        digits[19 - len] = b'0' + (left % 10) as u8;
        len += 1;
        left /= 10;
        if left == 0 {
            break;
        }
    }
    let out = scratch.put_slice(&digits[20 - len..])?;
    core::str::from_utf8(out).map_err(|_| Full { needed: len })
}

/// Where the item at a position of a list lies in the context. A step of an
/// address holds one position, in brackets or after a dot, so a list that is
/// itself an item of a list names its items after a dot: `rows[0].1`, and not
/// `rows[0][1]`.
pub fn item_address<'a>(scratch: &mut Scratch<'a>, list: &'a str, position: usize) -> Result<&'a str, Full> {
    let position = decimal(scratch, position)?;
    let last = list.rsplit('.').next().unwrap_or("");
    let plain = !last.contains('[') && !last.bytes().all(|byte| byte.is_ascii_digit());
    if plain {
        concat(scratch, &[list, "[", position, "]"])
    } else {
        concat(scratch, &[list, ".", position])
    }
}

/// The name a node takes when it has none of its own: `#` and its index among
/// the children it is read with; the name of the item of a loop when the node
/// is the only child of the body; or else the name of the item, a dot, `#` and
/// its index in the body.
fn unnamed<'a>(scratch: &mut Scratch<'a>, index: u32, turn: Option<Turn<'a>>) -> Result<&'a str, Full> {
    let Some(Turn { list, position, alone }) = turn else {
        let index = decimal(scratch, index as usize)?;
        return concat(scratch, &["#", index]);
    };
    let position = decimal(scratch, position)?;
    let item = concat(scratch, &[list, "[", position, "]"])?;
    if alone {
        Ok(item)
    } else {
        let index = decimal(scratch, index as usize)?;
        concat(scratch, &[item, ".#", index])
    }
}

/// The name a node takes when it has none of its own, as [`unnamed`] gives it,
/// for the tests that compare it with the code of Inauguration that gives the
/// same name. Outside a loop `turn` is `None`; in a loop it is the binding of
/// the list, the position of the item and whether the node is the only child
/// of the body.
pub fn name_without_one<'a>(
    scratch: &mut Scratch<'a>,
    index: u32,
    turn: Option<(&'a str, usize, bool)>,
) -> Result<&'a str, Full> {
    unnamed(scratch, index, turn.map(|(list, position, alone)| Turn { list, position, alone }))
}

/// A name and its optional position, or an empty name for a position on its
/// own, through Inauguration when the build has linked `inaug/data/binding.in` and
/// through the Rust otherwise. The Rust functions here stay as they are, as
/// the measure of the part written in Inauguration.
fn parse_step_through(step: &str) -> Option<(&str, Option<usize>)> {
    inuit_inaug::binding()
        .map_or_else(|| parse_step(step), |inaug| inaug.parse_step_of(step))
}

fn value_suffix_through(mut text: &str, pairs: usize) -> Option<&str> {
    if let Some(binding) = inuit_inaug::binding() { return binding.value_suffix(text, pairs); }
    for depth in 0..pairs {
        if depth != 0 { text = text.strip_prefix('.')?; }
        let step = text.split_once('.').map_or(text, |(step, _)| step);
        if numeric_step(step) != Some(1) { return None; }
        text = &text[step.len()..];
    }
    Some(text)
}

/// Peel the calls that preserve row positions, counting generated pairs.
fn list_source_through(mut source: &str) -> (&str, usize) {
    if !source.ends_with(')') { return (source, 0); }
    if let Some(binding) = inuit_inaug::binding() { return binding.loop_source(source); }
    let mut pairs = 0;
    while let Some((rest, call)) = source.rsplit_once('.') {
        match call.trim_start() {
            "iter()" | "unwrap_or_default()" => (),
            "enumerate()" => pairs += 1,
            _ => break,
        }
        source = rest.trim_end();
    }
    (source, pairs)
}

/// True when a binding is a plain path, through Inauguration when the build
/// has linked `inaug/data/binding.in` and through the Rust otherwise.
fn is_path_through(path: &str) -> bool {
    inuit_inaug::binding()
        .map_or_else(|| is_path(path), |inaug| inaug.is_path_of(path))
}

/// A name and its optional position, or an empty name for a position on its own.
/// A malformed step has no address.
pub fn parse_step(step: &str) -> Option<(&str, Option<usize>)> {
    if let Some((name, rest)) = step.split_once('[') {
        let index = numeric_step(rest.strip_suffix(']')?)?;
        return is_name(name).then_some((name, Some(index)));
    }
    if is_name(step) {
        return Some((step, None));
    }
    Some(("", Some(numeric_step(step)?)))
}

/// When resolving a loop address, leave a non-path expression intact.
fn split_index(step: &str) -> (&str, Option<usize>) {
    parse_step_through(step).unwrap_or((step, None))
}

/// The item of a list at a position, or an error when the value is no list or
/// has no such item.
fn item_at(value: Model<'_>, position: usize) -> Result<Model<'_>, ()> {
    let Model::Arr(items) = value else { return Err(()) };
    items.get(position).copied().ok_or(())
}

/// True when a binding is a plain path: names joined by dots, where a name may
/// be followed by a position in square brackets, and a step may be a position
/// on its own, as in `items.0`.
pub fn is_path(path: &str) -> bool {
    path.trim().split('.').all(|step| parse_step(step).is_some())
}

/// Locate the first comparison and conjunction outside double quotes. The
/// operand reader validates the string, including the closing quote.
fn condition_term(text: &str) -> (&str, &str, Option<&str>) {
    let bytes = text.as_bytes();
    let mut quoted = false;
    let mut op = None;
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'"' => quoted = !quoted,
            b'\\' if quoted && at + 1 < bytes.len() => at += 1,
            _ if quoted => {}
            b'&' if bytes.get(at + 1) == Some(&b'&') => break,
            b'<' | b'>' if op.is_none() => op = Some(at),
            b'!' | b'=' if op.is_none() && bytes.get(at + 1) == Some(&b'=') => op = Some(at),
            _ => {}
        }
        at += 1;
    }
    let (left, comparison) = text[..at].split_at(op.unwrap_or(at));
    (left, comparison, text[at..].strip_prefix("&&"))
}

/// The position that a step of a binding names on its own, as `0` does in
/// `items.0`. A step that holds anything but digits names no position.
fn numeric_step(step: &str) -> Option<usize> {
    if step.is_empty() || !step.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    step.parse().ok()
}

/// True when a word can be a name in a binding.
fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The `id` in a node's style, which names the node.
fn id_of(node: Json<'_>) -> Option<&str> {
    node.field("style").and_then(|style| style.field("id")).and_then(Json::str)
}

fn truth(value: Json<'_>) -> bool {
    match value {
        Json::Bool(flag) => flag,
        Json::Num(number) => number != 0.0,
        _ => false,
    }
}

fn font_axis(value: Json<'_>, at: u32, field: &'static str) -> Result<i32, ReadError> {
    let bad = ReadError::BadField { at, field };
    inuit_inaug::font_axis_of(value.num().ok_or(bad)?, field == "fontSlant").ok_or(bad)
}

/// Joins pieces of text into one string in the arena.
pub fn concat<'a>(scratch: &mut Scratch<'a>, parts: &[&str]) -> Result<&'a str, Full> {
    let len = parts.iter().fold(0usize, |len, part| len.saturating_add(part.len()));
    let out = scratch.alloc(len, 1)?;
    let mut at = 0;
    for part in parts {
        out[at..at + part.len()].copy_from_slice(part.as_bytes());
        at += part.len();
    }
    Ok(core::str::from_utf8(out).map_err(|_| Full { needed: len })?)
}

/// Copies text onto a list of bytes.
#[inline(never)]
fn push<'a>(out: &mut ScratchVec<'a, u8>, text: &str, scratch: &mut Scratch<'a>) -> Result<(), Full> {
    out.append_bytes(scratch, text.as_bytes())
}

/// Receives formatted text into the arena.
struct Sink<'x, 'a> {
    out: &'x mut ScratchVec<'a, u8>,
    scratch: &'x mut Scratch<'a>,
    /// How much room the text needed when the arena first had none.
    full: Option<Full>,
}

impl core::fmt::Write for Sink<'_, '_> {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        push(self.out, text, self.scratch)
            .map_err(|full| {
                self.full.get_or_insert(full);
                core::fmt::Error
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;
    use crate::tree::Kind;

    /// Space's first cross-consumer fixture, as `crepus native ir` writes it.
    const KEYCAP: &str = r##"{"version":7,"root":[{"kind":"if","condition":"selected","thenChildren":[{"kind":"stack","axis":"row","alignItems":"center","justifyContent":"center","style":{"backgroundColor":"#e4e4e7","cornerRadius":4.0,"flexDirection":"row"},"children":[{"kind":"text","content":"","bind":"title","style":{"fontSize":12.0,"foregroundColor":"#18181b"}}]}],"elseChildren":[{"kind":"stack","axis":"row","alignItems":"center","justifyContent":"center","style":{"backgroundColor":"#414147","cornerRadius":4.0,"flexDirection":"row"},"children":[{"kind":"text","content":"","bind":"title","style":{"fontSize":12.0,"foregroundColor":"#ededf0"}}]}]}]}"##;

    /// A buffer that lives for the rest of the test.
    fn arena(size: usize) -> &'static mut [u8] {
        Box::leak(vec![0u8; size].into_boxed_slice())
    }

    /// A document that lives for the rest of the test, as the caller's would.
    fn owned(text: &str) -> &'static [u8] {
        Box::leak(text.to_string().into_bytes().into_boxed_slice())
    }

    fn read(ir: &str, context: &str, scale: f32) -> Screen<'static> {
        read_view_ir(owned(ir), Some(owned(context)), scale, &mut Scratch::new(arena(64 * 1024)))
            .unwrap()
    }

    #[test]
    fn labels_link_after_grouping_and_the_live_value_wins() {
        let ir = r#"{"version":7,"root":[
            {"kind":"stack","axis":"column","children":[
                {"kind":"text","content":"Volume","style":{"htmlFor":"volume"}}]},
            {"kind":"input","bind":"current","placeholder":"Level","style":{"id":"volume",
                "formName":"gain","inputType":"number","formValue":"3","formMin":"-2",
                "formMax":10,"formStep":"0.5","required":true,"ariaInvalid":"{bad}","role":"spinbutton"}},
            {"kind":"image","alt":"{description}"},
            {"kind":"image","alt":"","style":{"ariaLabel":"Do not read"}},
            {"kind":"button","label":"Go","style":{"ariaLabel":"{action}"}}
        ]}"#;
        let screen = read(ir, r#"{"description":"A ship","action":"Sail","bad":true,"current":7}"#, 1.);
        let input = screen.nodes[2];
        let info = input.semantics.unwrap();
        assert_eq!((input.name, input.text, info.value), ("Volume", "7", "3"));
        assert_eq!((info.role, info.form_name, info.input_type), ("spinbutton", "gain", "number"));
        assert_eq!((info.min, info.max, info.step), ("-2", "10", "0.5"));
        assert!(info.required && info.invalid);
        let label = screen.node(info.labelled_by).unwrap().semantics.unwrap();
        assert_eq!((label.html_for, label.label_for), ("volume", 2));
        assert_eq!((screen.nodes[3].name, screen.nodes[4].name, screen.nodes[5].name), ("A ship", "", "Sail"));
        let default = read(ir, "{}", 1.);
        assert_eq!(default.nodes[2].text, "3");
        assert!(!default.nodes[2].semantics.unwrap().invalid);
        assert_eq!(default.nodes[5].name, "Go");
    }

    #[test]
    fn links_keep_their_byte_boundaries_for_borrowed_and_joined_labels() {
        for count in [1, 2, 9] {
            let mut parts = vec![r#"{"kind":"expr","value":"prefix"}"#; count - 1];
            parts.push(r#"{"kind":"literal","value":"猫","link":"more","onClick":"open:{id}"}"#);
            let ir = format!(r#"{{"version":7,"root":[{{"kind":"text","style":{{"id":"line"}},"parts":[{}]}}]}}"#, parts.join(","));
            let line = read(&ir, r#"{"prefix":"é","id":5}"#, 1.).nodes[1];
            let prefix = "é".repeat(count - 1);
            assert_eq!(line.text, format!("{prefix}猫"));
            let last = line.inline.last().unwrap();
            assert_eq!(last.end, prefix.len() + 3);
            let link = last.link.unwrap();
            assert_eq!((link.path, link.event), ("screen/line/more", "open:5"));
            if count > 1 { assert_eq!(line.inline[0].end, prefix.len()); }
        }
    }

    #[test]
    fn styled_links_share_actions_only_within_their_row() {
        let ir = r#"{"version":7,"root":[{"kind":"forEach","bind":"rows","itemBody":[{"kind":"text","parts":[
            {"kind":"literal","value":"Go","link":"a","onClick":"go:{item.id}"},
            {"kind":"literal","value":"!","link":"a","onClick":"go:{item.id}","style":{"fontWeight":700}},
            {"kind":"literal","value":"Again","link":"b","onClick":"go:{item.id}"},
            {"kind":"literal","value":"None","link":"c"},
            {"kind":"literal","value":"Back","link":"d","onClick":"back:{item.id}"}
        ]}]}]}"#;
        let screen = read(ir, r#"{"rows":[{"id":"雪"},{"id":"b"}]}"#, 1.);
        for (line, id) in screen.nodes[1..].iter().zip(["雪", "b"]) {
            let runs = line.inline;
            let first = runs[0].link.unwrap();
            assert_eq!(first.event, format!("go:{id}"));
            assert_eq!(runs[1].link, Some(first));
            let again = runs[2].link.unwrap();
            assert_ne!(again.path, first.path);
            assert_eq!(again.event, first.event);
            assert!(runs[3].link.is_none());
            assert_eq!(runs[4].link.unwrap().event, format!("back:{id}"));
        }
    }

    const MESH: &str = r##"{"version":7,"root":[{"kind":"stack","axis":"row",
        "style":{"classes":["mesh-3d"]},"children":[
        {"kind":"button","style":{"backgroundColor":"#abc","classes":["triangle-[-4096,0,1,1,0,2,0,1,3]"]}},
        {"kind":"stack","axis":"row","style":{"backgroundColor":"#def","classes":["triangle-[0,0,1,1,0,2,0,1,4096]"]}}
    ]}]}"##;

    #[test]
    fn mesh_classes_survive_lowering_unscaled_and_prevent_direct_snapshots() {
        let (screen, direct) = read_for_cache(MESH.as_bytes(), None, 2., &mut Scratch::new(arena(65536))).unwrap();
        assert!(!direct);
        assert_eq!(screen.nodes[1].mesh_camera(), Some([1., 1., 16.]));
        assert_eq!(screen.nodes[2].mesh_camera(), None);
        assert_eq!(screen.nodes[2].triangles().next(), Some([-4096., 0., 1., 1., 0., 2., 0., 1., 3.]));
        let ir = MESH.replace("mesh-3d", r#"camera-[2,0.5,4096]","mesh-3d"#);
        assert_eq!(read(&ir, "{}", 2.).nodes[1].mesh_camera(), Some([2., 0.5, 4096.]));
    }

    fn bad_mesh(ir: &str) {
        let result = read_view_ir(ir.as_bytes(), None, 1., &mut Scratch::new(arena(65536)));
        assert!(matches!(result, Err(ReadError::BadField { .. })), "{ir}: {result:?}");
    }

    #[test]
    fn mesh_limit_counts_faces_across_objects() {
        let face = r#""triangle-[0,0,1,1,0,2,0,1,3]","#;
        let with_extra = |n| MESH.replace(r#""triangle-[-4096"#, &format!(r#"{}"triangle-[-4096"#, face.repeat(n)));
        let screen = read(&with_extra(62), "{}", 1.);
        assert_eq!(screen.nodes[2].triangles().count(), 63);
        assert_eq!(screen.nodes[2].triangles().last().unwrap()[0], -4096.);
        bad_mesh(&with_extra(63));
    }

    #[test]
    fn ordinary_class_names_do_not_opt_in_to_meshes() {
        let ir = r#"{"version":7,"root":[{"kind":"button","style":{"classes":["camera-icon","triangle-up","mesh-3d-preview"]}}]}"#;
        let (screen, direct) = read_for_cache(ir.as_bytes(), None, 1., &mut Scratch::new(arena(65536))).unwrap();
        assert!(direct);
        assert_eq!(screen.nodes[1].mesh_camera(), None);
        assert_eq!(screen.nodes[1].triangle_count(), 0);
    }

    #[test]
    fn malformed_meshes_and_orphan_classes_are_bad_fields() {
        for class in ["camera-[]", "camera-[0,1,2]", "camera-[1,0,2]", "camera-[1,2,2]",
            "camera-[NaN,1,2]", "camera-[1,2,4097]", r#"camera-[1,1,2]","camera-[1,1,2]"#,
            "triangle-[]", "triangle-[0,0,1,1,0,2,0,1,3]"] {
            bad_mesh(&MESH.replace("mesh-3d", &format!(r#"mesh-3d","{class}"#)));
        }
        for (from, to) in [
            ("mesh-3d", "plain"), ("mesh-3d", r#"mesh-3d","rounded-t-lg"#),
            ("triangle-", "sphere-"), ("-4096", "-4097"), ("-4096", "inf"), ("-4096", "0,1"),
            ("triangle-", r#"sphere-[0,0,1,1]","triangle-"#),
            ("-4096,", ""), ("#abc", "#abc8"), (r##""backgroundColor":"#def","##, ""),
            (r##""backgroundColor":"#abc""##, r##""opacity":0.5,"backgroundColor":"#abc""##),
            (r#""kind":"button""#, r#""kind":"button","label":"child""#),
        ] {
            bad_mesh(&MESH.replace(from, to));
        }
        bad_mesh(&MESH.replacen("stack", "button", 1));
        bad_mesh(r#"{"version":7,"root":[{"kind":"stack","axis":"row","style":{"classes":["mesh-3d"]}}]}"#);
        bad_mesh(r#"{"version":7,"root":[{"kind":"button","style":{"classes":["camera-[1,1,2]"]}}]}"#);
        bad_mesh(r#"{"version":7,"root":[{"kind":"button","style":{"classes":["triang\u006ce-[0,0,1,1,0,2,0,1,3]"]}}]}"#);
    }

    #[test]
    fn inline_parts_resolve_before_counting_bytes_and_keep_one_caret() {
        let ir = r##"{"version":7,"root":[
            {"kind":"text","style":{"id":"line","fontWeight":600,"fontSize":12,"fontFamily":"mono","foregroundColor":"#123456"},"parts":[
                {"kind":"literal","value":"é","style":{}},
                {"kind":"expr","value":"missing","style":{"fontSize":10}},
                {"kind":"expr","value":"title","style":{"fontWeight":700,"foregroundColor":"#abcdef"}},
                {"kind":"literal","value":"!","style":{"fontSize":16,"fontFamily":"sans"}}]},
            {"kind":"text","style":{"id":"plain"},"parts":[{"kind":"literal","value":"x"},{"kind":"expr","value":"title"}]}]}"##;
        let data = r#"{"title":"猫","inuit":{"fields":{"line":{"caret":5,"anchor":0},"plain":{"caret":1}}}}"#;
        let (screen, direct) = read_for_cache(owned(ir), Some(owned(data)), 2.0, &mut Scratch::new(arena(65536))).unwrap();
        assert!(!direct);
        let line = screen.nodes[1];
        assert_eq!((line.text, line.name, screen.nodes[2].text), ("é猫!", "é猫!", "x猫"));
        assert_eq!(screen.nodes[2].caret, None);
        #[cfg(not(target_os = "none"))]
        {
            use crate::tree::Inline;
            let base = Inline { end: 2, family: Family::Mono, font_weight: 600, font_size: 24., axes: FontAxes::default(), letter_spacing: 0., color: color::from_hex("#123456").unwrap(), link: None, focused: false };
            assert_eq!(line.inline, &[
                base,
                Inline { end: 5, font_weight: 700, color: color::from_hex("#abcdef").unwrap(), ..base },
                Inline { end: 6, family: Family::Sans, font_size: 32., ..base },
            ]);
            assert_eq!(line.caret.unwrap().selection.range(), 0..5);
            assert!(line.focused && screen.nodes[2].inline.is_empty());
            let other = r#"{"title":"猫","inuit":{"focusPath":"screen/other","fields":{"line":{"caret":5}}}}"#;
            assert_eq!(read(ir, other, 1.).nodes[1].caret, None);
        }
    }

    #[test]
    fn a_field_that_hides_its_text_draws_a_mark_for_each_unit_of_it() {
        let field = r##"{"kind":"input","bind":"secret","secure":true,"placeholder":"A secret"}"##;
        let ir = format!(r#"{{"version":7,"root":[{field},{{"kind":"input","bind":"secret"}}]}}"#);
        // The second field is not secure and shows the text; the first draws a mark for each of its units.
        let shown = read(&ir, r##"{"secret":"hunter2"}"##, 1.0);
        assert_eq!((shown.nodes[1].text, shown.nodes[1].muted), ("•••••••", false));
        assert_eq!((shown.nodes[2].text, shown.nodes[2].muted), ("hunter2", false));
        // A mark for each unit, so that a character of two units keeps the caret where it stands.
        let emoji = read(&ir, r##"{"secret":"a😀b"}"##, 1.0);
        assert_eq!(emoji.nodes[1].text, "••••");
        // With the focus on the field, the caret and the selection are drawn in the marks.
        // The caret is given in bytes of the text and lands after as many marks.
        let focused = read(&ir, r##"{"secret":"hunter2","inuit":{"fields":{"#0":{"caret":5,"anchor":1}},"focusPath":"screen/#0"}}"##, 1.0);
        let caret = focused.nodes[1].caret.expect("the field that has the focus has a caret");
        assert_eq!((caret.selection.caret, caret.selection.anchor), (15, 3));
        assert_eq!(caret.marked, None);
        // A field that shows its text keeps its caret where the text has it, in bytes.
        let plain = read(&ir, r##"{"secret":"hunter2","inuit":{"fields":{"#1":{"caret":5,"anchor":1}}}}"##, 1.0);
        assert_eq!(plain.nodes[2].caret.map(|caret| (caret.selection.caret, caret.selection.anchor)), Some((5, 1)));
        // An empty field shows its placeholder, and a field that hides nothing is not marked.
        let empty = read(&ir, "{}", 1.0);
        assert_eq!((empty.nodes[1].text, empty.nodes[1].muted), ("A secret", true));
    }

    #[test]
    fn hover_overrides_style_before_text_inherits_it() {
        let ir = r##"{"version":7,"root":[{"kind":"stack","axis":"column",
            "style":{"id":"row","classes":["hover:bg-blue"],"backgroundColor":"#ffffff","fontSize":12},
            "children":[{"kind":"text","content":"One"},{"kind":"text","content":"Two","style":{"foregroundColor":"#abcdef"}}]}]}"##;
        let context = r##"{"inuit":{"hover":{"screen/row":{"backgroundColor":"#123456","foregroundColor":"#112233"}}}}"##;
        let screen = read(ir, context, 2.0);
        assert_eq!(screen.nodes[1].classes[0].str(), Some("hover:bg-blue"));
        assert_eq!(screen.nodes[1].style.background, Some(0x123456ff));
        assert_eq!(screen.nodes[2].style.font_size, 24.0);
        assert_eq!(screen.nodes[2].style.color, 0x112233ff);
        assert_eq!(screen.nodes[3].style.color, 0xabcdefff);
    }

    #[test]
    fn press_preserves_alpha_border_and_corners_and_respects_an_explicit_style() {
        let ir = r##"{"version":7,"root":[{"kind":"button","style":{"id":"save",
            "backgroundColor":"#c8643280","borderWidth":2,"borderColor":"#123456","cornerRadius":7}}]}"##;
        let mut expected = read(ir, "{}", 2.0).nodes[1].style;
        let held = read(ir, r#"{"inuit":{"pressPath":"screen/save"}}"#, 2.0);
        expected.background = Some(0xb0582c80);
        assert_eq!(held.nodes[1].style, expected);
        let custom = read(ir, r##"{"inuit":{"pressPath":"screen/save",
            "pressed":{"screen/save":{"borderColor":"#abcdef"}}}}"##, 2.0);
        assert_eq!(custom.nodes[1].style.background, Some(0xc8643280));
        assert_eq!(custom.nodes[1].style.border_color, 0xabcdefff);
    }

    #[test]
    fn repeated_styles_keep_local_sizes_inheritance_and_warnings() {
        let ir = r#"{"version":7,"root":[{"kind":"forEach","bind":"rows","itemBody":[
            {"kind":"stack","axis":"column","style":{"widthBind":"item.w"},"children":[
                {"kind":"text","bind":"item.title","style":{"fontWeight":600}},
                {"kind":"spacer","style":{"unknown":1}}]}]}]}"#;
        let data = r#"{"rows":[{"w":31,"title":"a"},{"w":47,"title":"b"},{"w":59,"title":"c"}],
            "inuit":{"hover":{"screen/rows[1]":{"fontSize":23}}}}"#;
        let screen = read(ir, data, 1.);
        for (index, width) in [31., 47., 59.].into_iter().enumerate() {
            let Some(row) = screen.nodes.get(index + 1) else { panic!("missing row {index}") };
            assert_eq!(row.style.width, Size::Points(width));
            let Some(text) = screen.node(row.first_child) else { panic!("missing text in row {index}") };
            assert_eq!(text.style.font_size == 23., index == 1);
        }
        assert_eq!(screen.warnings.len(), 3);
    }

    #[test]
    fn disabled_style_wins_over_pressed_and_hover_for_one_loop_item() {
        let ir = r#"{"version":7,"root":[{"kind":"forEach","bind":"rows","itemBody":[
            {"kind":"button","disabled":"item.locked","onClick":"open"}]}]}"#;
        let context = r##"{"rows":[{"locked":true},{"locked":false}],"inuit":{
            "hover":{"screen/rows[0]":{"backgroundColor":"#111111"}},
            "pressed":{"screen/rows[0]":{"backgroundColor":"#222222"},"screen/rows[1]":{"backgroundColor":"#333333"}},
            "disabled":{"screen/rows[0]":{"backgroundColor":"#444444"}}}}"##;
        let screen = read(ir, context, 1.0);
        assert_eq!(screen.nodes[1].style.background, Some(0x444444ff));
        assert_eq!(screen.pressable(1), None);
        assert_eq!(screen.nodes[2].style.background, Some(0x333333ff));
        assert_eq!(screen.pressable(2), Some(2));
    }

    #[test]
    fn native_transforms_use_resolved_factors_and_the_last_origin() {
        let ir = r#"{"version":7,"root":[
            {"kind":"button","style":{"classes":["rotate-12","scale-x-75","scale-y-2","origin-left","origin-top-right"],"rotate":12,"scaleX":0.75,"scaleY":2}},
            {"kind":"button","style":{"rotate":-12,"scaleX":-1,"scaleY":0}},
            {"kind":"button","style":{"rotate":360,"classes":["origin-bottom"]}}
        ]}"#;
        let screen = read(ir, "{}", 2.0);
        assert!(screen.warnings.is_empty());
        let first = screen.nodes[1].style;
        assert_eq!(first.rotate, 12.);
        assert_eq!(first.scale, [0.75, 2.]);
        assert_eq!(first.origin, [1., 0.]);
        let second = screen.nodes[2].style;
        assert_eq!(second.rotate, -12.);
        assert_eq!(second.scale, [-1., 0.]);
        assert_eq!(second.origin, [0.5; 2]);
        let third = screen.nodes[3].style;
        assert_eq!(third.origin, [0.5, 1.]);
        assert!(!third.isolated());
    }

    #[test]
    fn transforms_share_the_eight_group_limit_with_opacity() {
        let mut node = r#"{"kind":"button","style":{"scaleX":2,"rotate":12,"opacity":0.5}}"#.to_string();
        for _ in 0..8 {
            node = format!(r#"{{"kind":"stack","axis":"row","style":{{"rotate":12}},"children":[{node}]}}"#);
        }
        let screen = read(&format!(r#"{{"version":7,"root":[{node}]}}"#), "{}", 1.);
        assert!(screen.nodes[1..=8].iter().all(|node| node.style.transformed()));
        assert!(!screen.nodes[9].style.isolated());
        assert_eq!(screen.warnings.len(), 1);
        assert!(screen.warnings[0].text.contains("eight nested groups"));
    }

    #[test]
    fn line_limits_keep_the_last_valid_clamp_separate_from_truncation() {
        let ir = r#"{"version":7,"root":[
            {"kind":"text","style":{"classes":["line-clamp-2","line-clamp-+003","line-clamp-0","line-clamp-2147483648"]}},
            {"kind":"text","style":{"classes":["truncate","line-clamp-4"],"lineClamp":5}},
            {"kind":"text","style":{"classes":["truncate","line-clamp-4"],"textOverflow":"clip"}},
            {"kind":"text","style":{"classes":["line-clamp-3"],"lineClamp":6}}
        ]}"#;
        let screen = read(ir, "{}", 1.);
        for (node, expected) in screen.nodes[1..].iter().zip([3, 1, 4, 6]) {
            assert_eq!(node.style.line_clamp, expected);
        }
    }

    #[test]
    fn interleaved_edges_reset_only_their_own_sides() {
        let ir = r#"{"version":7,"root":[{"kind":"stack","axis":"row","style":{
            "classes":["rounded-tl-lg","border-y-4","line-clamp-2","rounded-sm","border-l-2",
                       "rounded-br-[1e-1px]","border-x-","border-t-[2.5px]","rounded-trx-lg"],
            "cornerRadius":7,"borderWidth":3}}]}"#;
        let screen = read(ir, "{}", 2.);
        let style = screen.nodes[1].style;
        assert_eq!(style.corners, Some([4., 4., 0.2, 4.]));
        assert_eq!(style.border_sides, Some([5., 2., 8., 2.]));
        assert_eq!(style.line_clamp, 2);
    }

    #[test]
    fn corner_classes_are_applied_in_order_and_scaled_once() {
        let ir = r#"{"version":7,"root":[
            {"kind":"stack","axis":"row","style":{"classes":["rounded-t-lg","rounded-b-sm","rounded-tr-[3.5px]","rounded-bl-none"]}},
            {"kind":"button","style":{"classes":["rounded-l-lg"]}},
            {"kind":"button","style":{"classes":["rounded-none"]}},
            {"kind":"button","style":{"classes":["rounded-r-lg"]}},
            {"kind":"stack","axis":"row","style":{"classes":["rounded-tl-xl","rounded-md","rounded-br-none"],"cornerRadius":6}}
        ]}"#;
        let screen = read(ir, "{}", 2.0);
        let radii = |i: usize| {
            let style = screen.nodes[i].style;
            style.corners.unwrap_or([style.corner_radius; 4])
        };
        assert_eq!(radii(1), [16., 7., 4., 0.]);
        assert_eq!(radii(2), [16., 0., 0., 16.]);
        assert_eq!(radii(3), [0.; 4]);
        assert_eq!(radii(4), [0., 16., 16., 0.]);
        assert_eq!(radii(5), [12., 12., 0., 12.]);
    }

    #[test]
    fn border_classes_name_their_sides_in_order_and_are_scaled_once() {
        let ir = r#"{"version":7,"root":[
            {"kind":"stack","axis":"row","style":{"classes":["border-b","border-#313244"]}},
            {"kind":"stack","axis":"row","style":{"classes":["border","border-t-4"]}},
            {"kind":"stack","axis":"row","style":{"classes":["border-t-4","border"]}},
            {"kind":"stack","axis":"row","style":{"classes":["border-x-2","border-b-[3.5px]","border-l-0"]}},
            {"kind":"stack","axis":"row","style":{"classes":["border-b-0","border-red-500","border-dashed"],"borderWidth":2}},
            {"kind":"stack","axis":"row","style":{"classes":["border-b"],"borderWidth":2}},
            {"kind":"stack","axis":"row","style":{"classes":["flex-1","px-3","py-2","rounded-lg","bg-[#27272a]","text-zinc-100"]}},
            {"kind":"stack","axis":"row","style":{"borderWidth":0}}
        ]}"#;
        let screen = read(ir, "{}", 2.0);
        let borders = |i: usize| screen.nodes[i].style.borders();
        assert_eq!(borders(1), [0.0, 0.0, 2.0, 0.0], "a rule under a title is one point at the bottom");
        assert_eq!(borders(2), [8.0, 2.0, 2.0, 2.0], "a side named after a uniform border keeps its own width");
        assert_eq!(borders(3), [2.0; 4], "a uniform border named later sets every side");
        assert_eq!(borders(4), [0.0, 4.0, 7.0, 0.0]);
        assert_eq!(borders(5), [4.0, 4.0, 0.0, 4.0], "a colour and a style of border name no width");
        assert_eq!(borders(6), [4.0, 4.0, 2.0, 4.0], "a class names one side of a width written as a field");
        assert_eq!(borders(7), [0.0; 4], "a class that names no border draws none, as on the search field of the bar");
        assert_eq!(borders(8), [0.0; 4]);
    }

    #[test]
    fn the_keycap_shows_the_branch_that_is_selected() {
        for (selected, background, ink) in [(true, 0xe4e4e7ff, 0x18181bff), (false, 0x414147ff, 0xededf0ff)] {
            let screen = read(KEYCAP, &format!("{{\"selected\":{selected},\"title\":\"Ctrl\"}}"), 1.0);
            assert_eq!(screen.nodes.len(), 3, "screen, stack and one text");
            let stack = screen.node(1).unwrap();
            assert_eq!(stack.kind, Kind::Stack);
            assert_eq!(stack.style.background, Some(background));
            assert_eq!(stack.style.corner_radius, 4.0);
            assert_eq!((stack.axis, stack.align, stack.justify), (Axis::Row, Align::Center, Justify::Center));
            let text = screen.node(2).unwrap();
            assert_eq!(text.text, "Ctrl");
            assert_eq!((text.style.font_size, text.style.color), (12.0, ink));
            assert!(screen.warnings.is_empty(), "{:?}", screen.warnings);
        }
    }

    #[test]
    fn the_root_lists_its_own_children_and_no_deeper_node() {
        let ir = r#"{"version":7,"root":[{"kind":"stack","axis":"column","children":[{"kind":"text","content":"One"},{"kind":"text","content":"Two"}]},{"kind":"spacer"}]}"#;
        let screen = read(ir, "{}", 1.0);
        // The children of each node follow it as one run, so a stack's children
        // come after all of the root's children.
        let root = screen.node(0).unwrap();
        assert_eq!(root.children(), 1..3);
        assert_eq!(screen.node(1).unwrap().children(), 3..5);
        assert_eq!(screen.node(2).unwrap().children(), 3..3);
        assert_eq!(screen.node(3).unwrap().text, "One");
        assert_eq!(screen.node(4).unwrap().text, "Two");
        assert_eq!(screen.nodes.len(), 5);
        for (index, node) in screen.nodes.iter().enumerate() {
            assert!(node.first_child as usize + node.child_count as usize <= screen.nodes.len(), "{index}");
            for child in node.children() {
                assert_eq!(screen.node(child).unwrap().parent, index as u32, "{index}");
            }
        }
    }

    #[test]
    fn a_stack_counts_the_nodes_a_loop_or_a_condition_becomes() {
        let ir = r#"{"version":7,"root":[{"kind":"stack","axis":"column","children":[{"kind":"text","content":"One"},{"kind":"forEach","bind":"items","itemName":"item","itemBody":[{"kind":"text","content":"","bind":"item"}]}]}]}"#;
        let screen = read(ir, r#"{"items":["a","b","c"]}"#, 1.0);
        assert_eq!(screen.node(1).unwrap().children(), 2..6);
        assert_eq!(screen.node(1).unwrap().child_count, 4);
        assert_eq!(screen.nodes.len(), 6);
    }

    #[test]
    fn an_input_shows_its_value_or_its_placeholder() {
        let ir = r##"{"version":7,"root":[{"kind":"input","placeholder":"Search","bind":"query","secure":false,"multiline":false,"style":{"inputType":"search","fontSize":12.0,"foregroundColor":"#18181b"}}]}"##;
        let filled = read(ir, r#"{"query":"files"}"#, 1.0);
        let input = filled.node(1).unwrap();
        assert_eq!((input.kind, input.text, input.muted), (Kind::Input, "files", false));
        assert!(input.style.clip && input.style.background.is_some());
        let empty = read(ir, "{}", 1.0);
        let input = empty.node(1).unwrap();
        assert_eq!((input.text, input.muted), ("Search", true));
        assert!(empty.warnings.is_empty(), "{:?}", empty.warnings);
    }

    #[test]
    fn a_number_that_does_not_fit_reports_the_room_it_needed() {
        let mut storage = Scratch::new(arena(4096));
        let mut lower = Lower {
            secure_field: &mut |_, _, _| Ok(()),
            points: None,
            action: Action::default(),
            nodes: ScratchVec::with_capacity(&mut storage, 0).unwrap(),
            warnings: ScratchVec::with_capacity(&mut storage, 0).unwrap(),
            pictures: ScratchVec::with_capacity(&mut storage, 0).unwrap(),
            paths: ScratchVec::with_capacity(&mut storage, 0).unwrap(),
            context: Model::Null,
            scale: 1.0,
            tier: 0,
            dark: false,
            template: false,
            gpui: false,
            fixed_row: false,
            mesh_classes: false,
            #[cfg(not(target_os = "none"))]
            styles: RowStyles::default(),
            #[cfg(not(target_os = "none"))]
            location: None,
            rows: ScratchVec::with_capacity(&mut storage, 0).unwrap(),
            inherited: Inherited::default(),
            live: false,
            direct: true,
        };
        for number in [0., -5., 12.5, -12.5, 4294967295., -4294967296., 4294967296.,
                       -9007199254740992., 9007199254740992., -1.2345678901234568e18, 1.2345678901234568e18] {
            let mut scratch = Scratch::new(arena(128));
            assert_eq!(lower.value_text(Model::Num(number), &mut scratch).unwrap(), number.to_string());
        }
        for number in [12345.0_f64, -0.0, -1.0, -12.0, -1234.0, -12345.0, -4294967295.0] {
            let expected = number.to_string();
            let needed = expected.len();
            let mut scratch = Scratch::new(arena(needed - 1));
            let text = lower.value_text(Model::Num(number), &mut scratch);
            assert_eq!(text, Err(ReadError::Scratch(Full { needed })), "{number}");
            assert_eq!(scratch.used(), 0);
            let mut scratch = Scratch::new(arena(needed));
            assert_eq!(lower.value_text(Model::Num(number), &mut scratch), Ok(expected.as_str()));
            assert_eq!(scratch.used(), needed);
        }
    }

    #[test]
    fn an_input_whose_placeholder_is_kept_as_its_label_shows_it() {
        // Inuit's own lowering keeps a placeholder bound to the data as the
        // label of the field, because the parser keeps `:placeholder` among
        // the classes of the input.
        let ir = r##"{"version":7,"root":[{"kind":"input","bind":"query","label":"{placeholder}","placeholder":"","style":{"fontSize":12.0}}]}"##;
        let screen = read(ir, r#"{"placeholder":"Search"}"#, 1.0);
        assert_eq!((screen.nodes[1].text, screen.nodes[1].muted, screen.nodes[1].name), ("Search", true, "Search"));
        let screen = read(ir, r#"{"placeholder":"Search","query":"files"}"#, 1.0);
        assert_eq!((screen.nodes[1].text, screen.nodes[1].muted), ("files", false), "a value is shown in place of the placeholder");
        let screen = read(ir, "{}", 1.0);
        assert_eq!((screen.nodes[1].text, screen.nodes[1].name), ("", "#0"), "a placeholder the data does not hold draws nothing");
    }

    #[test]
    fn an_input_keeps_the_colour_its_placeholder_is_given() {
        let ir = r##"{"version":7,"root":[{"kind":"input","bind":"query","placeholder":"Search","placeholderColor":"#a6adc8","style":{"fontSize":12.0}},{"kind":"input","bind":"other","placeholder":"Search","style":{"fontSize":12.0}}]}"##;
        let screen = read(ir, "{}", 1.0);
        assert_eq!((screen.nodes[1].placeholder_color, screen.nodes[2].placeholder_color), (Some(0xa6adc8ff), None), "a colour named for the placeholder is kept, and one that is not named is not");
        assert!(screen.warnings.is_empty(), "{:?}", screen.warnings);
    }

    #[test]
    fn a_button_keeps_the_gap_between_what_it_holds() {
        let ir = r##"{"version":7,"root":[{"kind":"button","spacing":12.0,"alignItems":"center","style":{"width":300.0,"height":20.0,"padding":0.0},"children":[{"kind":"text","content":"West Loop"},{"kind":"stack","axis":"column","style":{"width":20.0,"height":20.0},"children":[]}]}]}"##;
        let screen = read(ir, "{}", 1.0);
        assert_eq!((screen.nodes[1].spacing, screen.nodes[1].axis), (12.0, Axis::Row), "the gap of the button reaches the layout");
    }

    #[test]
    fn an_input_takes_its_caret_and_its_selection_from_the_context() {
        let ir = r#"{"version":7,"root":[{"kind":"input","bind":"query","placeholder":"Search"}]}"#;
        let screen = read(ir, r##"{"query":"文件","inuit":{"fields":{"#0":{"caret":9}}}}"##, 1.0);
        let input = screen.node(1).unwrap();
        assert_eq!(input.bind, "query", "the binding is kept for whoever keeps the field's state");
        assert_eq!(input.caret, Some(Caret { selection: Selection::at(6), marked: None }), "a position inside a character or past the end is the start before it");
        let screen = read(ir, r##"{"query":"文件","inuit":{"fields":{"#0":{"caret":6,"anchor":0,"marked":[0,3]}}}}"##, 1.0);
        assert_eq!(
            screen.node(1).unwrap().caret,
            Some(Caret { selection: Selection { caret: 6, anchor: 0 }, marked: Some((0, 3)) })
        );
        let screen = read(ir, r##"{"query":"files","inuit":{"fields":{"#1":{"caret":2}}}}"##, 1.0);
        assert_eq!(screen.node(1).unwrap().caret, None, "the state of another field is not this one's");
        assert_eq!(read(ir, r#"{"query":"files"}"#, 1.0).node(1).unwrap().caret, None, "a context that says nothing draws no caret");
        assert!(screen.warnings.is_empty(), "{:?}", screen.warnings);
    }

    /// The node of a screen that lies at a path.
    fn at<'a>(screen: &Screen<'a>, path: &str) -> Node<'a> {
        screen.nodes.iter().find(|node| node.path == path).copied().unwrap()
    }

    #[test]
    fn the_focus_path_distinguishes_inputs_that_share_a_caret_key() {
        let ir = r#"{"version":7,"root":[
            {"kind":"stack","axis":"row","children":[{"kind":"input","bind":"first"}]},
            {"kind":"stack","axis":"row","children":[{"kind":"input","bind":"second"}]}]}"#;
        let screen = read(ir, r##"{"inuit":{"fields":{"#0":{"caret":0}},"focusPath":"screen/#1/#0"}}"##, 1.0);
        let focused = at(&screen, "screen/#1/#0");
        assert!(focused.caret.is_some() && focused.focused, "the input that has the focus draws the caret kept for its key");
        let other = at(&screen, "screen/#0/#0");
        assert_eq!((other.key, other.caret, other.focused), ("#0", None, false), "the other input has the same key and no caret");

        let screen = read(ir, r##"{"inuit":{"fields":{"#0":{"caret":0}}}}"##, 1.0);
        for path in ["screen/#0/#0", "screen/#1/#0"] {
            let input = at(&screen, path);
            assert!(input.caret.is_some() && input.focused, "a context that keeps carets by key alone draws them as before");
        }
    }

    #[test]
    fn a_named_padding_of_zero_and_a_wrapping_row_are_kept() {
        let ir = r#"{"version":7,"root":[{"kind":"button","label":"Go","style":{"padding":0.0,"cornerRadius":0.0}},{"kind":"stack","axis":"row","style":{"flexWrap":true},"children":[{"kind":"text","content":"a"}]}]}"#;
        let screen = read(ir, "{}", 2.0);
        assert!(screen.warnings.is_empty(), "{:?}", screen.warnings);
        assert_eq!(screen.node(1).unwrap().style.padding, Edges::ZERO);
        assert_eq!(screen.node(1).unwrap().style.corner_radius, 0.0);
        assert!(screen.node(2).unwrap().style.wrap);
    }

    #[test]
    fn a_missing_binding_makes_a_condition_false_and_an_item_can_be_named_by_position() {
        let ir = r#"{"version":7,"root":[{"kind":"if","condition":"on","thenChildren":[{"kind":"text","content":"yes"}],"elseChildren":[{"kind":"text","content":"","bind":"items[1].label"}]}]}"#;
        let screen = read(ir, r#"{"items":[{"label":"First"},{"label":"Second"}]}"#, 1.0);
        assert_eq!(screen.nodes.len(), 2, "only the other branch is read");
        assert_eq!(screen.node(1).unwrap().text, "Second");
        let refused = read_view_ir(br#"{"version":7,"root":[{"kind":"if","condition":"count + 1","thenChildren":[]}]}"#, None, 1.0, &mut Scratch::new(arena(64 * 1024)));
        assert!(matches!(refused, Err(ReadError::UnsupportedExpression { .. })), "{refused:?}");
    }

    #[test]
    fn a_scale_turns_points_into_device_pixels() {
        let screen = read(KEYCAP, r#"{"selected":true,"title":"Ctrl"}"#, 2.0);
        assert_eq!(screen.node(1).unwrap().style.corner_radius, 8.0);
        assert_eq!(screen.node(2).unwrap().style.font_size, 24.0);
    }

    #[test]
    fn actions_substitute_each_model_value_once() {
        let ir = r#"{"version":7,"root":[
            {"kind":"button","onClick":"{ action }"},
            {"kind":"button","onClick":"open:{action}:now"},
            {"kind":"button","onClick":"{empty}{action}{id}:done"},
            {"kind":"button","onClick":"{empty}{empty}{empty}{action}:{id}:done"},
            {"kind":"button","onClick":"a:{id}/{action}/{empty}/{id}:end"},
            {"kind":"button","onClick":"雪}{ id }{action}終"}
        ]}"#;
        let screen = read(ir, r#"{"empty":"","action":"臺北/{id}","id":42}"#, 1.0);
        let mut buttons = screen.nodes.iter().filter(|n| n.kind == Kind::Button).map(|n| n.event);
        assert_eq!(buttons.next(), Some("臺北/{id}"));
        assert_eq!(buttons.next(), Some("open:臺北/{id}:now"));
        assert_eq!(buttons.next(), Some("臺北/{id}42:done"));
        assert_eq!(buttons.next(), Some("臺北/{id}:42:done"));
        assert_eq!(buttons.next(), Some("a:42/臺北/{id}//42:end"));
        assert_eq!(buttons.next(), Some("雪}42臺北/{id}終"));
    }

    #[test]
    fn action_errors_report_the_first_bad_expression_or_the_unclosed_handler() {
        for (handler, bad) in [
            ("go:{id}tail{", "go:{id}tail{"),
            ("{ bad + 1 }tail{", "bad + 1"),
            ("{{id}}", "{id"),
            ("{}", ""),
        ] {
            let ir = r#"{"version":7,"root":[{"kind":"button","onClick":"ACTION"}]}"#.replace("ACTION", handler);
            let mut bytes = [0; 8192];
            let result = read_view_ir(ir.as_bytes(), Some(br#"{"id":42}"#), 1., &mut Scratch::new(&mut bytes));
            assert_eq!(result.unwrap_err(), unsupported_expression(1, bad), "{handler}");
        }
    }

    #[test]
    fn repeated_actions_reuse_only_the_template_not_the_row_values() {
        let ir = r#"{"version":7,"root":[
            {"kind":"forEach","bind":"items","itemBody":[{"kind":"button","onClick":"{item.a}:{item.b}/{item.a}{item.b}"}]},
            {"kind":"forEach","bind":"items","itemBody":[{"kind":"button","onClick":"fixed"}]},
            {"kind":"forEach","bind":"items","itemBody":[{"kind":"button","onClick":"{item.b}!"}]}
        ]}"#;
        let screen = read(ir, r#"{"items":[{"a":"雪","b":7},{"a":"{item.b}","b":32}]}"#, 1.0);
        let events = screen.nodes.iter().filter(|n| n.kind == Kind::Button).map(|n| n.event);
        assert!(events.eq(["雪:7/雪7", "{item.b}:32/{item.b}32", "fixed", "fixed", "7!", "32!"]));
    }

    #[test]
    fn a_list_opens_a_scope_and_an_event_is_resolved_for_each_item() {
        let ir = r#"{"version":7,"root":[{"kind":"forEach","bind":"items","itemName":"item","itemBody":[{"kind":"button","label":"","labelParts":[{"kind":"expr","value":"item.label"}],"onClick":"choose:{item.id}","style":{"padding":16.0}}]}]}"#;
        let context = r#"{"items":[{"id":0,"label":"Lake trail"},{"id":1,"label":"Ridge map"}]}"#;
        let screen = read(ir, context, 1.0);
        assert_eq!(screen.nodes.len(), 5, "screen, two buttons and their two labels");
        let second = screen.find("items[1]").unwrap();
        let button = screen.node(second).unwrap();
        assert_eq!(button.kind, Kind::Button);
        assert_eq!(button.event, "choose:1");
        assert_eq!(screen.node(button.first_child).unwrap().text, "Ridge map");
        assert_eq!(screen.pressable(button.first_child), Some(second));
    }

    #[test]
    fn a_conditional_reuses_only_an_item_address_that_spells_the_key() {
        let ir = r#"{"version":7,"root":[
            {"kind":"forEach","bind":"rows","itemBody":[{"kind":"if","condition":"item",
                "thenChildren":[{"kind":"input","bind":"item"}],
                "elseChildren":[{"kind":"spacer"},{"kind":"spacer"}]}]},
            {"kind":"forEach","bind":"groups","itemBody":[
                {"kind":"forEach","bind":"tags","itemBody":[{"kind":"if","condition":"item",
                    "thenChildren":[{"kind":"input","bind":"item"}]}]}]},
            {"kind":"forEach","bind":"grid[0]","itemBody":[{"kind":"if","condition":"item",
                "thenChildren":[{"kind":"input","bind":"item"}]}]},
            {"kind":"forEach","bind":"tags","itemBody":[{"kind":"if","condition":"item",
                "thenChildren":[{"kind":"input","bind":"item","style":{"id":"editor"}}]}]}
        ]}"#;
        let screen = read(ir, r#"{"rows":["","b"],"groups":[1,2],"tags":["x"],"grid":[["y"]]}"#, 1.0);
        let [_, first, second, single, left, right, nested, named] = screen.nodes else { panic!() };
        assert_eq!((first.key, second.key), ("rows[0].#0", "rows[0].#1"));
        assert_eq!(single.key, "rows[1]");
        assert!(core::ptr::eq(single.key, single.bind), "one copy in the caller's scratch");
        assert_eq!((left.key, right.key), ("groups[0].tags[0]", "groups[1].tags[0]"));
        assert_eq!((left.bind, right.bind), ("tags[0]", "tags[0]"));
        assert_eq!((nested.key, nested.bind), ("grid[0][0]", "grid[0].0"));
        assert_eq!((named.key, named.bind), ("editor", "tags[0]"));
    }

    #[test]
    fn twenty_unnamed_children_fit_in_sixteen_kib() {
        let spacers = r#",{"kind":"spacer","size":1}"#.repeat(19);
        let ir = format!(r#"{{"version":7,"root":[{{"kind":"text","bind":"title","style":{{"fontSize":12}}}}{spacers}]}}"#);
        let mut room = [0; 16 * 1024];
        let screen = read_view_ir(ir.as_bytes(), Some(br#"{"title":"AV"}"#), 1., &mut Scratch::new(&mut room)).unwrap();
        assert_eq!(screen.nodes[1].text, "AV");
        let last = screen.node(20).unwrap();
        assert_eq!((last.key, last.path), ("#19", "screen/#19"));
    }

    #[test]
    fn a_fixed_list_fits_without_reserving_hidden_or_conditional_rows() {
        let context = format!(r#"{{"items":[true{}]}}"#, ",false".repeat(47));
        let fixed = r#"{"version":7,"root":[{"kind":"forEach","bind":"items","itemBody":[{"kind":"spacer"}]}]}"#;
        let mut room = [0; 48 * 1024];
        let screen = read_view_ir(fixed.as_bytes(), Some(context.as_bytes()), 1., &mut Scratch::new(&mut room)).unwrap();
        assert_eq!(screen.nodes.len(), 49);
        assert_eq!(screen.node(48).unwrap().key, "items[47]");

        let sparse = r#"{"version":7,"root":[{"kind":"forEach","bind":"items","itemBody":[
            {"kind":"spacer","style":{"hidden":true}},
            {"kind":"if","condition":"item","thenChildren":[{"kind":"spacer"}]}]}]}"#;
        let screen = read_view_ir(sparse.as_bytes(), Some(context.as_bytes()), 1., &mut Scratch::new(&mut room[..16 * 1024])).unwrap();
        assert_eq!(screen.nodes.len(), 2);
    }

    #[test]
    fn a_node_inuit_does_not_draw_is_refused_by_name() {
        let ir = r#"{"version":7,"root":[{"kind":"slider","label":"","bind":"x","value":1.0,"min":0.0,"max":2.0}]}"#;
        let error = read_view_ir(ir.as_bytes(), None, 1.0, &mut Scratch::new(arena(4096))).unwrap_err();
        assert_eq!(error, unknown_kind(1, "slider"));
        assert!(error.to_string().contains("slider"), "{}", error);
    }

    #[test]
    fn a_picker_compares_lowercase_items_of_a_literal_list() {
        let ir = r#"{"version":7,"root":[
            {"kind":"forEach","bind":"[\"Top\", \"Center\", \"Bottom\"].iter()","itemName":"pos","itemBody":[
                {"kind":"if","condition":"self.picker_position == pos.to_lowercase()",
                 "thenChildren":[{"kind":"text","bind":"pos"}]}
            ]}
        ]}"#;
        let screen = read(ir, r#"{"self":{"picker_position":"center"}}"#, 1.0);
        assert_eq!(screen.nodes.len(), 2);
        assert_eq!(screen.nodes[1].text, "Center");
    }

    #[test]
    fn methods_read_the_current_item_and_its_position() {
        let ir = br#"{"version":7,"root":[
            {"kind":"forEach","bind":"themes.iter().enumerate()","itemName":"theme","itemBody":[
                {"kind":"if","condition":"theme.0 == selected && !theme.1.is_empty()","thenChildren":[
                    {"kind":"text","bind":"theme.1.to_lowercase()"},
                    {"kind":"text","bind":"theme.0.to_string()"}
                ]}
            ]}
        ]}"#;
        let data = r#"{"themes":["Other","ÉTÉ"],"selected":1}"#;
        let (screen, direct) = read_for_cache(ir, Some(data.as_bytes()), 1.0, &mut Scratch::new(arena(65536))).unwrap();
        assert!(!direct);
        assert_eq!(screen.nodes.len(), 3);
        assert_eq!(screen.nodes[1].text, "été");
        assert_eq!(screen.nodes[2].text, "1");
    }

    #[test]
    fn numeric_conditions_respect_endpoints() {
        let ir = r#"{"version":7,"root":[
            {"kind":"forEach","bind":"rows","itemName":"row","itemBody":[
                {"kind":"if","condition":"row.count >= 2 && row.count <= limit","thenChildren":[
                    {"kind":"text","bind":"row.name"}]},
                {"kind":"if","condition":"2 < row.count && limit > row.count","thenChildren":[
                    {"kind":"text","content":"inside"}]},
                {"kind":"if","condition":"-0.25 <= row.count && row.count < 1.5e0","thenChildren":[
                    {"kind":"text","bind":"row.name"}]},
                {"kind":"if","condition":"row.count == 2.5","thenChildren":[
                    {"kind":"text","content":"exact"}]}
            ]}
        ]}"#;
        let data = r#"{"limit":4,"rows":[{"count":-0.5,"name":"below"},{"count":-0.25,"name":"low"},
            {"count":1.5,"name":"excluded"},{"count":2,"name":"first"},
            {"count":2.5,"name":"middle"},{"count":4,"name":"last"},{"count":5,"name":"high"}]}"#;
        let screen = read(ir, data, 1.0);
        let labels: Vec<_> = screen.nodes.iter().skip(1).map(|node| node.text).collect();
        assert_eq!(labels, ["low", "first", "middle", "inside", "exact", "last"]);
    }

    #[test]
    fn quoted_comparisons_keep_operators_inside_the_string() {
        let data = br#"{"name":"a\"&&==!=<>","n":2,"s":"2","items":[]}"#;
        for (condition, visible) in [
            (r#"n > 1 && "a\"&&==!=<>" == name && !off"#, true),
            (r#"name != "a\"&&==!=<>""#, false),
            (r#""==" != name && "&&".len() == 2"#, true),
            (r#"missing == "" && items != "" && true == "true""#, true),
            (r#"s == "2" && n != s"#, true),
            (r#""9007199254740993" != "9007199254740992""#, true),
        ] {
            let ir = format!(r#"{{"version":7,"root":[{{"kind":"if","condition":{condition:?},"thenChildren":[{{"kind":"text","content":"yes"}}]}}]}}"#);
            let (screen, direct) = read_for_cache(ir.as_bytes(), Some(data), 1.0, &mut Scratch::new(arena(65536))).unwrap();
            assert_eq!(screen.nodes.len() == 2, visible, "{condition}");
            assert!(!direct, "{condition}");
        }
    }

    #[test]
    fn condition_literals_round_like_model_numbers() {
        let ir = r#"{"version":7,"root":[{"kind":"if",
            "condition":"values.0 == 10000000000000000650 && 002 == 2 && 00 == 0",
            "thenChildren":[{"kind":"text","content":"equal"}]}]}"#;
        let screen = read(ir, r#"{"values":[10000000000000000650]}"#, 1.0);
        assert_eq!(screen.nodes[1].text, "equal");
    }

    #[test]
    fn an_empty_list_is_distinct_from_a_missing_list() {
        let ir = r#"{"version":7,"root":[{"kind":"if","condition":"!waiting && data.rows.is_empty() && !data.check",
            "thenChildren":[{"kind":"text","content":"empty"}]}]}"#;
        assert_eq!(read(ir, r#"{"data":{"rows":[]}}"#, 1.0).nodes[1].text, "empty");
        for data in [r#"{}"#, r#"{"data":{"rows":[1]}}"#, r#"{"waiting":true,"data":{"rows":[]}}"#] {
            assert_eq!(read(ir, data, 1.0).nodes.len(), 1);
        }
    }

    #[test]
    fn refused_calls_keep_the_node_and_whole_condition() {
        for condition in ["!line.unknown()", "line.is_empty(1)", "off && missing.bad()", "count.is_empty()",
                          "count <= rows", "count < 1 < 2", "count >=", "off && count <> 2",
                          "count == 1.2.3", "count < -1e", "count > 1e400", "off && count == 1.",
                          r#"9007199254740993 == "9007199254740992""#, r#""x" != -9007199254740992"#,
                          r#"1e-7 == "0.0000001""#, r#"count == "0""#,
                          r#"off && count == "abc"#, r#"count == "x" junk"#, r#"count > "1""#,
                          r#"count == "\u0030""#, r#"count != "x" == "y""#, r#"count == "x" &&"#] {
            let ir = format!(r#"{{"version":7,"root":[{{"kind":"text"}},{{"kind":"if","condition":{condition:?}}}]}}"#);
            let result = read_view_ir(ir.as_bytes(), Some(br#"{"count":0,"rows":[]}"#), 1.0, &mut Scratch::new(arena(65536)));
            assert_eq!(result, Err(unsupported_expression(2, condition)));
        }
    }

    #[test]
    fn a_bad_index_does_not_read_the_bare_name() {
        for bind in ["query[bad]", "query[]", "query[-1]", "query[+1]", "query[1", "query[1]x",
            "query[0][1]", "query[18446744073709551616]", "nested.query[bad]"] {
            let ir = format!(r#"{{"version":7,"root":[{{"kind":"text","bind":"{bind}"}}]}}"#);
            let context = br#"{"query":"files","nested":{"query":"files"}}"#;
            let result = read_view_ir(ir.as_bytes(), Some(context), 1.0, &mut Scratch::new(arena(16384)));
            assert_eq!(result, Err(unsupported_expression(1, bind)));
        }
    }

    #[test]
    fn a_text_reads_an_indexed_value() {
        let ir = r#"{"version":7,"root":[
            {"kind":"text","bind":"rows[1]"},
            {"kind":"text","bind":"rows[0].1"},
            {"kind":"text","bind":"groups[1].tags[0].name"}
        ]}"#;
        let context = r#"{"rows":[["a","b"],"second"],"groups":[{},{"tags":[{"name":"tag"}]}]}"#;
        let screen = read(ir, context, 1.0);
        assert_eq!(screen.nodes[1].text, "second");
        assert_eq!(screen.nodes[2].text, "b");
        assert_eq!(screen.nodes[3].text, "tag");
    }

    #[test]
    fn controls_with_a_bad_index_are_refused() {
        for kind in ["input", "picker", "tabs"] {
            let ir = format!(r#"{{"version":7,"root":[{{"kind":"{kind}","bind":"query[bad]","options":[],"tabs":[]}}]}}"#);
            let result = read_view_ir(ir.as_bytes(), Some(br#"{"query":"files"}"#), 1., &mut Scratch::new(arena(16384)));
            assert_eq!(result, Err(unsupported_expression(1, "query[bad]")), "{kind}");
        }
    }

    #[test]
    fn tab_values_must_be_distinct_after_binding() {
        let ir = r#"{"version":7,"root":[{"kind":"tabs","bind":"page","tabs":[
            {"value":"files","label":"Documents"},{"value":"{key}","label":"Photos"}
        ]}]}"#;
        let good = read(ir, r#"{"key":"photos"}"#, 1.);
        assert!(good.nodes.iter().any(|n| n.key == "photos"));
        let result = read_view_ir(ir.as_bytes(), Some(br#"{"key":"files"}"#), 1., &mut Scratch::new(arena(64 * 1024)));
        assert_eq!(result, Err(ReadError::BadField { at: 1, field: "unique tab values" }));
    }

    #[test]
    fn progress_reports_the_clamped_fill() {
        let ir = r#"{"version":7,"root":[{"kind":"progress","value":"{amount + 5}","max":80}]}"#;
        for (data, expected) in [(r#"{"amount":-7}"#, "0"), (r#"{"amount":78}"#, "80")] {
            let screen = read(ir, data, 1.);
            let bar = screen.nodes[1].semantics.unwrap();
            assert_eq!((bar.value, bar.max), (expected, "80"));
        }
    }

    #[test]
    fn a_progress_label_bound_to_a_boolean_is_refused() {
        let ir = br#"{"version":7,"root":[{"kind":"progress","value":20,"max":80,"label":"{caption}"}]}"#;
        let result = read_view_ir(ir, Some(br#"{"caption":true}"#), 1., &mut Scratch::new(arena(64 * 1024)));
        assert_eq!(result, Err(ReadError::BadField { at: 1, field: "label" }));
    }

    #[test]
    fn a_progress_label_with_an_unsupported_expression_is_refused() {
        let ir = br#"{"version":7,"root":[{"kind":"progress","value":20,"max":80,"label":"{caption + 1}"}]}"#;
        let result = read_view_ir(ir, Some(br#"{"caption":"Loading"}"#), 1., &mut Scratch::new(arena(64 * 1024)));
        assert_eq!(result, Err(unsupported_expression(1, "caption + 1")));
    }

    #[test]
    fn a_progress_label_reads_a_string_or_an_absent_path() {
        let ir = br#"{"version":7,"root":[{"kind":"progress","value":20,"max":80,"label":"{caption}"}]}"#;
        for (data, expected) in [(r#"{"caption":"Loading"}"#, "Loading"), (r#"{}"#, "")] {
            let screen = read_view_ir(ir, Some(data.as_bytes()), 1., &mut Scratch::new(arena(64 * 1024))).unwrap();
            assert_eq!(screen.nodes[1].name, expected);
        }
    }

    #[test]
    fn an_expression_that_is_not_a_name_is_refused() {
        let ir = r#"{"version":7,"root":[{"kind":"text","content":"","bind":"count + 1"}]}"#;
        let error = read_view_ir(ir.as_bytes(), Some(br#"{"count":1}"#), 1.0, &mut Scratch::new(arena(4096)));
        assert_eq!(error, Err(unsupported_expression(1, "count + 1")));
    }

    #[test]
    fn a_binding_the_data_lacks_draws_nothing_and_does_not_refuse_the_screen() {
        // A bar before its first search: no rows, no note and no picture.
        let ir = r#"{"version":7,"root":[{"kind":"stack","axis":"column","children":[{"kind":"text","content":"","bind":"note"},{"kind":"forEach","bind":"rows","itemBody":[{"kind":"text","content":"","bind":"row.label"}]},{"kind":"image","srcBind":"lens","style":{"width":8.0,"height":8.0}},{"kind":"button","onClick":"pick:{choice}","children":[{"kind":"text","content":"Go"}]}]}]}"#;
        let screen = read_view_ir(ir.as_bytes(), Some(br#"{"other":1}"#), 1.0, &mut Scratch::new(arena(64 * 1024))).expect("the screen is read");
        let texts: Vec<&str> = screen.nodes.iter().filter(|node| node.kind == Kind::Text).map(|node| node.text).collect();
        assert_eq!(texts, ["", "Go"], "an empty text, no rows from the loop, and the label of the button: {texts:?}");
        let picture = screen.nodes.iter().find(|node| node.kind == Kind::Image).expect("the picture node is there");
        assert!(picture.src.is_empty(), "the picture the data does not hold is not drawn");
        let button = screen.nodes.iter().find(|node| node.kind == Kind::Button).expect("the button is there");
        assert_eq!(button.event, "pick:", "an event that names a value the data lacks keeps its own name and adds nothing: `{}`", button.event);
        // The data of a screen is one JSON object. Anything else is refused.
        for data in [br#"[]"#.as_slice(), br#""text""#, b"3"] {
            assert_eq!(read_view_ir(ir.as_bytes(), Some(data), 1.0, &mut Scratch::new(arena(4096))), Err(ReadError::NotAnObject));
        }
    }

    #[test]
    fn bound_pixels_require_whole_dimensions_before_converting_samples() {
        let ir = br#"{"version":7,"root":[{"kind":"image","srcBind":"p"}]}"#;
        for data in [
            br#"{"p":{"width":1.5,"height":2,"rgba":[0,1,2,3,4,5,6,7,8,9,10,11]}}"#.as_slice(),
            br#"{"p":{"width":2,"height":0.5,"rgba":[0,1,2,3]}}"#,
            br#"{"p":{"width":4294967295,"height":4294967295,"rgba":[]}}"#,
            br#"{"p":{"width":1,"height":1,"rgba":[0,1,2,256]}}"#,
        ] {
            let mut bytes = [0; 16384];
            let result = read_view_ir(ir, Some(data), 1., &mut Scratch::new(&mut bytes));
            assert!(matches!(result, Err(ReadError::BadField { field: "rgba", .. })));
        }
    }

    #[test]
    fn a_style_that_is_not_drawn_is_named_in_a_warning() {
        let ir = r##"{"version":7,"root":[{"kind":"text","content":"x","style":{"shadowColor":"#000000","opacity":0.5,"htmlTag":"span"}}]}"##;
        let screen = read(ir, "{}", 1.0);
        assert_eq!(screen.nodes[1].style.opacity, 0.5);
        assert_eq!(screen.warnings.len(), 1, "{:?}", screen.warnings);
        assert_eq!(screen.warnings[0].node, 1);
        assert!(screen.warnings.iter().all(|w| w.text.contains("not drawn")));
    }

    #[test]
    fn another_version_and_a_small_arena_are_reported() {
        let ir = r#"{"version":6,"root":[]}"#;
        assert_eq!(read_view_ir(ir.as_bytes(), None, 1.0, &mut Scratch::new(arena(4096))), Err(ReadError::OtherVersion(6.0)));
        let error = read_view_ir(KEYCAP.as_bytes(), None, 1.0, &mut Scratch::new(arena(64))).unwrap_err();
        assert!(
            matches!(error, ReadError::Scratch(full) if full.needed > 64)
                || matches!(error, ReadError::Json(JsonError::Full(_))),
            "{error}"
        );
        assert_eq!(read_view_ir(KEYCAP.as_bytes(), None, 0.0, &mut Scratch::new(arena(4096))), Err(ReadError::BadScale(0.0)));
    }

    #[test]
    fn a_plain_button_gets_the_default_look_and_its_label_is_centred() {
        let ir = r#"{"version":7,"root":[{"kind":"button","label":"Open","onClick":"open"}]}"#;
        let screen = read(ir, "{}", 1.0);
        let button = screen.node(1).unwrap();
        assert_eq!(button.style.background, Some(theme::BUTTON_BACKGROUND));
        assert_eq!(button.style.corner_radius, theme::BUTTON_RADIUS);
        assert_eq!(button.style.padding.horizontal(), 2.0 * theme::BUTTON_PADDING);
        assert_eq!(button.event, "open");
        let label = screen.node(button.first_child).unwrap();
        assert_eq!((label.text, label.style.text_align), ("Open", Align::Center));
    }

    #[test]
    fn a_button_lays_its_content_out_in_a_row_and_reads_where_the_template_puts_it() {
        let told = read(r#"{"version":7,"root":[{"kind":"button","axis":"column","justifyContent":"center","alignItems":"end","style":{"padding":16.0},"children":[{"kind":"text","content":"Open"}]}]}"#, "{}", 1.0);
        let button = told.node(1).unwrap();
        assert_eq!((button.axis, button.align, button.justify), (Axis::Column, Align::End, Justify::Center));
        assert_eq!(button.child_count, 1, "the content stays the button's children");
        let plain = read(r#"{"version":7,"root":[{"kind":"button","style":{},"children":[{"kind":"text","content":"Open"}]}]}"#, "{}", 1.0);
        let button = plain.node(1).unwrap();
        assert_eq!((button.axis, button.align, button.justify), (Axis::Row, Align::Center, Justify::Start), "content that is told nothing starts at the left");
        let native = read(r#"{"version":7,"root":[{"kind":"button","label":"Open","onClick":"open"}]}"#, "{}", 1.0);
        let button = native.node(1).unwrap();
        assert_eq!((button.axis, button.align, button.justify), (Axis::Row, Align::Center, Justify::Center), "a label alone is centred, as a native control centres it");
    }

    #[test]
    fn an_item_of_a_list_is_named_by_its_position_after_a_dot_as_well_as_in_brackets() {
        let ir = r#"{"version":7,"root":[{"kind":"text","content":"","bind":"actions.0.label"},{"kind":"if","condition":"actions.1.primary","thenChildren":[{"kind":"text","content":"primary"}],"elseChildren":[{"kind":"text","content":"not primary"}]},{"kind":"forEach","bind":"lists.0","itemBody":[{"kind":"text","content":"","bind":"item"}]}]}"#;
        let context = r#"{"actions":[{"label":"Open"},{"label":"Save","primary":true}],"lists":[["a","b"]]}"#;
        let screen = read(ir, context, 1.0);
        assert_eq!(screen.node(1).unwrap().text, "Open", "the position after the dot names the item");
        assert_eq!(screen.node(2).unwrap().text, "primary", "and a condition may name an item that way");
        assert_eq!((screen.node(3).unwrap().text, screen.node(4).unwrap().text), ("a", "b"), "and a loop may run over an item that way");
        let refused = read_view_ir(br#"{"version":7,"root":[{"kind":"text","content":"","bind":"actions.-1.label"}]}"#, Some(owned(context)), 1.0, &mut Scratch::new(arena(4096)));
        assert!(matches!(refused, Err(ReadError::UnsupportedExpression { .. })), "a step that is neither a name nor a position is still refused: {refused:?}");
    }

    #[test]
    fn font_coordinates_inherit_independently_and_only_tracking_scales() {
        let ir = r#"{"version":7,"root":[{"kind":"stack","axis":"column",
            "style":{"fontWeight":537,"fontWidth":85.5,"fontStyle":"italic","letterSpacing":-0.5},
            "children":[{"kind":"text","style":{"fontSlant":-9.25,"fontOpticalSizing":32},"parts":[
                {"kind":"literal","value":"A"},
                {"kind":"literal","value":"B","style":{"fontWeight":1,"fontStyle":"normal","letterSpacing":0.25}},
                {"kind":"literal","value":"C","style":{"italic":false,"fontWeight":1000,"letterSpacing":0}}]},
                {"kind":"button","label":"OK"}]}]}"#;
        let screen = read(ir, "{}", 2.0);
        assert!(screen.warnings.is_empty());
        let line = screen.nodes.iter().find(|n| n.text == "ABC").unwrap();
        let axes = FontAxes {
            width: Some(171 << 15), slant: Some(-37 << 14),
            optical_size: Some(32 << 16), italic: Some(1 << 16),
        };
        assert_eq!(line.style.axes, axes);
        assert_eq!((line.style.font_weight, line.style.letter_spacing), (537, -1.0));
        #[cfg(not(target_os = "none"))]
        {
            let [a, b, c] = line.inline else { panic!("expected three runs") };
            assert_eq!((a.axes, a.font_weight, a.letter_spacing), (axes, 537, -1.0));
            assert_eq!(b.axes, FontAxes { italic: Some(0), ..axes });
            assert_eq!((b.font_weight, b.letter_spacing), (1, 0.5));
            assert_eq!((c.axes, c.font_weight, c.letter_spacing), (b.axes, 1000, 0.0));
        }
        let label = screen.nodes.iter().find(|n| n.text == "OK").unwrap();
        assert_eq!(label.style.axes, FontAxes { slant: None, optical_size: None, ..axes });
        assert_eq!((label.style.font_weight, label.style.letter_spacing), (537, -1.0));
    }

    #[test]
    fn invalid_font_coordinates_report_the_field() {
        for (field, value) in [
            ("fontWeight", "0"), ("fontWeight", "1001"), ("fontWeight", "537.5"),
            ("fontWidth", "0"), ("fontWidth", "32768"), ("fontSlant", "-90"),
            ("fontOpticalSizing", "-1"), ("fontStyle", "\"oblique\""), ("letterSpacing", "1e38"),
        ] {
            let ir = format!(r#"{{"version":7,"root":[{{"kind":"text","style":{{"{field}":{value}}}}}]}}"#);
            let result = read_view_ir(owned(&ir), None, 4.0, &mut Scratch::new(arena(16384)));
            assert_eq!(result.err(), Some(ReadError::BadField { at: 1, field }), "{ir}");
        }
    }

    #[test]
    fn native_button_labels_inherit_the_same_type_as_text_children() {
        let ir = r##"{"version":7,"root":[{"kind":"stack","axis":"column",
            "style":{"fontSize":20,"lineHeight":1.5,"fontFamily":"mono","foregroundColor":"#106544"},
            "children":[{"kind":"button","label":"Open"},
                {"kind":"button","labelParts":[{"kind":"expr","value":"title"}],"style":{"foregroundColor":"transparent"}},
                {"kind":"button","children":[{"kind":"text","content":"Child"}]}]}]}"##;
        let screen = read(ir, r#"{"title":"Save"}"#, 2.);
        for label in ["Open", "Save", "Child"] {
            let style = screen.nodes.iter().find(|node| node.text == label).unwrap().style;
            assert_eq!((style.font_size, style.line_height, style.family), (40., Some(60.), Family::Mono), "{label}");
            assert_eq!(style.color, if label == "Save" { 0 } else { 0x106544ff });
        }
    }

    #[test]
    fn a_weight_a_colour_and_a_size_named_on_a_box_reach_the_text_inside_it() {
        let ir = r##"{"version":7,"root":[{"kind":"stack","axis":"column","style":{"fontWeight":600,"foregroundColor":"#ff0000","fontSize":20.0,"fontFamily":"mono"},"children":[{"kind":"text","content":"x"},{"kind":"button","style":{"fontWeight":700},"children":[{"kind":"text","content":"y"}]},{"kind":"text","content":"z","style":{"fontWeight":400}}]}]}"##;
        let screen = read(ir, "{}", 2.0);
        let text = |wanted: &str| screen.nodes.iter().find(|node| node.text == wanted).expect("the text is there");
        let inner = text("x");
        assert_eq!((inner.style.font_weight, inner.style.font_size, inner.style.family), (600, 40.0, Family::Mono));
        assert_eq!(Some(inner.style.color), color::from_hex("#ff0000"), "the colour of the box reaches the text");
        assert_eq!(text("y").style.font_weight, 700, "the nearest box that names a weight wins");
        assert_eq!(text("z").style.font_weight, 400, "a text keeps the weight it names");
        assert_eq!(text("z").style.color, inner.style.color, "and takes the colour it does not name");
        // What one branch names does not reach another.
        let ir = r#"{"version":7,"root":[{"kind":"stack","axis":"column","children":[{"kind":"stack","axis":"column","style":{"fontWeight":700},"children":[{"kind":"text","content":"y"}]},{"kind":"text","content":"w"}]}]}"#;
        let screen = read(ir, "{}", 1.0);
        let sibling = screen.nodes.iter().find(|node| node.text == "w").expect("the text is there");
        assert_eq!(sibling.style.font_weight, 400, "a weight named in one branch stays in that branch");
    }

    #[test]
    fn a_family_names_the_font_a_text_is_drawn_with() {
        let ir = r#"{"version":7,"root":[{"kind":"text","content":"x","style":{"fontFamily":"mono"}},{"kind":"text","content":"y","style":{"fontFamily":"serif"}},{"kind":"text","content":"w","style":{"fontFamily":"sans"}},{"kind":"text","content":"z"}]}"#;
        let screen = read(ir, "{}", 1.0);
        let families = [1, 2, 3, 4].map(|at| screen.node(at).unwrap().style.family);
        assert_eq!(families, [Family::Mono, Family::Serif, Family::Sans, Family::Sans]);
        assert!(screen.warnings.is_empty(), "{:?}", screen.warnings);
        // A family Inuit does not know is named in a warning.
        let ir = r#"{"version":7,"root":[{"kind":"text","content":"x","style":{"fontFamily":"cursive"}}]}"#;
        let screen = read(ir, "{}", 1.0);
        assert_eq!(screen.warnings.len(), 1, "{:?}", screen.warnings);
        assert!(screen.warnings[0].text.contains("fontFamily"), "{}", screen.warnings[0].text);
    }

    #[test]
    fn a_json_reader_that_ran_out_of_room_is_not_reported_as_invalid_json() {
        use crate::json::JsonError;
        use crate::scratch::Full;
        let full = ReadError::Json(JsonError::Full(Full { needed: 4_194_368 }));
        assert_eq!(
            full.to_string(),
            "the arena is full: it needed at least 4194368 bytes"
        );
        let deep = ReadError::Json(JsonError::TooDeep);
        assert_eq!(deep.to_string(), "the document is not valid JSON: TooDeep");
    }
}
