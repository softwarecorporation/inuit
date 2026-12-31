//! Evaluate a display-only template on the host, where Crepus can see the
//! program data. Do not freeze editable paths or handlers into a snapshot.
use crate::{LowerError, inuit, template_context};
use crepuscularity_core::{
    ast::{Binding, BindingOrigin, Element, Node, TextPart},
    context::{TemplateContext, TemplateValue, value_to_str},
    eval::{eval_condition, eval_expr},
    include_paths::resolve_include_path,
    parser::{parse_template, unescape_crepus_text_literal},
};
use serde_json::Value;
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

/// Lower text, containers and scoped branches to one self-contained frame.
/// Call again with new data for the next frame. For live bindings use
/// [`crate::lower_for_inuit`] instead.
pub fn lower_snapshot(source: &str, data: &Value) -> Result<String, LowerError> {
    inuit::lower_nodes(&snapshot_nodes(source, data)?, None)
}

fn snapshot_nodes(source: &str, data: &Value) -> Result<Vec<Node>, LowerError> {
    let nodes = parse_template(source).map_err(template_error)?;
    resolve(&nodes, &template_context(data)?, &HashMap::new(), false)
}

/// A still image supplied by the caller for one exact Crepus source name.
/// The rows contain straight RGBA bytes, one pixel per layout point.
#[derive(serde::Serialize)]
pub struct OfflineSurface<'a> {
    #[serde(skip)]
    pub src: &'a str,
    pub width: u32,
    pub height: u32,
    pub rgba: &'a [u8],
}

/// Like [`lower_snapshot`], but a `webview` embed or island without extra
/// props may show caller-provided pixels. Each selected source needs one
/// exact match. No source is opened, and the picture has no actions or focus.
/// Pass both returned JSON strings (View IR, picture context) to the renderer
/// instead of the original data. Lower again to change the pixels.
pub fn lower_snapshot_with_surfaces(
    source: &str,
    data: &Value,
    surfaces: &[OfflineSurface<'_>],
) -> Result<(String, String), LowerError> {
    let mut nodes = snapshot_nodes(source, data)?;
    let mut by_name = HashMap::new();
    for (index, surface) in surfaces.iter().enumerate() {
        if by_name.insert(surface.src, (index, surface)).is_some() {
            return Err(LowerError::Context(format!(
                "duplicate surface {}",
                surface.src
            )));
        }
    }

    // All loops and bindings have already resolved. Only the chosen branches
    // need pixels, and no model field or loop variable can shadow a picture.
    let mut pictures = BTreeMap::new();
    let mut pending: Vec<_> = nodes.iter_mut().rev().collect();
    while let Some(node) = pending.pop() {
        let embed = match node {
            Node::Element(element) => {
                // These leaves drop their children during ordinary lowering.
                if matches!(element.tag.as_str(), "spacer" | "divider")
                    && !element.children.is_empty()
                {
                    return Err(LowerError::Unsupported(format!(
                        "children of {}",
                        element.tag
                    )));
                }
                pending.extend(element.children.iter_mut().rev());
                continue;
            }
            Node::Embed(embed) if embed.adapter.as_deref() == Some("webview") => embed,
            _ => continue,
        };
        if !embed.props.is_empty() {
            return Err(LowerError::Unsupported(format!(
                "props on embed {}",
                embed.src
            )));
        }
        let Some(&(index, surface)) = by_name.get(embed.src.as_str()) else {
            return Err(LowerError::Context(format!(
                "no offline pixels for webview {}",
                embed.src
            )));
        };
        let (width, height) = (surface.width, surface.height);
        let size = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4));
        if width == 0 || height == 0 || size != Some(surface.rgba.len()) {
            return Err(LowerError::Context(format!(
                "invalid RGBA for {}",
                embed.src
            )));
        }
        let name = format!("surface{index}");
        pictures.insert(name.clone(), surface);
        *node = Node::Element(Element {
            tag: "image".into(),
            id: None,
            classes: vec![
                format!("w-[{width}px]"),
                format!("h-[{height}px]"),
                "shrink-0".into(),
            ],
            bindings: vec![Binding {
                origin: BindingOrigin::Expression,
                prop: "src".into(),
                value: name,
            }],
            conditional_classes: vec![],
            event_handlers: vec![],
            animations: vec![],
            children: vec![],
        });
    }
    let ir = inuit::lower_nodes(&nodes, None)?;
    let context =
        serde_json::to_string(&pictures).map_err(|e| LowerError::Context(e.to_string()))?;
    Ok((ir, context))
}

