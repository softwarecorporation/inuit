//! The plain description of a screen.
//!
//! A screen is a flat list of [`Node`]s in the order a person reads the tree:
//! the root first, then each node's children. Nothing in a node points into
//! memory that the node owns: a node finds its children by their position in
//! the list, and its text is a slice of the arena the screen was read into.
//!
//! All lengths are device pixels. A length in View IR is in points and the
//! reader multiplies it by the scale the caller gives.

use crate::color::Color;
use crate::json::{Json, JsonError};
use crate::scratch::Full;
use crate::theme;

/// The position of the root node in every screen.
pub const ROOT: u32 = 0;

/// The one version of View IR this reader accepts.
pub const VIEW_IR_VERSION: u32 = 7;

/// The largest scale, in device pixels per point, that is accepted.
pub const MAX_SCALE: f32 = 8.0;

/// Maximum number of faces across all objects in one mesh.
pub const MAX_TRIANGLES: usize = 64;

/// What a node is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Children laid out along one axis with a gap between them.
    Stack,
    /// One block of text.
    Text,
    /// A control that reports an event when it is pressed.
    Button,
    /// Empty space that grows along the main axis of its parent.
    Spacer,
    /// A line one pixel thick.
    Divider,
    /// A box that shows part of content that is taller or wider.
    Scroll,
    /// A column of rows.
    List,
    /// One row of a list.
    ListItem,
    /// A field the reader can type into. It is drawn with its text or with its
    /// placeholder, and with its caret and selection when it has the focus.
    Input,
    /// A picture, drawn in its box.
    Image,
}

/// What a node means to a person who cannot see the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Screen,
    Group,
    Text,
    Button,
    List,
    ListItem,
    Input,
    Image,
}

/// The direction a stack lays its children in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Axis {
    #[default]
    Column,
    Row,
}

/// Where a child sits across the main axis, and where text sits in its box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
    /// The child takes all the room there is across the main axis.
    Stretch,
}

/// How the room left over along the main axis is shared out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
    /// Equal gaps between the children and none at the ends.
    Between,
}

/// The family of font a text is drawn with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Family {
    /// The sans font of the host.
    #[default]
    Sans,
    /// A serif font. A host that brings none draws the text with its sans font.
    Serif,
    /// The monospace font of the host. A host that brings none draws the text
    /// with its sans font.
    Mono,
}

/// OpenType design coordinates in signed 16.16 units. An absent coordinate
/// leaves the choice to the font.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FontAxes {
    /// `wdth`, as a percentage of normal width.
    pub width: Option<i32>,
    /// `slnt`, in degrees.
    pub slant: Option<i32>,
    /// `opsz`, in points, independent of the display scale.
    pub optical_size: Option<i32>,
    /// `ital`, zero for upright and 1.0 for italic.
    pub italic: Option<i32>,
}

/// The same anchor may cover several styles or lines of a paragraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link<'a> {
    pub key: &'a str,
    pub path: &'a str,
    pub event: &'a str,
    /// Spoken name when the anchor overrides its visible text.
    pub label: Option<&'a str>,
}

/// The resolved style of a run, starting at the previous run's end or zero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inline<'a> {
    /// Exclusive UTF-8 byte offset in the node's resolved text.
    pub end: usize,
    pub family: Family,
    pub font_weight: u16,
    pub font_size: f32,
    pub axes: FontAxes,
    /// Extra space between letters in device pixels, possibly negative.
    pub letter_spacing: f32,
    pub color: Color,
    pub link: Option<&'a Link<'a>>,
    pub focused: bool,
}

/// How a picture is placed in its box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    /// The picture is stretched to the box.
    #[default]
    Fill,
    /// The picture is enlarged until the box is covered and the rest is cut off.
    Cover,
    /// The picture is shrunk until it fits inside the box, and the rest of the
    /// box is left as it is.
    Contain,
}

/// A picture that comes with the context, pixel by pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Image<'a> {
    /// The binding that named it.
    pub name: &'a str,
    pub width: u32,
    pub height: u32,
    /// Red, green, blue and alpha for each pixel, a row at a time.
    pub pixels: &'a [u8],
}

