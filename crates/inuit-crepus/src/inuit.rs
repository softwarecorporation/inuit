//! Inuit's own lowering of the Crepus format.
//!
//! Crepuscularity's View IR is written for SwiftUI and Compose shells, and it
//! leaves out things a screen of Inuit's own must keep. A button with elements
//! inside it becomes a label and nothing else, and the inset of a list is not
//! written at all. This module lowers a template into the shape of View IR
//! version 7 with those parts kept, for Inuit alone.
//!
//! Crepuscularity still does the work that needs its knowledge of the format.
//! Its parser reads the template and its lowering resolves the classes. Inuit
//! adds numeric font coordinates that native View IR omits, maps tags onto
//! node kinds and fills in what a plain `button`, `list` or `section` means.
//!
//! A template is made of parts: an `include` names a component in another
//! file, and a tag that is not one of the tags of the format names one in a
//! file of the same name beside the template. The attributes of the include
//! or of the tag are the props of the component: a literal becomes the text
//! it fills, and a path is read where the include stands, which is inside its
//! loop when it is in one.
//!
//! Nothing here evaluates a binding. A text, an event or a condition keeps its
//! expression, and the core resolves it with a context.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crepuscularity_core::ast::{Binding, BindingOrigin, Element, Node, TextPart};
use crepuscularity_core::context::{TemplateContext, TemplateValue};
use crepuscularity_core::eval::{eval_expr, eval_literal, validate_expr};
use crepuscularity_native::{render_nodes_to_ir, to_json, IR_VERSION};
use serde_json::{json, Value};

use crate::LowerError;

mod web;

/// The tags whose content is text.
pub(crate) const TEXT_TAGS: &[&str] = &[
    "span", "text", "p", "label", "caption", "h1", "h2", "h3", "h4", "h5", "h6", "strong", "b",
    "em", "i", "u", "s", "small", "mark", "code", "q", "abbr", "cite", "sub", "sup", "kbd", "a",
];

/// The gap between the parts of a section, in points.
const SECTION_SPACING: f32 = 8.0;

/// The space around the content of an inset list, in points.
const LIST_INSET: f32 = 20.0;

/// The colour of a section's header.
const HEADER_COLOR: &str = "#71717a";

/// The most files one template may open through its includes and the tags of
/// its own, counted from the template itself. A circle is refused before this
/// is reached.
const MAX_INCLUDE_DEPTH: usize = 64;

/// Lowers an `.inui` file to the tree Inuit draws.
///
/// An `image` or `img` accepts one source, `src` or `href`. Use
/// `image href="photo.png"` for a literal or `image href={photo}` for a
/// binding. Markup uses the same attributes, as in `<image href={photo} />`.
///
/// Inuit extends View IR version 7 with button children, disabled controls
/// and text parts that are literal text or a binding. A construct it cannot lower is refused by
/// name.
///
/// An `include` and a tag that is not one of the tags of the format name a
/// component in a file beside the file being lowered, so lowering one needs
/// that file: [`lower_for_inuit_at`]. Lowered from a bare source, an include
/// is refused by name.
pub fn lower_for_inuit(source: &str) -> Result<String, LowerError> {
    let nodes = crepuscularity_core::parser::parse_template(source).map_err(|error| LowerError::Template(error.to_string()))?;
    lower_live(source, &nodes, None)
}

/// Lowers the `.inui` file at `path`, finding the files of its includes and
/// of its components beside it: an include inside an included file is found
/// beside that file.
pub fn lower_for_inuit_at(path: &Path) -> Result<String, LowerError> {
    lower_file(path, None)
}

/// Lower a file for the supplied frame. Display templates with declarations
/// need a new snapshot each time their data changes. Other files stay live.
pub fn lower_for_frame_at(path: &Path, data: &Value) -> Result<String, LowerError> {
    lower_file(path, Some(data))
}

fn lower_file(path: &Path, data: Option<&Value>) -> Result<String, LowerError> {
    let source = std::fs::read_to_string(path)
        .map_err(|error| LowerError::Template(format!("{}: {error}", path.display())))?;
    let mut dir = path.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    if dir.as_os_str().is_empty() {
        dir = PathBuf::from(".");
    }
    let file = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let nodes = crepuscularity_core::parser::parse_template(&source).map_err(|error| LowerError::Template(error.to_string()))?;
    if let Some(data) = data && has_declaration(&nodes) {
        let scope = crate::template_context(data)?;
        return lower_nodes(&crate::snapshot::resolve(&nodes, &scope)?, None);
    }
    lower_live(&source, &nodes, Some((dir, file)))
}

fn lower_live(source: &str, nodes: &[Node], file: Option<(PathBuf, PathBuf)>) -> Result<String, LowerError> {
    // A component library is not one sibling list. Never let a default in
    // one definition capture the name in another definition. Quoted lines
    // starting with `---` are part of a text node, not section elements.
    if source.contains("---") && has_declaration(nodes)
        && !crepuscularity_core::parser::is_markup_mode(source, None)
        && contains_node(nodes, |node| matches!(node, Node::Element(el) if el.tag == "---"))
    {
        return Err(LowerError::Unsupported("declaration in a component library".into()));
    }
    lower_nodes(nodes, file)
}

fn has_declaration(nodes: &[Node]) -> bool {
    contains_node(nodes, |node| matches!(node, Node::LetDecl(_)))
}

fn contains_node(nodes: &[Node], test: fn(&Node) -> bool) -> bool {
    let children = |nodes: &[Node]| contains_node(nodes, test);
    nodes.iter().any(|node| test(node) || match node {
        Node::Element(element) => children(&element.children),
        Node::For(block) => children(&block.body),
        Node::If(block) => children(&block.then_children)
            || block.else_children.as_deref().is_some_and(children),
        Node::Match(block) => block.arms.iter().any(|arm| children(&arm.body)),
        Node::Include(include) => children(&include.slot),
        Node::LetDecl(_) | Node::Text(_) | Node::RawText(_) | Node::RawHtml(_) | Node::Embed(_) => false,
    })
}

pub(crate) fn lower_nodes(nodes: &[Node], file: Option<(PathBuf, PathBuf)>) -> Result<String, LowerError> {
    let mut lower = match file {
        Some((dir, file)) => Lower { oracle: HashMap::new(), dir: Some(dir), open: vec![(file, None)], slot: None, has_match: false },
        None => Lower { oracle: HashMap::new(), dir: None, open: Vec::new(), slot: None, has_match: false },
    };
    let root = lower.nodes(nodes)?;
    if (lower.has_match || has_declaration(nodes)) && !root.iter().all(|node| fits_guest(node, 2)) {
        let construct = if lower.has_match { "match" } else { "declaration" };
        return Err(LowerError::Unsupported(format!("{construct} exceeds View IR depth 48")));
    }
    Ok(json!({ "version": IR_VERSION, "producer": "inuit-crepus", "root": root }).to_string())
}

// Count the document and root array too, as inuit-core's JSON reader does.
fn fits_guest(value: &Value, depth: u8) -> bool {
    depth < 48 && match value {
        Value::Array(items) => items.iter().all(|item| fits_guest(item, depth + 1)),
        Value::Object(fields) => fields.values().all(|item| fits_guest(item, depth + 1)),
        _ => true,
    }
}

struct Lower {
    has_match: bool,
    /// What Crepuscularity says about a tag with a set of classes, by key.
    oracle: HashMap<String, Value>,
    /// The folder of the file whose nodes are being lowered, when the lower
    /// was given a file. An include and the file of a tag of its own are
    /// found beside it.
    dir: Option<PathBuf>,
    /// Different sections of one library can include one another.
    open: Vec<(PathBuf, Option<String>)>,
    slot: Option<Slot>,
}

struct Slot {
    children: Vec<Value>,
    used: bool,
}

fn live_path(path: &str, declaration: bool) -> bool {
    path.split('.').enumerate().all(|(index, part)| {
        part.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && eval_literal(part).is_none()
            && (index == 0 || (declaration && matches!(part, "upper" | "trim" | "len" | "length"))
                || !matches!(part, "upper" | "lower" | "trim" | "len" | "length"
                | "is_empty" | "empty" | "abs" | "floor" | "ceil" | "round"))
    })
}

impl Lower {
    /// The tree nodes for a list of template nodes.
    fn nodes(&mut self, nodes: &[Node]) -> Result<Vec<Value>, LowerError> {
        let mut out = Vec::new();
        // A declaration encloses only its following siblings. Build from the
        // inside out without recursing once per declaration in the source.
        let mut scopes = Vec::new();
        for node in nodes {
            let Node::LetDecl(decl) = node else {
                out.extend(self.node(node)?);
                continue;
            };
            if scopes.len() == 22 {
                return Err(LowerError::Unsupported("declaration exceeds View IR depth 48".into()));
            }
            let expr = decl.expr.trim();
            validate_expr(expr).map_err(|error| LowerError::Template(error.to_string()))?;
            if decl.name.contains('.') || !live_path(&decl.name, false) {
                return Err(LowerError::Unsupported(format!("declaration name {}", decl.name)));
            }
            let mut local = json!({"kind":"let", "name":decl.name, "default":decl.is_default});
            match eval_literal(expr) {
                Some(TemplateValue::Str(s)) => local["literal"] = Value::String(s),
                Some(TemplateValue::Bool(b)) => local["literal"] = Value::Bool(b),
                Some(TemplateValue::Null) => local["literal"] = Value::Null,
                None if live_path(expr, true) => local["bind"] = json!(expr),
                _ => {
                    let kind = if decl.is_default { "default" } else { "let" };
                    return Err(LowerError::Unsupported(format!("{kind} {} = {expr}", decl.name)));
                }
            }
            scopes.push((std::mem::take(&mut out), local));
        }
        while let Some((mut before, mut local)) = scopes.pop() {
            local["children"] = Value::Array(out);
            before.push(local);
            out = before;
        }
        Ok(out)
    }