fn template_error(error: crepuscularity_core::CrepusError) -> LowerError {
    LowerError::Template(error.to_string())
}

fn include_error(path: &Path, mut error: LowerError) -> LowerError {
    let message = match &mut error {
        LowerError::Template(message)
        | LowerError::Unsupported(message)
        | LowerError::Context(message) => message,
    };
    *message = format!("{}: {message}", path.display());
    error
}

fn display_element(element: &Element) -> bool {
    element.bindings.is_empty()
        && element.event_handlers.is_empty()
        && element.conditional_classes.is_empty()
        && element.animations.is_empty()
        && !element.classes.iter().any(|class| class.contains('{'))
        && (inuit::TEXT_TAGS.contains(&element.tag.as_str()) || matches!(element.tag.as_str(),
            "div" | "stack" | "view" | "group" | "section" | "list" | "scroll" | "vstack"
            | "hstack" | "zstack" | "divider" | "spacer" | "slot"))
}

struct DisplayFile {
    path: PathBuf,
    body: Vec<Node>,
    checked: Checked,
}

type Files = HashMap<PathBuf, Rc<DisplayFile>>;

struct Checked {
    slot: bool,
    depth: usize,
    props: HashSet<String>,
}

// Crepus exposes expressions as strings. Count variable roots on either side
// of operators, never quoted text, member names or loop-local variables.
fn collect_props(mut expr: &str, locals: &[&str], props: &mut HashSet<String>) {
    let mut member = false;
    while let Some(first) = expr.chars().next() {
        match first {
            '"' | '\'' => {
                let mut chars = expr[1..].chars();
                while let Some(c) = chars.next() {
                    if c == '\\' {
                        chars.next();
                    } else if c == first {
                        break;
                    }
                }
                expr = chars.as_str();
            }
            'a'..='z' | 'A'..='Z' | '_' | '0'..='9' => {
                let end = expr
                    .bytes()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_')
                    .count();
                let word = &expr[..end];
                if !member
                    && !first.is_ascii_digit()
                    && !locals.contains(&word)
                    && !matches!(word, "true" | "false" | "none" | "None" | "null" | "Null")
                {
                    props.insert(word.to_owned());
                }
                expr = &expr[end..];
            }
            _ => expr = &expr[first.len_utf8()..],
        }
        member = first == '.';
        expr = expr.trim_start();
    }
}