/// Layout may revisit a picture before advancing. Only the same borrowed
/// slice identifies a binding: a filename can have identical text.
#[doc(hidden)]
#[inline]
pub fn inline_picture(held: &[Image<'_>], next: &mut usize, name: &str) -> Option<(u32, u32, u32)> {
    let matches = |image: &Image<'_>| core::ptr::eq(image.name, name);
    let position = if *next != 0 && held.get(*next - 1).is_some_and(matches) {
        *next - 1
    } else if held.get(*next).is_some_and(matches) {
        *next
    } else {
        held.iter().position(matches)?
    };
    let image = held.get(position)?;
    *next = position + 1;
    Some((position as u32, image.width, image.height))
}

#[test]
fn inline_picture_checks_slice_identity_and_hint_bounds() {
    let name = String::from("row.photo");
    let file = name.clone();
    let picture = Image { name: &name, width: 1, height: 2, pixels: &[0; 8] };
    let images = [Image { name: &name[..3], ..picture }, picture, picture];
    for (mut next, index) in [(0, 1), (1, 1), (2, 1), (3, 2), (4, 1), (usize::MAX, 1)] {
        let original = next;
        assert_eq!(inline_picture(&[], &mut next, &name), None);
        assert_eq!(inline_picture(&images, &mut next, &file), None);
        assert_eq!(next, original);
        assert_eq!(inline_picture(&images, &mut next, &name), Some((index, 1, 2)));
        assert_eq!(next, index as usize + 1);
        assert_eq!(inline_picture(&images, &mut next, &name[..3]), Some((0, 1, 2)));
        assert_eq!(next, 1);
    }
}

/// A size along one axis.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Size {
    /// As large as the content makes the node.
    #[default]
    Auto,
    /// A fixed number of device pixels.
    Points(f32),
    /// All the room the parent has.
    Fill,
    /// As large as the content makes the node. View IR writes this when a
    /// template asks for the content's own size.
    Fit,
}

/// Space around the four edges of a box.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Edges {
    /// No space on any edge.
    pub const ZERO: Self = Self { top: 0.0, right: 0.0, bottom: 0.0, left: 0.0 };

    /// The same space on every edge.
    pub const fn all(value: f32) -> Self {
        Self { top: value, right: value, bottom: value, left: value }
    }

    /// The room the left and right edges take.
    pub fn horizontal(self) -> f32 {
        self.left + self.right
    }

    /// The room the top and bottom edges take.
    pub fn vertical(self) -> f32 {
        self.top + self.bottom
    }
}

/// A two-stop background. [0, 0] denotes a radial fill; other pairs name a direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gradient {
    pub direction: [i8; 2],
    pub from: Color,
    pub to: Color,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub offset: [f32; 2],
    pub blur: f32,
    pub color: Color,
}

/// Everything about a node that affects where it is or how it looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub padding: Edges,
    pub margin: Edges,
    pub width: Size,
    pub height: Size,
    pub min_width: f32,
    pub min_height: f32,
    pub max_width: f32,
    pub max_height: f32,
    pub font_size: f32,
    pub font_weight: u16,
    pub axes: FontAxes,
    /// Extra space between letters in device pixels, possibly negative.
    pub letter_spacing: f32,
    /// The family of font the text is drawn with.
    pub family: Family,
    /// How a picture is placed in its box.
    pub fit: Fit,
    /// True when a row that has no room continues on a second line.
    pub wrap: bool,
    /// Children share the padded origin and paint in sibling order.
    pub overlay: bool,
    /// Resolved line height in device pixels, or the font's own height.
    pub line_height: Option<f32>,
    /// Maximum visible lines, or zero for unlimited text.
    pub line_clamp: u32,
    pub text_align: Align,
    pub color: Color,
    pub background: Option<Color>,
    pub gradient: Option<Gradient>,
    pub shadow: Option<Shadow>,
    pub opacity: f32,
    /// Radius of each of the three group filters, in device pixels.
    pub blur: u8,
    /// Clockwise degrees, applied after scaling.
    pub rotate: f32,
    /// Horizontal and vertical factors in the box's own axes.
    pub scale: [f32; 2],
    /// Pivot as fractions of the border box from its top left.
    pub origin: [f32; 2],
    /// Uniform View IR radius, also used by the single-radius image record.
    pub corner_radius: f32,
    /// Rectangle overrides in clockwise order from the top left.
    pub corners: Option<[f32; 4]>,
    /// The width of the border on every side that names none of its own, in
    /// device pixels.
    pub border_width: f32,
    /// The width of the border on one side alone, at the top, the right, the
    /// bottom and the left, in device pixels, as `border-b` names it.
    pub border_sides: Option<[f32; 4]>,
    pub border_dashed: bool,
    pub border_color: Color,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    /// A 0% basis resolves to zero only on a definite main axis.
    pub flex_basis_zero: bool,
    /// Explicit minima, including zero, replace automatic flex floors.
    pub explicit_min_width: bool,
    pub explicit_min_height: bool,
    pub align_self: Option<Align>,
    /// True when the node's children are cut off at its edge.
    pub clip: bool,
    pub hidden: bool,
}