    /// The tree nodes for one template node.
    fn node(&mut self, node: &Node) -> Result<Vec<Value>, LowerError> {
        match node {
            Node::Text(parts) => Ok(vec![text_node(parts, &self.ask("span", ""))]),
            Node::Element(element) => {
                let mut nodes = self.element(element)?;
                for node in &mut nodes {
                    accessibility(element, node);
                    if element.classes.iter().any(|c| adaptive_class(c).is_some()) {
                        self.adaptive(element, node)?;
                    }
                }
                Ok(nodes)
            }
            Node::If(block) => {
                let mut value = json!({
                    "kind": "if",
                    "condition": block.condition,
                    "thenChildren": self.nodes(&block.then_children)?,
                });
                if let Some(otherwise) = &block.else_children {
                    value["elseChildren"] = json!(self.nodes(otherwise)?);
                }
                Ok(vec![value])
            }
            Node::For(block) => Ok(vec![json!({
                "kind": "forEach",
                "bind": block.iterator,
                "itemName": block.pattern.trim(),
                "itemBody": self.nodes(&block.body)?,
            })]),
            Node::Match(block) => {
                self.has_match = true;
                let subject = block.expr.trim();
                // Only paths through object fields. Crepus also interprets
                // some property names as operations on strings and numbers.
                if !live_path(subject, false) {
                    return Err(LowerError::Unsupported(format!("match subject {subject}")));
                }
                // Every literal adds an if object and a child array. Stop before
                // building an unbounded chain, even with empty arm bodies.
                let mut tests = Vec::new();
                let mut children = Vec::new();
                for arm in &block.arms {
                    let pattern = arm.pattern.trim();
                    if pattern == "_" {
                        children = self.nodes(&arm.body)?;
                        break;
                    }
                    if tests.len() == 21 {
                        return Err(LowerError::Unsupported("match exceeds View IR depth 48".into()));
                    }
                    let text = match pattern.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
                        Some(s) => crepuscularity_core::parser::unescape_crepus_text_literal(s),
                        None => pattern.to_owned(),
                    };
                    // Crepus stringifies scopes and lists, whereas live
                    // equality never compares a collection equal to text.
                    let list = text.strip_prefix('[').and_then(|s| s.strip_suffix(" items]"));
                    if text.is_empty() || list.is_some_and(|n| n.parse::<usize>().is_ok())
                        || text.chars().any(|c| c < ' ' && !matches!(c, '\n' | '\t')) {
                        return Err(LowerError::Unsupported(format!("match pattern {pattern}")));
                    }
                    tests.push((format!("{subject} == {}", Value::String(text)), self.nodes(&arm.body)?));
                }
                for (condition, body) in tests.into_iter().rev() {
                    let mut branch = json!({"kind":"if", "condition":condition});
                    branch["thenChildren"] = Value::Array(body);
                    branch["elseChildren"] = Value::Array(children);
                    children = vec![branch];
                }
                // Even a miss occupies one column in Crepus.
                let mut column = json!({"kind":"stack", "axis":"column", "alignItems":"stretch"});
                column["children"] = Value::Array(children);
                Ok(vec![column])
            }
            Node::LetDecl(_) => unreachable!("declarations enclose their following siblings"),
            Node::Include(include) => self.component(&include.path, &include.props, &include.slot),
            Node::Embed(embed) => {
                let surface = embed.adapter.as_deref().unwrap_or("embedded island");
                Err(LowerError::Unsupported(format!("embed {} needs a {surface} host surface", embed.src)))
            }
            Node::RawText(expr) => Ok(vec![text_node(&[TextPart::Expr(expr.clone())], &Value::Null)]),
            Node::RawHtml(_) => Err(LowerError::Unsupported("raw HTML".into())),
        }
    }

    // Lower only this element's presentation at the widths where it changes.
    // Never copy a subtree into a variant, including inside loops and includes.
    fn adaptive(&mut self, element: &Element, node: &mut Value) -> Result<(), LowerError> {
        let mut rules: Vec<_> = style_classes(element).filter_map(adaptive_class).collect();
        rules.sort_by_key(|&(tier, dark, _)| (dark.is_some(), tier));
        // A text tag can be a stack because of its raw child. The presentation
        // has no children from which to recover that distinction.
        let tag = if node["kind"] == "stack" && TEXT_TAGS.contains(&element.tag.as_str()) {
            "div"
        } else { &element.tag };
        let mut variant = Element {
            tag: tag.into(), id: element.id.clone(), bindings: element.bindings.clone(),
            classes: element.classes.iter().filter(|c| adaptive_class(c).is_none()).cloned().collect(),
            conditional_classes: vec![], event_handlers: vec![], animations: vec![],
            children: if element.tag == "textarea" { element.children.clone() } else { vec![] },
        };
        let base = variant.classes.clone();
        let modes: &[Option<bool>] = if rules.iter().any(|r| r.1.is_some()) {
            &[Some(false), Some(true)]
        } else { &[None] };
        let mut choices = Vec::new();
        let mut child_choices = Vec::new();
        let styled_label = node["children"][0]["buttonLabel"] == true && raw_attribute(element, "label").is_some();
        let wrapped = matches!(element.tag.as_str(), "div" | "motion" | "pre") && node["kind"] == "scroll";
        for tier in 0..=5 {
            for &dark in modes {
                let matches = |mode: Option<bool>| mode.is_none() || mode == dark;
                if !rules.iter().any(|&(min, mode, _)| min == tier && matches(mode)) { continue; }
                variant.classes.clone_from(&base);
                for &(min, mode, class) in &rules {
                    if min > tier || !matches(mode) { continue; }
                    // Native takes the first gap and prefers flex-col over flex-row.
                    if wrapped && matches!(class, "flex-row" | "flex-col") {
                        variant.classes.retain(|c| !matches!(c.as_str(), "flex-row" | "flex-col"));
                    }
                    let gap = |c: &str| c.strip_prefix("gap-").is_some_and(|n| n.parse::<u32>().is_ok());
                    if wrapped && gap(class) { variant.classes.retain(|c| !gap(c)); }
                    variant.classes.push(class.to_owned());
                }
                let Some(mut choice) = self.element(&variant)?.pop() else { continue };
                // Adaptive presentation cannot insert or remove the content stack.
                if matches!(tag, "div" | "motion" | "pre") && choice["kind"] != node["kind"] {
                    let axis = if choice["axis"] == "row" { "x" } else { "y" };
                    return Err(LowerError::Unsupported(format!(
                        "adaptive overflow on {tag}: if you move scrolling to the base element, \
                         e.g. `{tag} overflow-{axis}-auto`, this changes behavior: the container clips both axes at every width"
                    )));
                }
                accessibility(element, &mut choice);
                let presentation = |mut value: Value| {
                    if let Some(fields) = value.as_object_mut() {
                        fields.retain(|k, _| matches!(k.as_str(), "style" | "axis" | "spacing" | "alignItems"
                            | "justifyContent" | "disabledStyle" | "placeholderColor"));
                    }
                    value["tier"] = json!(tier);
                    if let Some(dark) = dark { value["dark"] = json!(dark); }
                    value
                };
                if styled_label || (wrapped && choice["children"][0]["kind"] == "stack") {
                    // The variant's generated child already has just the text presentation for a label.
                    child_choices.push(presentation(choice["children"][0].take()));
                }
                choices.push(presentation(choice));
            }
        }
        if !child_choices.is_empty() {
            node["children"][0]["adaptive"] = Value::Array(child_choices);
        }
        node["adaptive"] = Value::Array(choices);
        Ok(())
    }

    /// The tree node for an element and everything inside it.
    fn element(&mut self, element: &Element) -> Result<Vec<Value>, LowerError> {
        let original = element.tag.as_str();
        if original == "slot" {
            if self.open.len() == 1 && self.is_component(original) {
                return self.component_tag(original, element);
            }
            if element.id.is_some() || !element.bindings.is_empty() || !element.classes.is_empty()
                || !element.conditional_classes.is_empty() || !element.event_handlers.is_empty()
                || !element.animations.is_empty()
            {
                return Err(LowerError::Unsupported("attributes on a slot".into()));
            }
            if let Some(slot) = &mut self.slot {
                slot.used = true;
                return Ok(slot.children.clone());
            }
            if self.open.len() > 1 {
                return self.nodes(&element.children);
            }
        }
        if self
            .dir
            .as_deref()
            .is_some_and(|dir| overrides_native(dir, original))
            && !(matches!(original, "progress" | "picker" | "tabs")
                && self.open.last().is_some_and(|(file, _)| file.ends_with(format!("{original}.crepus"))))
        {
            return self.component_tag(original, element);
        }
        if original == "motion" && (!element.animations.is_empty() || !element.bindings.is_empty()
            || !element.event_handlers.is_empty()) {
            return Err(LowerError::Unsupported("motion behavior".into()));
        }
        web::validate(element, false)?;
        // Crepus folds a single Text child into its parent, but leaves a raw
        // expression inside the container. Links keep their own inline runs.
        let raw = original != "a" && TEXT_TAGS.contains(&original)
            && matches!(element.children.as_slice(), [Node::RawText(_)]);
        let tag = if raw || matches!(original, "stack" | "motion" | "slot") || web::container(original) {
            "div"
        } else { original };
        // Native evaluates classes against an empty context. Keep size paths
        // out of that pass until the reader knows which row it is drawing.
        let mut sizes = Vec::new();
        let mut classes = String::new();
        for class in style_classes(element) {
            if let Some(size) = bound_size(class) {
                sizes.push(size);
            } else {
                if !classes.is_empty() {
                    classes.push(' ');
                }
                classes.push_str(class);
            }
        }
        let mut known = self.ask(match tag {
            "zstack" => "vstack",
            "a" | "br" => "span",
            "hr" => "div",
            _ => tag,
        }, &classes);
        if web::container(original) && original != "body" {
            known["style"]["htmlTag"] = json!(original);
        }
        for (axis, path) in sizes {
            let field = if axis == "h" { "heightBind" } else { "widthBind" };
            known["style"][field] = json!(path);
        }

        let wrapped = matches!(original, "div" | "pre" | "motion") && known["kind"] == "scroll";
        if wrapped || matches!(original, "ul" | "li") {
            // Native wraps scrolling content in a stack, but lists own their children directly.
            let parent = if wrapped { &mut known["children"][0] } else { &mut known };
            parent["children"] = Value::Array(self.nodes(&element.children)?);
            if original == "div" { self.disabled_state(element, &mut known); }
            if let Some(id) = &element.id {
                known["style"]["id"] = json!(id);
            }
            return Ok(vec![known]);
        }

        if TEXT_TAGS.contains(&tag) || tag == "br" {
            let mut node = if tag == "br" {
                text_node(&[TextPart::Literal("\n".into())], &known)
            } else if tag == "a" || element.children.iter().any(|child| matches!(child, Node::Element(_))) {
                let mut node = text_node(&[], &known);
                let mut parts = Vec::new();
                self.inline_parts(element, &json!({}), &mut parts, &mut 0)?;
                node["parts"] = Value::Array(parts);
                node
            } else {
                let mut parts = Vec::new();
                for child in &element.children {
                    match child {
                        Node::Text(text) => parts.extend(text.iter().cloned()),
                        Node::RawText(expr) => parts.push(TextPart::Expr(expr.clone())),
                        Node::RawHtml(_) => return Err(LowerError::Unsupported("raw HTML".into())),
                        _ => return Err(LowerError::Unsupported(format!("an element inside a {tag}"))),
                    }
                }
                text_node(&parts, &known)
            };
            if let Some(id) = &element.id {
                node["style"]["id"] = json!(id);
            }
            return Ok(vec![node]);
        }

        match tag {
            "button" => self.button(element, &classes, &known),
            "progress" => {
                for child in &element.children {
                    let name = match child {
                        Node::Text(_) | Node::RawText(_) => continue,
                        Node::Element(inner) => inner.tag.as_str(),
                        Node::If(_) => "if",
                        Node::For(_) => "for",
                        Node::Match(_) => "match",
                        Node::LetDecl(_) => "let",
                        Node::Include(_) => "include",
                        Node::Embed(_) => "embed",
                        Node::RawHtml(_) => "raw HTML",
                    };
                    return Err(LowerError::Unsupported(format!("{name} inside progress")));
                }
                let mut control = element.clone();
                control_properties(&mut control, &["value", "max", "label"])?;
                let label = control_label(&control)?;
                if label.is_some() { control.children.clear(); }
                let mut live = Vec::new();
                for name in ["value", "max", "label"] {
                    if let Some(expr) = control_binding(&mut control, name)? {
                        live.push((name, expr));
                    }
                }
                let Some(mut value) = render_control(control, &known)? else { return Ok(vec![]); };
                for (name, expr) in live { value[name] = json!(expr); }
                if let Some(parts) = label { value["labelParts"] = parts; }
                Ok(vec![value])
            }
            "picker" | "tabs" => {
                let tabs = tag == "tabs";
                let mut control = element.clone();
                control_properties(&mut control, if tabs { &["bind", "disabled"] } else { &["bind", "disabled", "multiple", "label"] })?;
                control.bindings.retain(|b| !b.matches_prop("disabled") && !b.matches_prop("label"));
                let mut live = Vec::new();
                let mut panels = Vec::new();
                for (index, child) in control.children.iter_mut().filter_map(|child| match child {
                    Node::Element(item) => Some(item), _ => None,
                }).enumerate() {
                    control_properties(child, &["value", "label", if tabs { "icon" } else { "selected" }])?;
                    let implicit = raw_attribute(child, "value").is_none();
                    if implicit { live.push((index, "valueFromLabel", Value::Bool(true))); }
                    if let Some(parts) = control_label(child)? {
                        live.push((index, "labelParts", parts));
                        if !tabs {
                            // A live caption is not the whole option. Refuse a nested
                            // control before the caption path drops the children.
                            for nested in &child.children {
                                let name = match nested {
                                    Node::Text(_) | Node::RawText(_) => continue,
                                    Node::Element(inner) => inner.tag.as_str(),
                                    Node::If(_) => "if",
                                    Node::For(_) => "for",
                                    Node::Match(_) => "match",
                                    Node::LetDecl(_) => "let",
                                    Node::Include(_) => "include",
                                    Node::Embed(_) => "embed",
                                    Node::RawHtml(_) => "raw HTML",
                                };
                                return Err(LowerError::Unsupported(format!(
                                    "{name} inside option"
                                )));
                            }
                            child.children.clear();
                        }
                    }
                    if tabs {
                        if !matches!(child.tag.as_str(), "tab" | "page") {
                            return Err(LowerError::Unsupported(format!("{} inside tabs", child.tag)));
                        }
                        panels.push(self.nodes(&child.children)?);
                        child.children.clear();
                    }
                    for name in ["value", "label", "icon"] {
                        if let Some(expr) = control_binding(child, name)? {
                            live.push((index, name, Value::String(expr)));
                        }
                    }
                }
                let Some(mut value) = render_control(control, &known)? else { return Ok(vec![]); };
                if let Some(label) = attribute(element, "label") { value["label"] = json!(label); }
                let field = if tabs { "tabs" } else { "options" };
                for (index, name, expr) in live { value[field][index][name] = expr; }
                for (index, children) in panels.into_iter().enumerate() {
                    value["tabs"][index]["children"] = Value::Array(children);
                }
                self.disabled_state(element, &mut value);
                Ok(vec![value])
            }
            "img" | "image" => {
                // A picture names its file, or a binding that holds a file name or
                // the pixels of the picture.
                let mut value = json!({ "kind": "image", "style": known["style"].clone() });
                let (source, literal) = image_source(element)?;
                if literal {
                    // HTML and resolved React props are data, even with braces.
                    value["src"] = json!(source);
                } else if let Some(path) = expression(source) {
                    value["srcBind"] = json!(path);
                } else {
                    value["src"] = json!(unquote(source));
                }
                if let Some(id) = &element.id {
                    value["style"]["id"] = json!(id);
                }
                Ok(vec![value])
            }
            "input" | "textfield" | "textinput" | "textarea" => Ok(vec![self.field(tag, element, &classes, &known)?]),
            "spacer" => Ok(vec![grid_item(json!({ "kind": "spacer" }), element)]),
            "hr" => {
                let mut node = json!({"kind":"divider", "axis":"row"});
                if known["style"].is_object() { node["style"] = known["style"].take(); }
                if let Some(id) = &element.id { node["style"]["id"] = json!(id); }
                Ok(vec![node])
            }
            "divider" => Ok(vec![grid_item(json!({ "kind": "divider", "axis": "column" }), element)]),
            "div" | "view" | "group" | "hstack" | "vstack" | "zstack" | "section" | "list" | "scroll" => {
                let mut children = self.nodes(&element.children)?;
                // A plain container takes the direction and the alignment its
                // classes name, and is a column that stretches its children
                // when they name none. The other containers have a direction of
                // their own and keep each child at its own width.
                let plain = matches!(tag, "div" | "view" | "group");
                let axis = match known.get("axis").and_then(Value::as_str) {
                    Some("row") if plain => "row",
                    Some("column") if plain => "column",
                    _ if tag == "hstack" => "row",
                    _ if tag == "zstack" => "overlay",
                    _ => "column",
                };
                let mut value = json!({ "kind": if tag == "list" { "list" } else if tag == "scroll" { "scroll" } else { "stack" }, "axis": axis });
                self.disabled_state(element, &mut value);
                // A section is a column of rows that each take its full width.
                value["alignItems"] = json!(match tag {
                    "section" => "stretch",
                    "div" | "view" | "group" => "stretch",
                    _ => "start",
                });
                value["style"] = known["style"].clone();
                if tag == "scroll" {
                    value["style"]["overflowHidden"] = json!(true);
                }
                if let Some(spacing) = known.get("spacing").filter(|s| !s.is_null()) {
                    value["spacing"] = spacing.clone();
                } else if tag == "section" {
                    value["spacing"] = json!(SECTION_SPACING);
                }
                if let Some(align) = known.get("alignItems").filter(|a| !a.is_null()) {
                    value["alignItems"] = align.clone();
                }
                if let Some(justify) = known.get("justifyContent").filter(|j| !j.is_null()) {
                    value["justifyContent"] = justify.clone();
                }
                if tag == "list" && classes.split_whitespace().any(|class| class == "inset" || class == "inset-grouped") {
                    value["style"]["padding"] = json!(LIST_INSET);
                }
                if let Some(id) = &element.id {
                    value["style"]["id"] = json!(id);
                }
                if tag == "section" && let Some(header) = raw_attribute(element, "header") {
                    let part = match expression(header) {
                        Some(path) => TextPart::Expr(path.to_string()),
                        None => TextPart::Literal(unquote(header)),
                    };
                    if !matches!(&part, TextPart::Literal(text) if text.is_empty()) {
                        let known = json!({ "style": { "fontSize": 12.0, "fontWeight": 600, "foregroundColor": HEADER_COLOR } });
                        children.insert(0, text_node(&[part], &known));
                    }
                }
                value["children"] = json!(children);
                Ok(vec![value])
            }
            _ => {
                // A tag that is not one of the tags of the format names a
                // component kept in a file of the same name beside the
                // template. When no such file exists, the tag is passed on by
                // name, so the core refuses it and says which tag it was.
                if self.is_component(tag) {
                    return self.component_tag(tag, element);
                }
                let children = self.nodes(&element.children)?;
                let mut value = json!({ "kind": tag, "children": children });
                if !classes.is_empty() {
                    value["classes"] = json!(classes);
                }
                Ok(vec![value])
            }
        }
    }

    /// Whether a tag names a component: a file of the same name beside the
    /// file being lowered. Lowered from a bare source there is no file to
    /// look beside, so no tag names a component.
    fn is_component(&self, tag: &str) -> bool {
        self.dir
            .as_deref()
            .is_some_and(|dir| dir.join(format!("{tag}.crepus")).is_file())
    }

    /// The nodes of the component a tag names.
    ///
    /// The attributes of the tag are the props of the component. A class, an
    /// id or a handler on the tag has no meaning yet and is refused by name.
    fn component_tag(&mut self, tag: &str, element: &Element) -> Result<Vec<Value>, LowerError> {
        if !element.conditional_classes.is_empty() {
            return Err(LowerError::Unsupported(format!("a class on the component {tag}")));
        }
        if element.id.is_some() {
            return Err(LowerError::Unsupported(format!("an id on the component {tag}")));
        }
        if !element.event_handlers.is_empty() {
            return Err(LowerError::Unsupported(format!("a handler on the component {tag}")));
        }
        let mut props = Vec::new();
        let mut add = |name: &str, value: &str| {
            if !matches!(name, "role" | "aria-label" | "ariaLabel") {
                props.push((name.to_owned(), value.to_owned()));
            }
        };
        for binding in &element.bindings {
            add(binding.prop.trim_start_matches(':'), &binding.value);
        }
        for class in &element.classes {
            let Some((name, value)) = colon_attribute(class) else {
                return Err(LowerError::Unsupported(format!("a class on the component {tag}")));
            };
            add(name, value);
        }
        self.component(&format!("{tag}.crepus"), &props, &element.children)
    }

    /// The nodes of a component: the file an `include` names, or the file a
    /// tag of its own names, found beside the file being lowered, with the
    /// props of the caller bound into it.
    ///
    /// A file that includes itself in a circle is refused by name, with the
    /// path of the circle.
    fn component(&mut self, path: &str, props: &[(String, String)], children: &[Node]) -> Result<Vec<Value>, LowerError> {
        if Path::new(path).has_root() {
            return Err(LowerError::Template(format!("include {path} is not beside the template")));
        }
        let Some(dir) = self.dir.clone() else {
            return Err(LowerError::Template(format!(
                "include {path} needs the file it is lowered from"
            )));
        };
        let (filename, section) = path.split_once('#').map_or((path, None), |(file, name)| (file, Some(name)));
        let beside = dir.join(filename);
        let mut source = std::fs::read_to_string(&beside).map_err(|error| {
            LowerError::Template(format!("include {path} beside {}: {error}", dir.display()))
        })?;
        let file = std::fs::canonicalize(&beside).unwrap_or_else(|_| beside.clone());
        if let Some(start) = self.open.iter().position(|(open, name)| *open == file && name.as_deref() == section) {
            let circle = self.open[start..]
                .iter()
                .chain(std::iter::once(&self.open[start]))
                .map(|(file, name)| match name {
                    Some(name) => format!("{}#{name}", file.display()),
                    None => file.display().to_string(),
                })
                .collect::<Vec<_>>()
                .join(" → ");
            return Err(LowerError::Template(format!("include is a circle: {circle}")));
        }
        if self.open.len() >= MAX_INCLUDE_DEPTH {
            return Err(LowerError::Template(format!(
                "include goes deeper than {MAX_INCLUDE_DEPTH} files"
            )));
        }
        let mut props = read_props(props);
        let supplied = props.len();
        let nodes = if let Some(name) = section {
            // Crepus splits at "\n+++", leaving a bare CR at the end of the TOML.
            if source.contains("\r\n") {
                source = source.replace("\r\n", "\n");
            }
            let mut library = crepuscularity_core::parser::parse_component_file(&source)
                .map_err(|error| LowerError::Template(format!("{path}: {error}")))?;
            let component = library.components.remove(name)
                .ok_or_else(|| LowerError::Template(format!("unknown component {path}")))?;
            for (key, value) in component.meta.defaults {
                if !props.iter().any(|prop| prop.name == key) {
                    let text = literal_text(&value).ok_or_else(|| LowerError::Unsupported(format!("default {key} in {path}")))?;
                    props.push(Prop { name: key, value: Over::Literal(text), used: false.into() });
                }
            }
            component.nodes
        } else {
            crepuscularity_core::parser::parse_template(&source)
                .map_err(|error| LowerError::Template(format!("{path}: {error}")))?
        };
        if has_declaration(&nodes) {
            return Err(LowerError::Unsupported("declaration in an included file".into()));
        }
        // Resolve nested files and forwarded slots before leaving the caller's scope.
        let children = self.nodes(children)?;
        let slot = (!children.is_empty()).then_some(Slot { children, used: false });
        let component_dir = file.parent().unwrap_or(Path::new("."));
        let scope = Scope { source: &source, dir: component_dir, slot: slot.as_ref() };
        let nodes = bind_props(&props.iter().collect::<Vec<_>>(), nodes, &scope)?;
        if let Some(prop) = props[..supplied].iter().find(|prop| !prop.used.get()) {
            return Err(LowerError::Template(format!("{path}: unknown prop `{}`", prop.name)));
        }
        let saved = self.dir.replace(component_dir.to_path_buf());
        self.open.push((file, section.map(str::to_owned)));
        let outer = std::mem::replace(&mut self.slot, slot);
        let lowered = self.nodes(&nodes);
        let slot = std::mem::replace(&mut self.slot, outer);
        self.open.pop();
        self.dir = saved;
        if lowered.is_ok() && slot.is_some_and(|slot| !slot.used) {
            return Err(LowerError::Unsupported(format!("{path} has no slot for its children")));
        }
        lowered
    }

    /// A field the reader can type into: what it is bound to, its placeholder,
    /// and whether it hides its text or takes several lines, as Crepuscularity
    /// reads them. The handlers of a change are kept as written.
    fn field(&mut self, tag: &str, element: &Element, classes: &str, known: &Value) -> Result<Value, LowerError> {
        let binding = |name: &str| element.bindings.iter().find(|binding| binding.matches_prop(name));
        let mut value = json!({ "kind": "input", "style": known["style"].clone() });
        self.control_state(element, &mut value);
        value["bind"] = json!(raw_attribute(element, "bind").map(binding_path).unwrap_or_default());
        value["placeholder"] = json!(binding("placeholder").map(|b| display_attribute(&b.value)).unwrap_or_default());
        // The parser can keep :placeholder among the classes. Keep its spoken
        // fallback without changing what the field paints.
        if value.get("label").is_none() && value["placeholder"] == ""
            && let Some(placeholder) = attribute(element, "placeholder")
        {
            value["label"] = json!(placeholder);
        }
        // A colour named for the placeholder of the field, as
        // `placeholder:text-[#a6adc8]` does, is kept for the reader. The
        // last one named wins.
        if let Some(colour) = element
            .classes
            .iter()
            .filter_map(|class| class.strip_prefix("placeholder:"))
            .filter_map(|class| self.ask("span", class)["style"]["foregroundColor"].as_str().map(str::to_owned))
            .last()
        {
            value["placeholderColor"] = json!(colour);
        }
        value["multiline"] = json!(tag == "textarea" || classes.split_whitespace().any(|class| class == "multiline"));
        value["secure"] = json!(attribute(element, "type").is_some_and(|kind| kind.eq_ignore_ascii_case("password")) || classes.split_whitespace().any(|class| class == "secure"));
        if tag == "textarea" && !element.children.is_empty() {
            value["style"]["formValue"] = json!(web::textarea_value(element)?);
        }
        for (event, name) in [("change", "onChange"), ("input", "onInput")] {
            if let Some(handler) = element.event_handlers.iter().find(|handler| handler.event == event) {
                value[name] = json!(handler.handler);
            }
        }
        if let Some(id) = &element.id {
            value["style"]["id"] = json!(id);
        }
        Ok(value)
    }

    /// A button: its content is kept as its children, and its click handler is
    /// kept as written.
    ///
    /// Crepuscularity lowers a button to a native control and writes neither
    /// where its content sits nor the direction it is laid out in. Inuit lays
    /// the content out itself, so the classes that say so are read as they are
    /// for a stack with the same classes, which is what they mean there.
    fn button(&mut self, element: &Element, classes: &str, known: &Value) -> Result<Vec<Value>, LowerError> {
        let mut children = self.nodes(&element.children)?;
        let mut literal_label = None;
        // Declarations need validation, but without a following sibling they draw nothing.
        if children.is_empty() || element.children.iter().all(|child| matches!(child, Node::LetDecl(_))) {
            let mut label = text_node(&[], known);
            // Only the reader knows whether the selected presentation is a mesh.
            label["buttonLabel"] = json!(true);
            let authored = raw_attribute(element, "label");
            if let Some(raw) = authored {
                if let Some(text) = literal_text(raw) {
                    label["content"] = json!(text.trim());
                    literal_label = Some(text);
                } else if let Some(path) = expression(raw) {
                    label["bind"] = json!(path);
                } else {
                    label["content"] = json!(display_attribute(raw).trim());
                }
            }
            if authored.is_some() || element.classes.iter().any(|c| adaptive_class(c).is_some()) {
                // Copying the button's dimensions makes its label fill the box,
                // leaving no room for alignment. Its paint would also mask hover.
                if let Some(style) = label.get_mut("style").and_then(Value::as_object_mut) {
                    style.retain(|key, _| matches!(key.as_str(), "textAlign" | "lineClamp" | "textOverflow")
                        || (authored.is_none() && (key.starts_with("padding") || key.starts_with("margin"))));
                }
            }
            // The label belongs to the button's outer scope, before any local bindings.
            children.insert(0, label);
        }
        let mut value = json!({ "kind": "button", "style": known["style"].clone(), "children": children });
        if let Some(text) = literal_label {
            // A braced label field is a lookup. Use the visible child's name instead.
            let text = text.trim();
            if !text.is_empty() && !(text.starts_with('{') && text.ends_with('}')) {
                value["label"] = json!(text);
            }
            self.disabled_state(element, &mut value);
        } else {
            self.control_state(element, &mut value);
        }
        let hints = self.ask("div", classes);
        for name in ["justifyContent", "alignItems"] {
            if let Some(hint) = hints.get(name).filter(|hint| !hint.is_null()) {
                value[name] = hint.clone();
            }
        }
        // A gap between the content of a button, as `gap-3` names it, is the
        // gap of a row with the same classes.
        if let Some(spacing) = hints.get("spacing").filter(|spacing| !spacing.is_null()) {
            value["spacing"] = spacing.clone();
        }
        if let Some(direction) = hints.get("style").and_then(|style| style.get("flexDirection")).and_then(Value::as_str) {
            value["axis"] = json!(direction);
        }
        if let Some(handler) = element.event_handlers.iter().find(|handler| handler.event == "click") {
            value["onClick"] = json!(handler.handler);
        }
        if let Some(id) = &element.id {
            value["style"]["id"] = json!(id);
        }
        Ok(vec![value])
    }

    fn control_state(&mut self, element: &Element, node: &mut Value) {
        if let Some(label) = attribute(element, "label").filter(|label| !label.trim().is_empty()) {
            node["label"] = json!(label);
        }
        self.disabled_state(element, node);
    }

    // Native 0.7 rejects disabled bindings. Keep the condition for each loop
    // instance and resolve its utilities once, even for a single headless frame.
    fn disabled_state(&mut self, element: &Element, node: &mut Value) {
        let Some(disabled) = raw_attribute(element, "disabled") else { return };
        node["disabled"] = match binding_path(disabled) {
            "" | "true" => json!(true),
            "false" => json!(false),
            path => json!(path),
        };
        let classes = element.classes.iter().filter_map(|c| c.strip_prefix("disabled:"))
            .collect::<Vec<_>>().join(" ");
        if !classes.is_empty() {
            node["disabledStyle"] = self.ask("div", &classes)["style"].take();
        }
    }

    /// Asks Crepuscularity what a tag with a set of classes comes to.
    ///
    /// Pass classes as data. Parsing them again as template source would
    /// turn `hidden` into an attribute and `#name` into an id.
    fn ask(&mut self, tag: &str, classes: &str) -> Value {
        let key = format!("{tag} {classes}");
        if let Some(known) = self.oracle.get(&key) {
            return known.clone();
        }
        let node = Node::Element(Element {
            tag: tag.into(), id: None, classes: classes.split_whitespace().map(str::to_owned).collect(),
            conditional_classes: vec![], event_handlers: vec![], bindings: vec![], animations: vec![],
            // Native chooses text styling only for a single text child.
            children: if TEXT_TAGS.contains(&tag) || tag == "button" {
                vec![Node::Text(vec![TextPart::Literal("x".into())])]
            } else { vec![] },
        });
        let known = match render_nodes_to_ir(&[node], &TemplateContext::new()) {
            Ok(ir) => to_json(&ir).ok().and_then(|json| serde_json::from_str::<Value>(&json).ok()).and_then(|json| json.get("root").and_then(Value::as_array).and_then(|root| root.first()).cloned()),
            Err(_) => None,
        };
        let mut known = known.unwrap_or_else(|| json!({ "style": {} }));
        // Native already resolves named weights, italic and tracking. Let a
        // later named weight override an earlier numeric one, and vice versa.
        let mut weight = None;
        for class in classes.split_whitespace() {
            if matches!(class, "font-thin" | "font-extralight" | "font-light" | "font-normal" |
                "font-medium" | "font-semibold" | "font-bold" | "font-extrabold" | "font-black") {
                weight = None;
                continue;
            }
            let Some((axis, raw)) = class.strip_suffix(']').and_then(|c| c.split_once("-[")) else { continue };
            let field = match axis {
                "font" => {
                    if let Ok(n) = raw.parse::<u16>() {
                        weight = Some(n);
                    }
                    continue;
                }
                "wdth" => "fontWidth",
                "slnt" => "fontSlant",
                "opsz" => "fontOpticalSizing",
                _ => continue,
            };
            if let Ok(n) = raw.parse::<f64>() && n.is_finite() {
                known["style"][field] = json!(n);
            }
        }
        if let Some(weight) = weight {
            known["style"]["fontWeight"] = json!(weight);
        }
        self.oracle.insert(key, known.clone());
        known
    }

    // Keep the outer style on the node: it may still inherit from a box or
    // change on hover. Each part carries only the overrides inside that node.
    fn inline_parts(&mut self, element: &Element, style: &Value, parts: &mut Vec<Value>, next_link: &mut usize) -> Result<(), LowerError> {
        let start = parts.len();
        for child in &element.children {
            match child {
                Node::Text(text) => {
                    for part in text {
                        let mut part = text_part(part);
                        part["style"] = style.clone();
                        parts.push(part);
                    }
                }
                Node::RawText(expr) => {
                    let mut part = text_part(&TextPart::Expr(expr.clone()));
                    part["style"] = style.clone();
                    parts.push(part);
                }
                Node::RawHtml(_) => return Err(LowerError::Unsupported("raw HTML".into())),
                Node::Element(inner) if inner.tag == "br" => {
                    web::validate(inner, true)?;
                    parts.push(json!({"kind":"literal", "value":"\n", "style":style}));
                }
                Node::Element(inner) if TEXT_TAGS.contains(&inner.tag.as_str()) => {
                    web::validate(inner, true)?;
                    let tag = if inner.tag == "a" { "span" } else { &inner.tag };
                    let known = self.ask(tag, &style_classes(inner).collect::<Vec<_>>().join(" "));
                    let mut nested = style.clone();
                    for field in ["fontWeight", "fontFamily", "fontSize", "foregroundColor",
                        "fontWidth", "fontSlant", "fontOpticalSizing", "italic", "letterSpacing"] {
                        if let Some(value) = known["style"].get(field) {
                            nested[field] = value.clone();
                        }
                    }
                    self.inline_parts(inner, &nested, parts, next_link)?;
                }
                _ => return Err(LowerError::Unsupported(format!("an element inside a {}", element.tag))),
            }
        }
        if element.tag == "a" {
            web::link(element, &mut parts[start..], next_link)?;
        }
        Ok(())
    }
}