// Check even dormant arms and slot fallbacks. Resolve only the parsed files
// checked here, so a file cannot change between validation and evaluation.
fn check_file(
    nodes: &[Node],
    open: &mut Vec<(PathBuf, Option<String>)>,
    files: &mut Files,
) -> Result<Checked, LowerError> {
    let dir = open
        .last()
        .and_then(|(file, _)| file.parent())
        .ok_or_else(|| LowerError::Template("missing include directory".into()))?
        .to_owned();
    let mut pending: Vec<_> = nodes.iter().map(|node| (node, 0)).collect();
    let mut locals = Vec::new();
    let mut checked = Checked {
        slot: false,
        depth: 1,
        props: HashSet::new(),
    };
    while let Some((node, level)) = pending.pop() {
        locals.truncate(level);
        let mut read = |expr: &str| {
            if open.len() > 1 {
                collect_props(expr, &locals, &mut checked.props);
            }
        };
        match node {
            Node::Include(include) => {
                for (_, expr) in &include.props {
                    read(expr);
                }
                let path =
                    resolve_include_path(Some(&dir), &include.path).map_err(template_error)?;
                inuit::check_include(open, &path, None)?;
                let file = if let Some(file) = files.get(&path) {
                    inuit::check_include_depth(open.len() + file.checked.depth)?;
                    Rc::clone(file)
                } else {
                    let source = std::fs::read_to_string(&path).map_err(|e| {
                        LowerError::Template(format!("include {}: {e}", path.display()))
                    })?;
                    let body = parse_template(&source)
                        .map_err(|e| LowerError::Template(format!("{}: {e}", path.display())))?;
                    open.push((path.clone(), None));
                    let result = check_file(&body, open, files);
                    open.pop();
                    let checked = result.map_err(|error| include_error(&path, error))?;
                    let file = Rc::new(DisplayFile {
                        path: path.clone(),
                        body,
                        checked,
                    });
                    files.insert(path, Rc::clone(&file));
                    file
                };
                if let Some((name, _)) = include
                    .props
                    .iter()
                    .find(|(name, _)| !file.checked.props.contains(name))
                {
                    return Err(LowerError::Template(format!(
                        "{}: unknown prop `{name}`",
                        include.path
                    )));
                }
                if file.checked.slot == include.slot.is_empty() {
                    return Err(LowerError::Unsupported(format!(
                        "include {} slot mismatch",
                        include.path
                    )));
                }
                checked.depth = checked.depth.max(1 + file.checked.depth);
                // Resolution uses the authored path, including any symlink alias.
                let authored = dir.join(&include.path);
                if authored != file.path {
                    files.insert(authored, file);
                }
                pending.extend(include.slot.iter().map(|node| (node, level)));
            }
            Node::Element(element) => {
                if !display_element(element)
                    || element.tag == "a"
                    || element.classes.iter().any(|c| c.contains('='))
                {
                    return Err(LowerError::Unsupported(format!(
                        "{} in a display snapshot or include",
                        element.tag
                    )));
                }
                if element.tag == "slot" {
                    if open.len() == 1 || element.id.is_some() || !element.classes.is_empty() {
                        return Err(LowerError::Unsupported("invalid display slot".into()));
                    }
                    checked.slot = true;
                }
                pending.extend(element.children.iter().map(|node| (node, level)));
            }
            Node::For(block) => {
                read(&block.iterator);
                locals.push(block.pattern.as_str());
                pending.extend(block.body.iter().map(|node| (node, level + 1)));
            }
            Node::If(block) => {
                read(&block.condition);
                pending.extend(
                    block
                        .then_children
                        .iter()
                        .chain(block.else_children.iter().flatten())
                        .map(|node| (node, level)),
                );
            }
            Node::Match(block) => {
                read(&block.expr);
                pending.extend(
                    block
                        .arms
                        .iter()
                        .flat_map(|arm| &arm.body)
                        .map(|node| (node, level)),
                );
            }
            Node::LetDecl(_) if open.len() > 1 => {
                return Err(LowerError::Unsupported(
                    "declaration in an included file".into(),
                ));
            }
            Node::RawHtml(_) | Node::Embed(_) => {
                return Err(LowerError::Unsupported(
                    "embedded content in a display snapshot".into(),
                ));
            }
            Node::Text(parts) => {
                for part in parts {
                    if let TextPart::Expr(expr) = part {
                        read(expr);
                    }
                }
            }
            Node::RawText(expr) => read(expr),
            Node::LetDecl(_) => {}
        }
    }
    Ok(checked)
}

pub(crate) fn file_frame(nodes: &[Node], data: &Value, file: PathBuf) -> Result<String, LowerError> {
    let mut files = HashMap::new();
    let mut scope = template_context(data)?;
    scope.base_dir = file.parent().map(PathBuf::from);
    check_file(nodes, &mut vec![(file, None)], &mut files)?;
    inuit::lower_nodes(&resolve(nodes, &scope, &files, false)?, None)
}