impl Style {
    pub fn transformed(&self) -> bool {
        self.scale != [1.; 2] || (self.rotate != 0. && self.rotate % 360. != 0.)
    }

    pub fn isolated(&self) -> bool {
        self.opacity < 1. || self.blur != 0 || self.transformed()
    }

    /// The style of a text that names no style, at a scale.
    pub fn plain_text(scale: f32) -> Self {
        Self {
            padding: Edges::ZERO,
            margin: Edges::ZERO,
            width: Size::Auto,
            height: Size::Auto,
            min_width: 0.0,
            min_height: 0.0,
            max_width: f32::INFINITY,
            max_height: f32::INFINITY,
            font_size: theme::FONT_SIZE * scale,
            font_weight: 400,
            axes: FontAxes::default(),
            letter_spacing: 0.0,
            family: Family::Sans,
            line_height: None,
            line_clamp: 0,
            fit: Fit::Fill,
            wrap: false,
            overlay: false,
            text_align: Align::Start,
            color: theme::TEXT,
            background: None,
            gradient: None,
            shadow: None,
            opacity: 1.,
            blur: 0,
            rotate: 0.,
            scale: [1.; 2],
            origin: [0.5; 2],
            corner_radius: 0.0,
            corners: None,
            border_width: 0.0,
            border_sides: None,
            border_dashed: false,
            border_color: 0,
            flex_grow: 0.0,
            flex_shrink: 0.0,
            flex_basis_zero: false,
            explicit_min_width: false,
            explicit_min_height: false,
            align_self: None,
            clip: false,
            hidden: false,
        }
    }

    /// The width of the border on the top, the right, the bottom and the left
    /// edge, in device pixels.
    pub fn borders(&self) -> [f32; 4] {
        self.border_sides.unwrap_or([self.border_width; 4])
    }
}

/// Where the caret of an input is and what it selects.
///
/// Each position is a byte offset in the text of the input that starts a
/// character, or the end of the text. The selection runs from the anchor to the
/// caret, in either direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    /// The caret: where the next character goes.
    pub caret: usize,
    /// The end of the selection that stays put while the caret moves. It equals
    /// `caret` when nothing is selected.
    pub anchor: usize,
}

impl Selection {
    /// A caret at `at`, with nothing selected.
    pub const fn at(at: usize) -> Self {
        Self { caret: at, anchor: at }
    }

    /// The selection, from its first byte to the byte after its last.
    pub fn range(self) -> core::ops::Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    /// True when nothing is selected.
    pub fn is_empty(self) -> bool {
        self.caret == self.anchor
    }
}

/// The caret of an input that has the focus, and what is selected in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caret {
    /// Where the caret is and what it selects.
    pub selection: Selection,
    /// The text an input method is composing, as the first byte of it and the
    /// byte after the last one. It is `None` when nothing is being composed.
    pub marked: Option<(usize, usize)>,
}