fn overrides_native(dir: &Path, tag: &str) -> bool {
    matches!(tag, "motion" | "pre" | "ul" | "li" | "progress" | "picker" | "tabs") && dir.join(format!("{tag}.crepus")).is_file()
}

fn native_element(tag: &str) -> bool {
    TEXT_TAGS.contains(&tag) || web::container(tag) || matches!(tag,
        "input" | "textfield" | "textinput" | "textarea" | "div" | "view" | "group" | "stack" |
        "hstack" | "vstack" | "zstack" | "section" | "list" | "ul" | "li" | "scroll" | "button" |
        "progress" | "picker" | "tabs" |
        "img" | "image" | "hr" | "br" | "spacer" | "divider")
}

// Prop binding and metadata emission must agree on what the native element reads.
fn ignores_metadata(tag: &str, name: &str) -> bool {
    match name.trim_start_matches(':') {
        "alt" => !matches!(tag, "img" | "image"),
        "for" | "htmlFor" => tag != "label",
        "value" | "max" if tag == "progress" => false,
        "name" | "formName" | "type" | "inputType" | "min" | "formMin" | "max" | "formMax"
        | "step" | "formStep" | "value" | "formValue" => !matches!(tag, "input" | "textfield" | "textinput" | "textarea"),
        "required" | "aria-invalid" | "ariaInvalid" | "invalid" => !native_element(tag) || matches!(tag, "spacer" | "divider"),
        _ => false,
    }
}