fn resolve(
    nodes: &[Node],
    parent: &TemplateContext,
    files: &Files,
    inline: bool,
) -> Result<Vec<Node>, LowerError> {
    let mut scope = Cow::Borrowed(parent);
    let mut out = Vec::new();
    for node in nodes {
        let eval = |expr: &str| eval_expr(expr, &scope).map_err(template_error);
        match node {
            Node::LetDecl(decl) => {
                if !decl.is_default || !scope.vars.contains_key(&decl.name) {
                    let value = eval(&decl.expr)?;
                    scope.to_mut().set(&decl.name, value);
                }
            }
            Node::For(block) => {
                let rows = match eval(&block.iterator)? {
                    TemplateValue::List(rows) => rows,
                    TemplateValue::Null => continue,
                    _ => {
                        return Err(LowerError::Context(format!(
                            "expected a list for {}",
                            block.iterator
                        )));
                    }
                };
                for row in rows {
                    let child =
                        scope.child_with_vars([(block.pattern.clone(), TemplateValue::Scope(row))]);
                    out.extend(resolve(&block.body, &child, files, inline)?);
                }
            }
            Node::If(block) => {
                let branch = if eval_condition(&block.condition, &scope).map_err(template_error)? {
                    &block.then_children[..]
                } else {
                    block.else_children.as_deref().unwrap_or_default()
                };
                out.extend(resolve(branch, &scope, files, inline)?);
            }
            Node::Match(block) => {
                let subject = value_to_str(&eval(&block.expr)?);
                let selected = block.arms.iter().find(|arm| {
                    let pattern = arm.pattern.trim();
                    if let Some(quoted) =
                        pattern.strip_prefix('"').and_then(|p| p.strip_suffix('"'))
                    {
                        subject == unescape_crepus_text_literal(quoted)
                    } else {
                        pattern == "_" || subject == pattern
                    }
                });
                // Native gives even an unmatched subject an empty column.
                let body = selected.map_or(&[][..], |arm| arm.body.as_slice());
                out.push(Node::Element(crepuscularity_core::ast::Element {
                    tag: "div".into(),
                    id: None,
                    classes: vec![],
                    conditional_classes: vec![],
                    event_handlers: vec![],
                    bindings: vec![],
                    animations: vec![],
                    children: resolve(body, &scope, files, false)?,
                }));
            }
            Node::Text(parts) => {
                let mut text = String::new();
                for part in parts {
                    match part {
                        TextPart::Literal(s) => text.push_str(s),
                        TextPart::Expr(expr) => text.push_str(&value_to_str(&eval(expr)?)),
                    }
                }
                out.push(Node::Text(vec![TextPart::Literal(text)]));
            }
            Node::RawText(expr) => out.push(Node::Text(vec![TextPart::Literal(value_to_str(
                &eval(expr)?,
            ))])),
            Node::Element(element) if element.tag == "slot" => {
                let (children, caller) = scope.slot.as_ref().ok_or_else(|| LowerError::Unsupported("missing display slot".into()))?;
                out.extend(resolve(children, caller, files, inline)?);
            }
            Node::Element(element) => {
                if !display_element(element) {
                    return Err(LowerError::Unsupported(format!(
                        "{} or its attributes in a display snapshot",
                        element.tag
                    )));
                }
                let mut resolved = element.clone();
                // Resolve turns raw expressions into literals. Keep the native
                // container before that distinction disappears. A text parent
                // consumes its spans as inline parts, not separate containers.
                if element.tag == "stack"
                    || (!inline && element.tag != "a"
                        && inuit::TEXT_TAGS.contains(&element.tag.as_str())
                        && matches!(element.children.as_slice(), [Node::RawText(_)]))
                {
                    resolved.tag = "div".into();
                }
                let text_parent = inuit::TEXT_TAGS.contains(&resolved.tag.as_str());
                resolved.children = resolve(&element.children, &scope, files, text_parent)?;
                out.push(Node::Element(resolved));
            }
            Node::Include(include) => {
                let path = scope.base_dir.as_ref().map(|dir| dir.join(&include.path));
                let file = path.as_ref().and_then(|path| files.get(path))
                    .ok_or_else(|| LowerError::Unsupported("include in a display snapshot".into()))?;
                let mut child = TemplateContext::new();
                child.base_dir = file.path.parent().map(PathBuf::from);
                for (key, expr) in &include.props {
                    child.set(key, eval(expr)?);
                }
                if !include.slot.is_empty() {
                    child.slot = Some((include.slot.clone(), Arc::new(scope.as_ref().clone())));
                }
                out.extend(
                    resolve(&file.body, &child, files, inline)
                        .map_err(|error| include_error(&file.path, error))?,
                );
            }
            Node::RawHtml(_) | Node::Embed(_) => out.push(node.clone()),
        }
    }
    Ok(out)
}