/// Authored semantics are independent of the kind used for layout and input.
/// Relationship IDs refer to the grouped screen, with zero for no target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Semantics<'a> {
    pub(crate) explicit_name: bool,
    /// A built-in progress control owns its caption even when its spoken name differs.
    pub(crate) progress: bool,
    pub role: &'a str,
    /// The tab's resolved platform icon name, independent of its visible label.
    pub icon: &'a str,
    pub form_name: &'a str,
    pub input_type: &'a str,
    /// Resolved field events, in input then change order. Neither is a press.
    pub edit_events: [&'a str; 2],
    pub value: &'a str,
    pub min: &'a str,
    pub max: &'a str,
    pub step: &'a str,
    pub required: bool,
    pub invalid: bool,
    pub html_for: &'a str,
    pub label_for: u32,
    pub labelled_by: u32,
}

/// The list addresses enclosing a reader control, innermost first. The
/// template location distinguishes controls even when they share an id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row<'a> {
    pub index: usize,
    pub template: &'a [u32],
    pub items: &'a [(&'a str, usize)],
}

/// One node of a screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node<'a> {
    pub kind: Kind,
    pub role: Role,
    pub semantics: Option<&'a Semantics<'a>>,
    pub axis: Axis,
    pub spacing: f32,
    pub align: Align,
    pub justify: Justify,
    pub style: Style,
    /// The original `style.classes` array from View IR, before host overrides.
    pub classes: &'a [Json<'a>],
    /// The control displays its value but cannot receive input.
    pub disabled: bool,
    /// Explicit control label or input placeholder. An unnamed label group
    /// inherits its only child's trimmed name if that child is a text node.
    /// The host joins descendant text for an unnamed button without storing
    /// a second copy in the arena.
    pub name: &'a str,
    pub focused: bool,
    /// Only keyboard navigation draws an outline, not a field click.
    pub focus_ring: bool,
    pub pressed: bool,
    /// Requested main-axis offset in device pixels, before layout clamps it.
    pub scroll: f32,
    /// The text of a text node or of an input, in the order a person reads it.
    pub text: &'a str,
    /// Runs covering `text` in order. Empty for plain text.
    pub inline: &'a [Inline<'a>],
    /// True when the text is an input's placeholder, which is drawn fainter.
    pub muted: bool,
    /// A textarea wraps and accepts hard line breaks.
    pub multiline: bool,
    /// The colour a template gives the placeholder of an input, as
    /// `placeholder:text-[#a6adc8]` does. `None` draws it in the colour of the
    /// text at half its strength.
    pub placeholder_color: Option<Color>,
    /// Where a picture comes from: a file, or the binding that named it.
    pub src: &'a str,
    /// The binding an input is bound to, such as `query`. It is empty for a
    /// node that is not bound.
    pub bind: &'a str,
    /// What the node reports when it is pressed, such as `choose:1`. It is
    /// empty for a node that reports nothing.
    pub event: &'a str,
    /// The name of the node, which a script uses to find it.
    pub key: &'a str,
    /// The key of this node and of every node above it, joined with `/`.
    pub path: &'a str,
    /// The caret supplied by the context for a focused input or inline text.
    pub caret: Option<Caret>,
    /// The position of the parent in the screen. The root is its own parent.
    pub parent: u32,
    /// The position of the first child, when the node has children.
    pub first_child: u32,
    pub child_count: u32,
}

fn mesh_values<const N: usize>(suffix: &str) -> Option<[f32; N]> {
    let mut fields = suffix.strip_suffix(']')?.split(',');
    let mut values = [0.; N];
    for value in &mut values {
        *value = fields.next()?.parse::<f32>().ok()?;
        if !(-4096.0..=4096.0).contains(value) {
            return None;
        }
    }
    fields.next().is_none().then_some(values)
}