// Native puts form metadata on the style and alt on the image. Like label,
// a bound value keeps its braces until the reader knows the current row.
fn accessibility(element: &Element, node: &mut Value) {
    let tag = element.tag.as_str();
    for (name, key) in [("aria-label", "ariaLabel"), ("role", "role"), ("alt", "alt"),
        ("name", "formName"), ("type", "inputType"),
        ("for", "htmlFor"), ("required", "required"), ("aria-invalid", "invalid"),
        ("min", "formMin"), ("max", "formMax"), ("step", "formStep"), ("value", "formValue")]
    {
        if ignores_metadata(tag, key) { continue; }
        let Some(raw) = raw_attribute(element, name).or_else(|| raw_attribute(element, key))
            .or_else(|| if key == "invalid" { raw_attribute(element, "ariaInvalid") } else { None }) else { continue };
        let value = if matches!(key, "required" | "invalid") {
            match binding_path(raw) {
                "" | "true" => json!(true),
                "false" => json!(false),
                _ => json!(display_attribute(raw)),
            }
        } else if let Some(value) = crepuscularity_core::eval::eval_literal(raw) {
            json!(crepuscularity_core::context::value_to_str(&value))
        } else {
            json!(display_attribute(raw))
        };
        if matches!(key, "alt" | "role" | "invalid") {
            node[key] = value;
        } else {
            node["style"][key] = value;
        }
    }
    // A component can lower to a plain group. Keep its name or authored false state visible.
    if matches!(tag, "ul" | "li")
        && node.get("role").is_none()
        && (node.get("invalid").is_some()
            || node["style"].get("required").is_some()
            || node["style"].get("ariaLabel").is_some())
    {
        node["role"] = match node["kind"].as_str() {
            Some("stack" | "spacer" | "divider") => json!("group"),
            Some("scroll") => json!("list"),
            Some("listItem") => json!("listitem"),
            _ => node["kind"].clone(),
        };
    }
}

// Native retains style.classes for boxes and text. These two leaf kinds
// otherwise have no style, but can still reserve a range of grid cells.
fn grid_item(mut node: Value, element: &Element) -> Value {
    let placement: Vec<_> = element.classes.iter()
        .filter(|c| c.starts_with("col-") || c.starts_with("row-"))
        .collect();
    if !placement.is_empty() {
        node["style"] = json!({ "classes": placement });
    }
    node
}

fn bound_size(class: &str) -> Option<(&str, &str)> {
    let (axis, value) = class.split_once("-[{")?;
    let path = value.strip_suffix("}px]")?;
    matches!(axis, "h" | "w").then_some((axis, path))
}

/// A text node from the parts of a template's text.
fn text_node(parts: &[TextPart], known: &Value) -> Value {
    let mut node = json!({ "kind": "text", "content": "" });
    if let Some(style) = known.get("style").filter(|style| style.is_object()) {
        node["style"] = style.clone();
    }
    if parts.len() == 1 {
        match &parts[0] {
            TextPart::Literal(text) => node["content"] = json!(text),
            TextPart::Expr(expr) => match literal_text(expr) {
                Some(text) => node["content"] = json!(text),
                None => node["bind"] = json!(expr.trim()),
            },
        }
    } else if !parts.is_empty() {
        node["parts"] = Value::Array(parts.iter().map(text_part).collect());
    }
    node
}

fn literal_text(expr: &str) -> Option<String> {
    crepuscularity_core::eval::eval_literal(expr).map(|v| crepuscularity_core::context::value_to_str(&v))
}

fn text_part(part: &TextPart) -> Value {
    match part {
        TextPart::Literal(value) => json!({ "kind": "literal", "value": value }),
        TextPart::Expr(value) => match literal_text(value) {
            Some(text) => json!({ "kind": "literal", "value": text }),
            None => json!({ "kind": "expr", "value": value.trim() }),
        },
    }
}

fn image_source(element: &Element) -> Result<(&str, bool), LowerError> {
    let mut sources = element.bindings.iter()
        .filter(|b| b.matches_prop("src") || b.matches_prop("href") || matches!(b.prop.as_str(), ":src" | ":href"))
        .map(|b| (b.value.as_str(), b.origin == BindingOrigin::Literal))
        .chain(element.classes.iter().filter_map(|class| {
            let (key, value) = class.split_once('=')?;
            matches!(key.trim_start_matches(':'), "src" | "href").then_some((value, false))
        }));
    let first = sources.next().unwrap_or(("", true));
    if sources.next().is_some() {
        return Err(LowerError::Template("an image takes only one source (src or href)".into()));
    }
    Ok(first)
}

// The indented parser stores :name=value alongside ordinary classes.
fn colon_attribute(class: &str) -> Option<(&str, &str)> {
    class.strip_prefix(':')?.split_once('=')
}

// Width and appearance may be combined in either order. Leave state
// prefixes on the utility for the normal interaction machinery.
fn adaptive_class(mut class: &str) -> Option<(u8, Option<bool>, &str)> {
    let mut tier = 0;
    let mut dark = None;
    while let Some((prefix, rest)) = class.split_once(':') {
        match prefix {
            "light" | "dark" if dark.is_none() => dark = Some(prefix == "dark"),
            "sm" | "md" | "lg" | "xl" | "2xl" if tier == 0 => {
                tier = match prefix { "sm" => 1, "md" => 2, "lg" => 3, "xl" => 4, _ => 5 };
            }
            _ => break,
        }
        class = rest;
    }
    ((tier != 0 || dark.is_some()) && !class.is_empty()).then_some((tier, dark, class))
}

fn style_classes(element: &Element) -> impl Iterator<Item = &str> {
    element.classes.iter().map(String::as_str).filter(|class| colon_attribute(class).is_none())
}

// Crepus evaluates unknown names as null. Only fold expressions with no
// identifiers outside quoted strings; otherwise the frame needs the source.
fn reads_context(mut source: &str) -> bool {
    while let Some(byte) = source.as_bytes().first().copied() {
        if matches!(byte, b'\'' | b'"') {
            let mut chars = source[1..].chars();
            while let Some(c) = chars.next() {
                if c == byte as char { break; }
                if c == '\\' { chars.next(); }
            }
            source = chars.as_str();
        } else if byte.is_ascii_alphanumeric() || byte == b'_' {
            let end = source.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
            let word = &source[..end];
            if !byte.is_ascii_digit() && !matches!(word, "true" | "false" | "null" | "none" | "None" | "Null") {
                return true;
            }
            source = &source[end..];
        } else {
            source = source.trim_start_matches(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '_' | '\'' | '"'));
        }
    }
    false
}

fn control_binding(element: &mut Element, name: &str) -> Result<Option<String>, LowerError> {
    let Some(raw) = raw_attribute(element, name) else { return Ok(None) };
    let numeric = element.tag == "progress" && matches!(name, "value" | "max");
    if let Some(expr) = expression(raw).filter(|expr| reads_context(expr)) {
        validate_expr(expr).map_err(|error| LowerError::Template(error.to_string()))?;
        let supported = if numeric {
            expr.split('+').map(str::trim).all(|term| match term.parse::<f64>() {
                Ok(n) => n.is_finite(),
                Err(_) => inuit_core::lower::is_path(term) && eval_literal(term).is_none(),
            })
        } else {
            inuit_core::lower::is_path(expr)
        };
        if !supported {
            return Err(LowerError::Unsupported(format!("{} {name} expression `{expr}`", element.tag)));
        }
        let binding = format!("{{{expr}}}");
        element.bindings.retain(|b| !b.matches_prop(name));
        return Ok(Some(binding));
    }
    let value = eval_expr(raw, &TemplateContext::new()).map_err(|error| LowerError::Template(error.to_string()))?;
    let valid = match value {
        TemplateValue::Int(_) | TemplateValue::Float(_) => numeric,
        TemplateValue::Str(s) => !numeric || s.parse::<f32>().is_ok_and(f32::is_finite),
        _ => false,
    };
    if !valid {
        let expected = if numeric { "a number" } else { "a string" };
        return Err(LowerError::Template(format!("{} {name} must be {expected}", element.tag)));
    }
    Ok(None)
}

fn control_label(element: &Element) -> Result<Option<Value>, LowerError> {
    if raw_attribute(element, "label").is_some() { return Ok(None); }
    let Some(parts) = element.children.iter().find_map(|child| match child {
        Node::Text(parts) => Some(parts.clone()),
        Node::RawText(expr) => Some(vec![TextPart::Expr(expr.clone())]),
        _ => None,
    }) else { return Ok(None) };
    // Native lowering sees the panel separately, so it cannot recover even a literal tab caption.
    if !matches!(element.tag.as_str(), "tab" | "page")
        && !parts.iter().any(|part| matches!(part, TextPart::Expr(expr) if reads_context(expr))) {
        return Ok(None);
    }
    let mut label = Vec::new();
    for part in parts {
        if let TextPart::Expr(expr) = &part && reads_context(expr) && !inuit_core::lower::is_path(expr.trim()) {
            return Err(LowerError::Unsupported(format!("{} label expression `{expr}`", element.tag)));
        }
        if let TextPart::Expr(expr) = &part && !reads_context(expr) {
            let value = eval_expr(expr, &TemplateContext::new()).map_err(|error| LowerError::Template(error.to_string()))?;
            label.push(text_part(&TextPart::Literal(crepuscularity_core::context::value_to_str(&value))));
        } else {
            label.push(text_part(&part));
        }
    }
    Ok(Some(Value::Array(label)))
}

fn render_control(mut control: Element, known: &Value) -> Result<Option<Value>, LowerError> {
    let id = control.id.take();
    control.classes.retain(|class| bound_size(class).is_none());
    let ir = render_nodes_to_ir(&[Node::Element(control)], &TemplateContext::new())
        .map_err(|error| LowerError::Template(error.to_string()))?;
    let Some(node) = ir.root.first() else { return Ok(None); };
    let mut value = serde_json::to_value(node).map_err(|error| LowerError::Template(error.to_string()))?;
    if let Some(id) = id { value["style"]["id"] = Value::String(id); }
    for field in ["widthBind", "heightBind"] {
        if let Some(path) = known["style"].get(field) { value["style"][field] = path.clone(); }
    }
    Ok(Some(value))
}