impl Node<'_> {
    /// Only the exact opt-in class changes a stack into a mesh viewport.
    pub fn is_mesh(&self) -> bool {
        self.child_count != 0 && self.kind == Kind::Stack && self.classes.iter().any(|c| c.str() == Some("mesh-3d"))
    }

    /// Lowering requires triangles on every mesh child and nowhere else.
    pub fn is_mesh_object(&self) -> bool {
        self.triangle_classes().next().is_some()
    }

    /// Perspective focal factor, near plane and far plane of a mesh box.
    pub fn mesh_camera(&self) -> Option<[f32; 3]> {
        if self.child_count == 0 || self.kind != Kind::Stack { return None; }
        self.checked_camera().ok().flatten()
    }

    pub(crate) fn checked_camera(&self) -> Result<Option<[f32; 3]>, &'static str> {
        let mut mesh = false;
        let mut camera = None;
        for class in self.classes.iter().filter_map(|c| c.str()) {
            if class == "mesh-3d" {
                if mesh { return Err("mesh-3d"); }
                mesh = true;
            } else if let Some(suffix) = class.strip_prefix("camera-[") {
                let [focal, near, far] = mesh_values::<3>(suffix).ok_or("camera")?;
                if camera.is_some() || focal <= 0. || near <= 0. || near >= far {
                    return Err("camera");
                }
                camera = Some([focal, near, far]);
            }
        }
        if !mesh && camera.is_some() {
            return Err("camera");
        }
        Ok(mesh.then_some(camera.unwrap_or([1., 1., 16.])))
    }

    /// Object faces in class order, each as three consecutive xyz triples.
    pub fn triangles(&self) -> impl Iterator<Item = [f32; 9]> {
        self.triangle_classes().filter_map(mesh_values)
    }

    pub(crate) fn triangle_classes(&self) -> impl Iterator<Item = &str> {
        self.classes.iter().filter_map(|c| c.str()?.strip_prefix("triangle-["))
    }

    /// The reader validates the geometry once. Counting needs no float parsing.
    pub fn triangle_count(&self) -> usize {
        self.triangle_classes().count()
    }

    /// The positions of this node's children in the screen.
    pub fn children(&self) -> core::ops::Range<u32> {
        self.first_child..self.first_child + self.child_count
    }

    /// True when the node reports an event when it is pressed.
    pub fn is_pressable(&self) -> bool {
        !self.event.is_empty()
    }
}

/// Something in the screen that was read but is not drawn as written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Warning<'a> {
    /// The position of the node in the screen.
    pub node: u32,
    /// What was not drawn, in one sentence.
    pub text: &'a str,
}

/// A screen that has been read.
#[derive(Debug, PartialEq)]
pub struct Screen<'a> {
    pub nodes: &'a [Node<'a>],
    /// The pictures the context holds, pixel by pixel.
    pub images: &'a [Image<'a>],
    /// Filled image paths in quarter device pixels, sorted by node index.
    pub paths: &'a [(u32, &'a [inuit_inaug::PathCommand])],
    pub warnings: &'a [Warning<'a>],
    /// Device pixels per point.
    pub scale: f32,
}

impl<'a> Screen<'a> {
    /// The node at a position.
    pub fn node(&self, index: u32) -> Option<&Node<'a>> {
        self.nodes.get(index as usize)
    }

    /// A control owns its direct label. Inline links and nested titles and
    /// controls need their own accessibility records.
    pub fn is_control_label(&self, node: &Node<'_>) -> bool {
        matches!(node.role, Role::Text | Role::Image)
            && self.node(node.parent).is_some_and(|parent| {
                matches!(parent.role, Role::Button | Role::Input)
                    || (node.role == Role::Text && parent.semantics.is_some_and(|s| s.progress))
            })
            && !node.inline.iter().any(|run| run.link.is_some())
    }

    /// The first node whose key is `key`.
    pub fn find(&self, key: &str) -> Option<u32> {
        self.nodes
            .iter()
            .position(|node| node.key == key)
            .map(|index| index as u32)
    }

    /// The first pressable node at or above `index`, unless a parent disables it.
    pub fn pressable(&self, index: u32) -> Option<u32> {
        let mut at = index;
        let mut target = None;
        loop {
            let node = self.node(at)?;
            if node.disabled {
                return None;
            }
            if target.is_none() && node.is_pressable() {
                target = Some(at);
            }
            if at == ROOT {
                return target;
            }
            at = node.parent;
        }
    }
}

/// Why a screen could not be read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ReadError {
    Json(JsonError),
    /// The document has no `version`.
    NoVersion,
    /// The document is written for another version of View IR.
    OtherVersion(f64),
    /// The document has no `root` list.
    NoRoot,
    /// The data of the screen is not one JSON object.
    NotAnObject,
    /// The scale is not a number above zero and up to [`MAX_SCALE`].
    BadScale(f32),
    /// A node has no `kind`.
    NoKind { at: u32 },
    /// A node is of a kind Inuit does not draw.
    UnknownKind { at: u32, name: [u8; 24], len: u8 },
    /// A field that a node needs is missing, or holds a value Inuit does not
    /// read, such as a stack with no axis.
    BadField { at: u32, field: &'static str },
    /// A binding or an event uses an expression that is not a plain name, or
    /// names a value the context does not hold.
    UnsupportedExpression { at: u32, text: [u8; 48], len: u8 },
    /// The arena ran out of room.
    Scratch(Full),
}

impl From<Full> for ReadError {
    fn from(value: Full) -> Self {
        Self::Scratch(value)
    }
}

impl From<JsonError> for ReadError {
    fn from(value: JsonError) -> Self {
        Self::Json(value)
    }
}

impl ReadError {
    fn named(&self) -> Option<(&[u8], u8)> {
        match self {
            Self::UnknownKind { name, len, .. } => Some((name, *len)),
            Self::UnsupportedExpression { text, len, .. } => Some((text, *len)),
            _ => None,
        }
    }
}

impl core::fmt::Display for ReadError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match *self {
            Self::Json(JsonError::Full(full)) => write!(
                f,
                "the arena is full: it needed at least {} bytes",
                full.needed
            ),
            Self::Json(error) => write!(f, "the document is not valid JSON: {error:?}"),
            Self::NoVersion => write!(f, "the View IR has no version"),
            Self::OtherVersion(version) => {
                write!(f, "the View IR is version {version}, and Inuit reads version {VIEW_IR_VERSION}")
            }
            Self::NoRoot => write!(f, "the View IR has no root list"),
            Self::NotAnObject => write!(f, "the data of the screen is not one JSON object"),
            Self::BadScale(scale) => write!(f, "scale {scale} is not above zero and up to {MAX_SCALE}"),
            Self::NoKind { at } => write!(f, "node {at} has no kind"),
            Self::UnknownKind { at, .. } => {
                let (bytes, len) = self.named().unwrap_or((&[], 0));
                write!(
                    f,
                    "node {at} has a kind Inuit does not draw: `{}`",
                    shown(&bytes[..len as usize])
                )
            }
            Self::BadField { at, field } => write!(f, "node {at} has no readable `{field}`"),
            Self::UnsupportedExpression { at, .. } => {
                let (bytes, len) = self.named().unwrap_or((&[], 0));
                write!(
                    f,
                    "node {at} binds with an expression Inuit does not read: `{}`",
                    shown(&bytes[..len as usize])
                )
            }
            Self::Scratch(full) => write!(f, "the arena is full: it needed at least {} bytes", full.needed),
        }
    }
}

/// The text of an error's name.
fn shown(bytes: &[u8]) -> &str {
    core::str::from_utf8(bytes).unwrap_or("?")
}

/// Writes a name into the fixed buffer of an error.
fn fit<const N: usize>(text: &str) -> ([u8; N], u8) {
    let mut bytes = [0u8; N];
    // Cut at the end of a character so the name stays UTF-8.
    let mut len = text.len().min(N);
    while len > 0 && !text.is_char_boundary(len) {
        len -= 1;
    }
    bytes[..len].copy_from_slice(&text.as_bytes()[..len]);
    (bytes, len as u8)
}

/// The error for a node of a kind Inuit does not draw.
pub fn unknown_kind(at: u32, name: &str) -> ReadError {
    let (name, len) = fit::<24>(name);
    ReadError::UnknownKind { at, name, len }
}

/// The error for an expression that is not a plain name.
pub fn unsupported_expression(at: u32, text: &str) -> ReadError {
    let (text, len) = fit::<48>(text.trim());
    ReadError::UnsupportedExpression { at, text, len }
}