fn control_properties(element: &mut Element, allowed: &[&str]) -> Result<(), LowerError> {
    // Native reads properties only from bindings. Normalize the indented
    // parser's :name=value classes before checking duplicates or evaluating.
    element.classes.retain(|class| {
        let Some((prop, raw)) = colon_attribute(class) else { return true };
        let value = raw.strip_prefix('{').and_then(|s| s.strip_suffix('}')).unwrap_or(raw);
        element.bindings.push(Binding { origin: BindingOrigin::Expression, prop: prop.into(), value: value.into() });
        false
    });
    let common: &[&str] = if matches!(element.tag.as_str(), "progress" | "picker" | "tabs") {
        &["aria-label", "ariaLabel", "role", "required", "aria-invalid", "ariaInvalid", "invalid"]
    } else { &[] };
    let mut seen = std::collections::HashSet::new();
    for binding in &mut element.bindings {
        if binding.prop.starts_with(':') { binding.prop.remove(0); }
        let Some(&name) = allowed.iter().chain(common).find(|name| binding.matches_prop(name)) else {
            return Err(LowerError::Unsupported(format!("unknown {} property {}", element.tag, binding.prop)));
        };
        let name = match name { "ariaLabel" => "aria-label", "ariaInvalid" | "invalid" => "aria-invalid", _ => name };
        if !seen.insert(name) {
            return Err(LowerError::Unsupported(format!("duplicate {} property {name}", element.tag)));
        }
    }
    // The original element supplies these through accessibility() for each frame.
    element.bindings.retain(|binding| !common.iter().any(|name| binding.matches_prop(name)));
    Ok(())
}

fn raw_attribute<'a>(element: &'a Element, name: &str) -> Option<&'a str> {
    element.bindings.iter().find(|b| b.matches_prop(name) || b.prop.strip_prefix(':') == Some(name)).map(|b| b.value.as_str())
        .or_else(|| element.classes.iter().find_map(|class| {
            let (key, value) = class.split_once('=')?;
            (key.trim_start_matches(':') == name).then_some(value)
        }))
}

// Crepus removes braces from expressions but keeps quotes around strings.
// In a string only a single, whole braced value denotes a binding.
fn expression(value: &str) -> Option<&str> {
    let value = value.trim();
    let quoted = value.strip_prefix('"').and_then(|s| s.strip_suffix('"'))
        .or_else(|| value.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')));
    let inner = quoted.unwrap_or(value).trim();
    if let Some(path) = inner.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        if !path.contains(['{', '}']) {
            return Some(path.trim());
        }
    }
    quoted.is_none().then_some(value)
}

fn binding_path(value: &str) -> &str {
    expression(value).unwrap_or_else(|| value.trim_matches('"'))
}

fn display_attribute(value: &str) -> String {
    match expression(value) {
        Some(path) => format!("{{{path}}}"),
        None => serde_json::from_str::<String>(value).unwrap_or_else(|_| unquote(value)),
    }
}

fn attribute(element: &Element, name: &str) -> Option<String> {
    raw_attribute(element, name).map(display_attribute)
}

fn unquote(value: &str) -> String {
    value.trim().trim_matches('"').to_string()
}

/// What an attribute of an include gives to a binding of the component it
/// names.
struct Prop {
    name: String,
    value: Over,
    // Only a successful lookup counts. A loop variable can shadow a prop.
    used: std::cell::Cell<bool>,
}

/// Reads the props of an include as its parser keeps them.
fn read_props(pairs: &[(String, String)]) -> Vec<Prop> {
    pairs
        .iter()
        .map(|(name, value)| {
            let value = value.trim();
            let prop = match expression(value) {
                Some(path) => Over::Path(path.to_string()),
                None => Over::Literal(unescape(&value[1..value.len() - 1])),
            };
            Prop { name: name.clone(), value: prop, used: false.into() }
        })
        .collect()
}

/// What an expression of a component becomes when the prop it names is read
/// from the props of its include.
enum Over {
    /// The path of the prop, with any field after it kept.
    Path(String),
    /// The text of the prop itself.
    Literal(String),
}

/// The prop an expression names, and what it becomes: `title` names `title`,
/// and `user.name` names `user` and keeps `.name` after it. `None` when the
/// expression names no prop, which leaves it reading the context it is in.
fn over<'a>(props: &[&'a Prop], expression: &str) -> Result<Option<(&'a str, Over)>, LowerError> {
    let trimmed = expression.trim();
    let (negated, name) = match trimmed.strip_prefix('!') {
        Some(name) => (true, name.trim()),
        None => (false, trimmed),
    };
    let (first, rest) = match name.find(['.', '[']) {
        Some(at) => (&name[..at], &name[at..]),
        None => (name, ""),
    };
    let Some(&prop) = props.iter().find(|prop| prop.name == first) else {
        return Ok(None);
    };
    prop.used.set(true);
    let prop_name = prop.name.as_str();
    let over = match &prop.value {
        Over::Path(path) => Over::Path(format!("{path}{rest}")),
        Over::Literal(text) if rest.is_empty() => Over::Literal(text.clone()),
        Over::Literal(_) => {
            return Err(LowerError::Template(format!(
                "include gives `{prop_name}` a literal, but {prop_name}{rest} is read from it"
            )))
        }
    };
    let over = match over {
        Over::Path(path) if negated => Over::Path(format!("!{path}")),
        over => over,
    };
    Ok(Some((prop_name, over)))
}

struct Scope<'a> {
    source: &'a str,
    dir: &'a Path,
    slot: Option<&'a Slot>,
}

impl Scope<'_> {
    fn accepts_literal(&self, tag: &str, key: &str) -> bool {
        if overrides_native(self.dir, tag) {
            return true;
        }
        if !native_element(tag) {
            return self.dir.join(format!("{tag}.crepus")).is_file();
        }
        matches!((tag, key.trim_start_matches(':')),
            (_, "aria-label" | "ariaLabel" | "role")
            | ("progress", "value" | "max" | "label")
            | ("picker", "label")
            | ("image" | "img", "src" | "href" | "alt")
            | ("a", "href") | ("section", "header") | ("button", "label")
            | ("input" | "textfield" | "textinput" | "textarea", "label" | "placeholder"))
    }

    fn forward(&self, props: &[&Prop], path: &str, attribute: Option<(&str, &str)>) -> Result<String, LowerError> {
        match over(props, path)? {
            None => Ok(path.to_string()),
            Some((_, Over::Path(path))) => Ok(path),
            Some((name, Over::Literal(text))) => {
                if attribute.is_some_and(|(tag, key)| !self.accepts_literal(tag, key)) {
                    return Err(LowerError::Template(format!("include gives the attribute a literal: `{name}`")));
                }
                Ok(quote(&text))
            }
        }
    }

    // Caller paths can occur inside handler strings as well as ordinary bindings.
    fn slot_mentions(&self, name: &str) -> bool {
        fn mentions(value: &Value, name: &str) -> bool {
            match value {
                Value::String(text) => text
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .any(|word| word == name),
                Value::Array(items) => items.iter().any(|item| mentions(item, name)),
                Value::Object(fields) => fields.values().any(|field| mentions(field, name)),
                _ => false,
            }
        }
        self.slot.is_some_and(|slot| slot.children.iter().any(|child| mentions(child, name)))
    }
}

/// Rewrites the expressions of a component so that every one that names one
/// of its bindings reads what the include gave it. Text and display attributes
/// can take literals. Model paths and action holes cannot.
fn bind_props(props: &[&Prop], nodes: Vec<Node>, scope: &Scope<'_>) -> Result<Vec<Node>, LowerError> {
    nodes.into_iter().map(|node| bind_node(props, node, scope, "")).collect()
}

fn bind_node(props: &[&Prop], node: Node, scope: &Scope<'_>, parent: &str) -> Result<Node, LowerError> {
    match node {
        Node::RawText(expr) => Ok(Node::RawText(scope.forward(props, &expr, None)?)),
        Node::Text(parts) => Ok(Node::Text(
            parts
                .into_iter()
                .map(|part| match part {
                    TextPart::Expr(expression) => bind_text(props, expression),
                    part => Ok(part),
                })
                .collect::<Result<Vec<_>, _>>()?,
        )),
        Node::Element(mut element) => {
            let tag = element.tag.as_str();
            // A span's value is meaningful only when it names a picker option.
            let control_prop = |key: &str| matches!((parent, tag, key.trim_start_matches(':')),
                (_, "progress", "value" | "max" | "label")
                | ("picker", "span" | "button" | "option", "value" | "label")
                | ("tabs", "tab" | "page", "value" | "label" | "icon"));
            // A nested component can consume names such as `value` as ordinary props.
            let reads = |key: &str| {
                control_prop(key) || !ignores_metadata(tag, key) || !native_element(tag)
                    || overrides_native(scope.dir, tag)
            };
            let forward = |path: &str, key: &str| scope.forward(props, path, (!control_prop(key)).then_some((tag, key)));
            for binding in &mut element.bindings {
                if !reads(&binding.prop) { continue; }
                if let Some(path) = expression(&binding.value) {
                    binding.value = forward(path, &binding.prop)?;
                } else if element.tag == "a" && binding.prop.trim_start_matches(':') == "href" {
                    rewrite_action(props, &mut binding.value)?;
                }
            }
            for class in &mut element.classes {
                if let Some((axis, path)) = bound_size(class) {
                    let mut path = path.to_string();
                    rewrite(props, &mut path, "size")?;
                    *class = format!("{axis}-[{{{path}}}px]");
                } else if let Some((key, value)) = colon_attribute(class) && reads(key) {
                    if let Some(path) = expression(value) {
                        let forwarded = forward(path, key)?;
                        *class = format!(":{key}={forwarded}");
                    } else if element.tag == "a" && key == "href" {
                        rewrite_action(props, class)?;
                    }
                } else if let Some((prefix, name)) = class.strip_suffix('}').and_then(|s| s.split_once('{'))
                    && prefix.ends_with('-') && !prefix.contains('=')
                    && let Some((key, value)) = over(props, name)?
                {
                    let text = match value {
                        Over::Literal(text) => Some(text),
                        Over::Path(expr) => literal_text(&expr),
                    }.filter(|s| !s.contains(['{', '}']) && !s.contains(char::is_whitespace))
                        .ok_or_else(|| LowerError::Unsupported(format!("dynamic class prop {key}")))?;
                    *class = format!("{prefix}{text}");
                }
            }
            for handler in &mut element.event_handlers {
                rewrite_action(props, &mut handler.handler)?;
            }
            element.children = element.children.into_iter().map(|child| bind_node(props, child, scope, tag))
                .collect::<Result<_, _>>()?;
            Ok(Node::Element(element))
        }
        Node::Match(mut block) => {
            rewrite(props, &mut block.expr, "subject of a match")?;
            for arm in &mut block.arms {
                arm.body = bind_props(props, std::mem::take(&mut arm.body), scope)?;
            }
            Ok(Node::Match(block))
        }
        Node::If(mut block) => {
            rewrite(props, &mut block.condition, "condition of an if")?;
            block.then_children = bind_props(props, block.then_children, scope)?;
            if let Some(otherwise) = &mut block.else_children {
                *otherwise = bind_props(props, std::mem::take(otherwise), scope)?;
            }
            Ok(Node::If(block))
        }
        Node::For(mut block) => {
            rewrite(props, &mut block.iterator, "list of a for")?;
            // The iterator sees the enclosing scope. The body shadows a prop
            // of the same name, but must not capture paths supplied by the caller.
            let item = block.pattern.trim();
            let mut local = props.to_vec();
            local.retain(|prop| prop.name != item);
            let uses = |name: &str| local.iter().any(|prop| match &prop.value {
                Over::Path(path) => path.trim_start_matches('!').trim().split(['.', '[']).next() == Some(name),
                Over::Literal(_) => false,
            });
            let renamed;
            if uses(item) || scope.slot_mentions(item) {
                let mut fresh = format!("__inuit_{item}");
                while scope.source.contains(&fresh) || uses(&fresh) || scope.slot_mentions(&fresh) {
                    fresh.push('_');
                }
                renamed = Prop { name: item.to_string(), value: Over::Path(fresh.clone()), used: false.into() };
                local.push(&renamed);
                block.pattern = fresh;
            }
            block.body = bind_props(&local, block.body, scope)?;
            Ok(Node::For(block))
        }
        // An include inside a component reads its own props from the bindings
        // of the component, so a component passes a prop on to the component
        // it includes. A literal is written back in quotes.
        Node::Include(mut include) => {
            for (_, value) in &mut include.props {
                let Some(path) = expression(value) else { continue };
                *value = scope.forward(props, path, None)?;
            }
            include.slot = bind_props(props, include.slot, scope)?;
            Ok(Node::Include(include))
        }
        node => Ok(node),
    }
}

/// One part of a text: a prop that is a literal becomes the text itself, and
/// one that is a path keeps being read when the screen is drawn.
fn bind_text(props: &[&Prop], expression: String) -> Result<TextPart, LowerError> {
    let Some((_, over)) = over(props, &expression)? else {
        return Ok(TextPart::Expr(expression));
    };
    Ok(match over {
        Over::Literal(text) => TextPart::Literal(text),
        Over::Path(path) => TextPart::Expr(path),
    })
}

// An anchor's href becomes a click action with the same holes as a handler.
fn rewrite_action(props: &[&Prop], action: &mut String) -> Result<(), LowerError> {
    if !action.contains('{') { return Ok(()); }
    let mut rest = action.as_str();
    let mut out = String::with_capacity(action.len());
    while let Some((prefix, after)) = rest.split_once('{') {
        let Some((path, tail)) = after.split_once('}') else { break };
        let mut path = path.to_string();
        rewrite(props, &mut path, "handler")?;
        out.push_str(prefix);
        out.push('{');
        out.push_str(&path);
        out.push('}');
        rest = tail;
    }
    out.push_str(rest);
    *action = out;
    Ok(())
}

/// Rewrites one expression of a component in place. `what` says what the
/// expression fills, for the error that names a literal which cannot fill it.
fn rewrite(props: &[&Prop], expression: &mut String, what: &str) -> Result<(), LowerError> {
    let Some((name, over)) = over(props, expression)? else {
        return Ok(());
    };
    match over {
        Over::Path(path) => *expression = path,
        Over::Literal(_) => {
            return Err(LowerError::Template(format!(
                "include gives the {what} a literal: `{name}`"
            )))
        }
    }
    Ok(())
}

/// A text in quotes with its escapes read, as the value of `title="…"` holds it.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(character) = chars.next() {
        if character == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(character);
        }
    }
    out
}

/// A text written back in quotes with its escapes, as the value of a prop of
/// an include holds it.
fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMPANION: &str = include_str!("../../../examples/companion/CompanionScreen.inui");
    const KEYCAP: &str = include_str!("../../../examples/keycap/keycap.inui");

    fn tree() -> Value {
        serde_json::from_str(&lower_for_inuit(COMPANION).unwrap()).unwrap()
    }

    #[test]
    fn a_picker_option_caption_does_not_hide_an_unsupported_child() {
        for source in [
            "picker bind=mode\n  option\n    \"{caption}\"\n    button @click=\"lost\"\n      \"Go\"",
            "<picker bind=\"mode\"><option>{caption}<button @click=\"lost\">Go</button></option></picker>",
        ] {
            let error = lower_for_inuit(source).unwrap_err();
            assert!(
                error.to_string().contains("button inside option"),
                "{error}"
            );
        }
    }

    #[test]
    fn a_progress_caption_does_not_hide_an_unsupported_child() {
        for source in [
            "progress value=30\n  \"{caption}\"\n  picker bind=mode",
            "<progress value={30} label=\"Transfer\"><picker bind=\"mode\" /></progress>",
        ] {
            let error = lower_for_inuit(source).unwrap_err();
            assert!(error.to_string().contains("picker inside progress"), "{error}");
        }
    }

    #[test]
    fn stack_uses_the_native_direction_and_a_childless_button_shows_its_label() {
        let source = "stack flex-row\n  button label=\"Open\"\n  button label={action}\n";
        let ir: Value = serde_json::from_str(&lower_for_inuit(source).unwrap()).unwrap();
        let stack = &ir["root"][0];
        assert_eq!(stack["axis"], "row");
        assert_eq!(stack["children"][0]["children"][0]["content"], "Open");
        assert_eq!(stack["children"][1]["children"][0]["bind"], "action");
    }

    #[test]
    fn a_button_keeps_what_is_inside_it_and_its_handler() {
        let tree = tree();
        let list = &tree["root"][0];
        assert_eq!(list["kind"], "list");
        assert_eq!(list["style"]["padding"], 20.0);
        let button = &list["children"][0]["children"][4]["itemBody"][0];
        assert_eq!(button["kind"], "button");
        assert_eq!(button["onClick"], "choose:{item.id}");
        let row = &button["children"][0];
        assert_eq!(
            (row["kind"].as_str(), row["axis"].as_str(), row["spacing"].as_f64()),
            (Some("stack"), Some("row"), Some(12.0))
        );
        assert_eq!(row["children"][2]["bind"], "item.tag");
        assert_eq!(row["children"][1]["kind"], "spacer");
    }

    #[test]
    fn a_section_keeps_its_header_and_a_text_its_size() {
        let tree = tree();
        let section = &tree["root"][0]["children"][1];
        assert_eq!(section["kind"], "stack");
        assert_eq!(section["spacing"], 8.0);
        assert_eq!(section["children"][0]["content"], "Activity log");
        assert_eq!(section["children"][0]["style"]["fontSize"], 12.0);
        let title = &tree["root"][0]["children"][0]["children"][0];
        assert_eq!(title["bind"], "title");
        assert_eq!(title["style"]["fontSize"], 20.0);
        assert_eq!(title["style"]["fontWeight"], 600);
        let subtitle = &tree["root"][0]["children"][0]["children"][1];
        assert_eq!(subtitle["style"]["foregroundColor"], "#52525c");
    }

    #[test]
    fn a_plain_container_takes_its_direction_from_its_classes() {
        let tree: Value = serde_json::from_str(&lower_for_inuit(KEYCAP).unwrap()).unwrap();
        let chosen = &tree["root"][0]["thenChildren"][0];
        assert_eq!(chosen["kind"], "stack");
        assert_eq!((chosen["axis"].as_str(), chosen["alignItems"].as_str(), chosen["justifyContent"].as_str()), (Some("row"), Some("center"), Some("center")));
        assert_eq!(chosen["style"]["backgroundColor"], "#e4e4e7");
        assert_eq!(chosen["children"][0]["bind"], "title");
        let column: Value = serde_json::from_str(&lower_for_inuit("div\n  span\n    \"x\"\n").unwrap()).unwrap();
        assert_eq!(column["root"][0]["axis"], "column");
    }

    #[test]
    fn a_picture_keeps_its_file_or_its_binding_and_its_fit() {
        let tree: Value = serde_json::from_str(&lower_for_inuit("img src=\"logo.png\" object-cover\nimg :src=\"{logo}\"\n").unwrap()).unwrap();
        assert_eq!(tree["root"][0]["kind"], "image");
        assert_eq!(tree["root"][0]["src"], "logo.png");
        assert_eq!(tree["root"][0]["style"]["objectFit"], "cover");
        assert_eq!(tree["root"][1]["srcBind"], "logo");
    }

    #[test]
    fn a_field_keeps_its_binding_its_placeholder_and_its_handlers() {
        let tree: Value = serde_json::from_str(&lower_for_inuit("div\n  input bind=query placeholder=\"Search\" @change=\"search\" @input=\"live\"\n  input type=password bind=secret secure\n  textarea bind=notes multiline\n").unwrap()).unwrap();
        let query = &tree["root"][0]["children"][0];
        assert_eq!(query["kind"], "input");
        assert_eq!((query["bind"].as_str(), query["placeholder"].as_str()), (Some("query"), Some("Search")));
        assert_eq!((query["onChange"].as_str(), query["onInput"].as_str()), (Some("search"), Some("live")));
        assert_eq!((query["multiline"].as_bool(), query["secure"].as_bool()), (Some(false), Some(false)));
        let secret = &tree["root"][0]["children"][1];
        assert_eq!((secret["bind"].as_str(), secret["secure"].as_bool()), (Some("secret"), Some(true)));
        let notes = &tree["root"][0]["children"][2];
        assert_eq!((notes["bind"].as_str(), notes["multiline"].as_bool()), (Some("notes"), Some(true)));
    }

    #[test]
    fn a_construct_inuit_cannot_lower_is_refused_by_name() {
        // An include needs the file it is lowered from, so that the component
        // it names can be found beside it.
        let error = lower_for_inuit("include other.crepus\n").unwrap_err();
        assert!(matches!(error, LowerError::Template(_)), "{error}");
        assert!(error.to_string().contains("other.crepus"), "{error}");
    }

    #[test]
    fn a_button_keeps_where_its_classes_put_its_content() {
        let tree: Value = serde_json::from_str(&lower_for_inuit("button justify-center items-end flex-col\n  span\n    \"x\"\n").unwrap()).unwrap();
        let button = &tree["root"][0];
        assert_eq!(button["kind"], "button");
        assert_eq!((button["justifyContent"].as_str(), button["alignItems"].as_str(), button["axis"].as_str()), (Some("center"), Some("end"), Some("column")));
        assert_eq!(button["children"][0]["kind"], "text", "the content stays the button's children");
        let plain: Value = serde_json::from_str(&lower_for_inuit("button bg-white\n  span\n    \"x\"\n").unwrap()).unwrap();
        let button = &plain["root"][0];
        assert!(button.get("justifyContent").is_none() && button.get("alignItems").is_none() && button.get("axis").is_none(), "a button whose classes say nothing about its content gets nothing: {button}");
        assert_eq!(button["style"]["backgroundColor"], "#ffffff");
    }

    #[test]
    fn a_field_keeps_the_colour_its_class_names_for_its_placeholder() {
        let tree: Value = serde_json::from_str(&lower_for_inuit("input bind=query :placeholder=\"{placeholder}\" placeholder:text-[#a6adc8]\ninput bind=q placeholder:text-zinc-400 placeholder:text-red-500\ninput bind=r placeholder:italic\n").unwrap()).unwrap();
        assert_eq!(tree["root"][0]["placeholderColor"], "#a6adc8", "{}", tree["root"][0]);
        assert_eq!(tree["root"][1]["placeholderColor"], "#fb2c36", "the last colour named wins");
        assert!(tree["root"][2].get("placeholderColor").is_none(), "a class that names no colour gives none");
    }

    #[test]
    fn a_button_keeps_the_gap_between_what_it_holds() {
        let tree: Value = serde_json::from_str(&lower_for_inuit("button gap-3 items-center\n  span\n    \"x\"\n  spacer\n").unwrap()).unwrap();
        assert_eq!(tree["root"][0]["spacing"], 12.0, "the gap of a row with the same classes: {}", tree["root"][0]);
        assert_eq!(tree["root"][0]["alignItems"], "center");
    }

    #[test]
    fn nested_text_keeps_bindings_and_restores_the_enclosing_style() {
        let source = r#"p text-xl
  "A"
  span font-mono font-semibold text-zinc-600
    span text-xs
      "{title}"
    "B"
  "C"
"#;
        let tree: Value = serde_json::from_str(&lower_for_inuit(source).unwrap()).unwrap();
        assert_eq!(tree["root"].as_array().unwrap().len(), 1);
        let text = &tree["root"][0];
        assert_eq!(text["kind"], "text");
        assert_eq!(text["style"]["fontSize"], 20.0);
        assert_eq!(text["parts"], json!([
            {"kind":"literal","value":"A","style":{}},
            {"kind":"expr","value":"title","style":{"fontFamily":"mono","fontWeight":600,"foregroundColor":"#52525c","fontSize":12.0}},
            {"kind":"literal","value":"B","style":{"fontFamily":"mono","fontWeight":600,"foregroundColor":"#52525c"}},
            {"kind":"literal","value":"C","style":{}}
        ]));
    }

    #[test]
    fn numeric_font_classes_preserve_nested_styles_and_named_overrides() {
        let source = r#"p font-bold font-[537] wdth-[85] slnt-[-9] opsz-[32] italic tracking-[-0.5px]
  span font-[710] font-medium not-italic tracking-[1.25px] wdth-[76.5]
    "A"
  "B"
"#;
        let tree: Value = serde_json::from_str(&lower_for_inuit(source).unwrap()).unwrap();
        let text = &tree["root"][0];
        let style = &text["style"];
        assert_eq!(style["fontWeight"], 537);
        assert_eq!(style["fontWidth"], 85.0);
        assert_eq!(style["fontSlant"], -9.0);
        assert_eq!(style["fontOpticalSizing"], 32.0);
        assert_eq!(style["italic"], true);
        assert_eq!(style["letterSpacing"], -0.5);
        assert_eq!(text["parts"][0]["style"], json!({
            "fontWeight":500, "italic":false, "letterSpacing":1.25, "fontWidth":76.5
        }));
    }

    #[test]
    fn a_text_keeps_the_family_its_class_names() {
        // Crepuscularity names the family in the style, and Inuit's reader
        // marks the text as monospace from it.
        for (classes, family) in [("font-mono", "mono"), ("font-sans", "sans"), ("font-serif", "serif")] {
            let tree: Value = serde_json::from_str(&lower_for_inuit(&format!("span {classes}\n  \"x\"\n")).unwrap()).unwrap();
            assert_eq!(tree["root"][0]["style"]["fontFamily"], family, "{classes}");
        }
    }

    /// The path of a fixture under `examples/`. The lower reads it from the
    /// disk, so that it can find the files of its components beside it.
    fn example(path: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples").join(path)
    }

    #[test]
    fn quoted_bindings_read_like_unquoted_expressions() {
        let pairing = lower_for_inuit_at(&example("phone/shared/PairingScreen.inui")).unwrap();
        let tree: Value = serde_json::from_str(&pairing).unwrap();
        assert_eq!(tree["root"][0]["children"][0]["children"][7]["disabled"], "pairing");
        for source in [
            r#"input bind="{query}" disabled="{busy}" label="{name}" placeholder="{hint}""#,
            r#"<input bind="{query}" disabled="{busy}" label="{name}" placeholder="{hint}" />"#,
        ] {
            let ir: Value = serde_json::from_str(&lower_for_inuit(source).unwrap()).unwrap();
            let input = &ir["root"][0];
            assert_eq!(input["bind"], "query");
            assert_eq!(input["disabled"], "busy");
            assert_eq!(input["label"], "{name}");
            assert_eq!(input["placeholder"], "{hint}");
        }
    }

    fn items() -> Value {
        let ir = lower_for_inuit_at(&example("includes/components/items.crepus")).unwrap();
        let mut tree: Value = serde_json::from_str(&ir).unwrap();
        tree["root"][0]["itemBody"].take()
    }

    #[test]
    fn component_loop_keeps_caller_paths_and_shadows_its_own_prop() {
        let body = items();
        let inner = &body[0];
        let name = inner["itemName"].as_str().unwrap();
        assert_ne!(name, "row");
        assert_eq!(inner["bind"], "row.details");
        assert_eq!(inner["itemBody"][0]["bind"], "row.title");
        assert_eq!(inner["itemBody"][1]["bind"], format!("{name}.title"));
        assert_eq!(body[1]["bind"], "other.title");
    }

    #[test]
    fn component_handlers_use_the_same_row_as_the_control() {
        let body = items();
        assert_eq!(body[2]["children"][0]["bind"], "row.title");
        assert_eq!(body[2]["onClick"], "choose:{row.id}:{row.title}:{suffix}");
        assert_eq!(body[2]["disabled"], "row.locked");
        assert_eq!(body[3]["bind"], "row.title");
        assert_eq!(body[3]["label"], "{row.name}");
        assert_eq!(body[3]["onInput"], "edit:{row.id}");
        assert_eq!(body[3]["onChange"], "save:{row.id}");
    }

    #[test]
    fn component_images_read_the_source_from_the_caller() {
        let body = items();
        for index in 4..7 {
            assert_eq!(body[index]["srcBind"], "row.avatar");
        }
    }

    #[test]
    fn an_include_names_a_component_beside_the_template_and_fills_its_bindings() {
        let tree: Value =
            serde_json::from_str(&lower_for_inuit_at(&example("includes/sections/garden.crepus")).unwrap()).unwrap();
        let sign = &tree["root"][0]["children"][0];
        assert_eq!(sign["kind"], "stack");
        assert_eq!(sign["children"][0]["children"][0]["content"], "Seedlings");
    }

    #[test]
    fn a_binding_from_a_row_of_a_loop_gives_each_row_its_own_value() {
        let tree: Value =
            serde_json::from_str(&lower_for_inuit_at(&example("includes/components/rows.crepus")).unwrap()).unwrap();
        let row = &tree["root"][0]["children"][0];
        assert_eq!(row["kind"], "forEach");
        let label = &row["itemBody"][0];
        assert_eq!(label["kind"], "stack");
        assert_eq!(label["children"][0]["bind"], "row.key");
    }

    #[test]
    fn a_tag_of_its_own_names_the_component_beside_the_template() {
        let tree: Value =
            serde_json::from_str(&lower_for_inuit_at(&example("includes/components/tags.crepus")).unwrap()).unwrap();
        let label = &tree["root"][0]["children"][0];
        assert_eq!(label["kind"], "stack");
        assert_eq!(label["children"][0]["content"], "A1");
    }

    #[test]
    fn a_tag_without_a_file_beside_the_template_is_passed_on_by_name() {
        let tree: Value =
            serde_json::from_str(&lower_for_inuit("vstack\n  tray-label key=\"A1\"\n").unwrap()).unwrap();
        let label = &tree["root"][0]["children"][0];
        assert_eq!(label["kind"], "tray-label");
        assert_eq!(label["children"], json!([]));
    }

    #[test]
    fn an_include_inside_an_include_is_found_beside_its_own_file() {
        let tree: Value =
            serde_json::from_str(&lower_for_inuit_at(&example("includes/components/outer.crepus")).unwrap()).unwrap();
        // pane.crepus is found beside outer.crepus, and the badge.crepus pane
        // includes is found beside pane.crepus, not beside outer.crepus: the
        // badge lives in inner/ alone. The label reaches it through pane.
        let pane = &tree["root"][0]["children"][0];
        assert_eq!(pane["kind"], "stack");
        let badge = &pane["children"][0];
        assert_eq!(badge["kind"], "stack");
        assert_eq!(badge["children"][0]["content"], "Deep");
    }

    #[test]
    fn a_prop_of_a_component_reaches_the_condition_of_its_if() {
        let tree: Value =
            serde_json::from_str(&lower_for_inuit_at(&example("includes/components/flags.crepus")).unwrap()).unwrap();
        let flag = &tree["root"][0]["children"][0];
        assert_eq!(flag["children"][0]["condition"], "open");
    }

    #[test]
    fn component_literals_match_inline_values_but_never_become_model_paths() {
        let expand = |source: &str| {
            let nodes = crepuscularity_core::parser::parse_template(source).unwrap();
            let scope = Scope { source, dir: Path::new("."), slot: None };
            let props = read_props(&[("caption".into(), "\"Snow\"".into()), ("amount".into(), "\"62\"".into())]);
            let nodes = bind_props(&[&props[0], &props[1]], nodes, &scope)?;
            assert!(props[0].used.get(), "{source}");
            lower_nodes(&nodes, None)
        };
        for source in [
            r#"<img src={caption} alt={caption} />"#,
            r#"image :href={caption} :alt={caption}"#,
            r#"input placeholder={caption} label={caption}"#,
            r#"<section header={caption}><span>Weather</span></section>"#,
            r#"<button aria-label={caption}>Go</button>"#,
            "progress value={amount} max={amount} label={caption}",
            "picker bind=mode\n  option value={amount} label={caption}\n  span value={caption} \"Snow\"",
            "<picker bind=\"mode\"><button value={caption} label={caption} /></picker>",
            "tabs bind=view\n  tab value={amount} label={caption} icon={caption}\n  page value={caption} label={caption}",
            r#"<a href={caption}>Read</a>"#,
            "a :href={caption}\n  \"Read\"",
        ] {
            let inline = lower_for_inuit(&source.replace("{caption}", "\"Snow\"").replace("{amount}", "\"62\"")).unwrap();
            assert_eq!(expand(source).unwrap(), inline, "{source}");
        }
        for source in [
            "input bind={caption}",
            "input :bind={caption}",
            "picker bind={caption}",
            "tabs bind=view disabled={caption}",
            "<button disabled={caption}>Go</button>",
            r#"<a href="/read/{caption}">Read</a>"#,
        ] {
            let message = expand(source).unwrap_err().to_string();
            assert!(message.contains("literal") && message.contains("`caption`"), "{message}");
        }
    }

    #[test]
    fn a_literal_cannot_fill_a_condition() {
        let error = lower_for_inuit_at(&example("includes/components/flags-literal.crepus")).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("condition of an if"), "{message}");
        assert!(message.contains("`on`"), "{message}");
    }

    #[test]
    fn a_circle_of_includes_is_refused_by_name() {
        let error = lower_for_inuit_at(&example("includes/circle-a.crepus")).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("circle"), "{message}");
        assert!(message.contains("circle-a.crepus") && message.contains("circle-b.crepus"), "{message}");
        let error = lower_for_inuit_at(&example("includes/circle-self.crepus")).unwrap_err();
        assert!(error.to_string().contains("circle-self.crepus"), "{error}");
    }
}
