//! A host-side reader for pure function components. A render produces a
//! complete snapshot, never an instruction to evaluate JavaScript later.
mod parser;
pub use parser::{lower_html, lower_svelte};

use crate::{LowerError, inuit};
use crepuscularity_core::ast::{Binding, BindingOrigin, Element, EventHandler, Node, TextPart};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

const LIMIT: usize = 48;
type Result<T> = std::result::Result<T, LowerError>;
type Props = Map<String, Value>;
type Fields<'a> = Vec<(Option<&'a str>, Expr<'a>)>;

/// A parsed JSX or TSX module, reusable across program state changes.
pub struct ReactScreen<'a> {
    source: &'a str,
    components: HashMap<&'a str, (Params<'a>, Jsx<'a>)>,
    entry: &'a str,
}

enum Params<'a> {
    All(&'a str),
    Fields(Vec<&'a str>),
}
enum Expr<'a> {
    Literal(Value),
    Path(usize, &'a str),
    Object(usize, Fields<'a>),
}
struct Jsx<'a> {
    at: usize,
    tag: &'a str,
    props: Fields<'a>,
    children: Vec<Child<'a>>,
}
enum Child<'a> {
    Text(String),
    Binding(usize, &'a str),
    Element(Jsx<'a>),
    If(usize, &'a str, Jsx<'a>),
    Map(usize, &'a str, &'a str, Jsx<'a>),
}

fn error(source: &str, at: usize, what: impl std::fmt::Display) -> LowerError {
    let prefix = &source[..at];
    let line = prefix.bytes().filter(|b| *b == b'\n').count() + 1;
    let column = prefix
        .rsplit('\n')
        .next()
        .unwrap_or_default()
        .chars()
        .count()
        + 1;
    LowerError::Template(format!("{line}:{column}: unsupported {what}"))
}

/// Lower the default component with the fields of `context` as props.
pub fn lower_react(source: &str, context: &Value) -> Result<String> {
    ReactScreen::parse(source)?.render(context)
}

/// Lower a React component with declarative TypeScript annotations.
pub fn lower_tsx(source: &str, context: &Value) -> Result<String> {
    ReactScreen::parse_tsx(source)?.render(context)
}

struct Scope<'a> {
    source: &'a str,
    vars: HashMap<&'a str, &'a Value>,
    declared: &'a [&'a str],
    slot: Option<&'a str>,
    children: &'a [Node],
}

impl<'a> Scope<'a> {
    fn get(&self, at: usize, path: &str) -> Result<&Value> {
        let mut parts = path.split('.');
        let mut value = self.vars.get(parts.next().unwrap_or_default()).copied();
        for field in parts {
            value = value.and_then(|v| v.get(field));
        }
        value.ok_or_else(|| error(self.source, at, format!("unbound path {path}")))
    }

    fn props(&self, at: usize, fields: &Fields<'a>) -> Result<(Props, Option<(usize, &'a str)>)> {
        let mut props = Props::new();
        let mut child_site = None;
        for (name, expr) in fields {
            let value = match expr {
                Expr::Literal(v) => v.clone(),
                Expr::Path(at, path) => self.get(*at, path)?.clone(),
                Expr::Object(at, fields) => Value::Object(self.props(*at, fields)?.0),
            };
            match (name, value) {
                (Some(name), value) => {
                    if *name == "children" {
                        child_site = match expr {
                            Expr::Path(at, path) => Some((*at, *path)),
                            _ => None,
                        };
                    }
                    props.insert((*name).into(), value);
                }
                (None, Value::Object(values)) => {
                    if values.contains_key("children") {
                        child_site = None;
                    }
                    props.extend(values);
                }
                // A spread of null or false contributes nothing, as in React,
                // so an optional object can hold no props.
                (None, Value::Null) | (None, Value::Bool(false)) => (),
                _ => return Err(error(self.source, at, "spread of a non-object")),
            }
        }
        Ok((props, child_site))
    }
}

impl ReactScreen<'_> {
    /// Resolve every binding for one snapshot and return Inuit View IR.
    pub fn render(&self, context: &Value) -> Result<String> {
        if !context.is_object() {
            return Err(LowerError::Context(
                "expected an object of React props".into(),
            ));
        }
        let nodes = self.component(self.entry, context, &[], 0)?;
        inuit::lower_nodes(&nodes, None)
    }

    fn component(
        &self,
        name: &str,
        props: &Value,
        children: &[Node],
        depth: usize,
    ) -> Result<Vec<Node>> {
        let (params, body) = &self.components[name];
        let mut vars = HashMap::new();
        let slot_name;
        let declared: &[&str];
        let slot = match params {
            Params::All(param) => {
                vars.insert(*param, props);
                slot_name = format!("{param}.children");
                declared = std::slice::from_ref(param);
                Some(slot_name.as_str())
            }
            Params::Fields(names) => {
                for &name in names {
                    if let Some(value) = props.get(name) {
                        vars.insert(name, value);
                    }
                }
                declared = names.as_slice();
                names.contains(&"children").then_some("children")
            }
        };
        self.expand(
            body,
            &Scope {
                source: self.source,
                vars,
                declared,
                slot: slot.filter(|_| props.get("children").is_none()),
                children,
            },
            depth,
        )
    }

    fn expand(&self, jsx: &Jsx, scope: &Scope, depth: usize) -> Result<Vec<Node>> {
        let fail = |what: &str| error(self.source, jsx.at, what);
        if depth > LIMIT {
            return Err(fail(&format!("recursive or deeply nested {}", jsx.tag)));
        }
        // An explicit fragment is a name, so a component, a declared
        // parameter or a map row called React shadows it and nothing can
        // stand in for the tag. The lexical check precedes props and
        // children, which a broken name would never reach.
        if jsx.tag == "React.Fragment"
            && (self.components.contains_key("React")
                || scope.declared.contains(&"React")
                || scope.vars.contains_key("React"))
        {
            return Err(fail("React.Fragment shadowed by React"));
        }
        let (mut props, prop_site) = scope.props(jsx.at, &jsx.props)?;
        let (child_at, child_path) = prop_site.unwrap_or((jsx.at, "children"));
        let key = props.remove("key");
        let mut children = Vec::new();
        for child in &jsx.children {
            match child {
                Child::Text(s) => children.push(text(s.clone())),
                Child::Binding(_, path) if Some(*path) == scope.slot => {
                    children.extend_from_slice(scope.children)
                }
                Child::Binding(at, path) => {
                    if !scalar_child(scope.get(*at, path)?, &mut children) {
                        return Err(error(self.source, *at, format!("non-scalar child {path}")));
                    }
                }
                Child::Element(body) => children.extend(self.expand(body, scope, depth + 1)?),
                Child::If(at, path, body) => match scope.get(*at, path)? {
                    Value::Bool(true) => children.extend(self.expand(body, scope, depth + 1)?),
                    Value::Bool(false) => (),
                    _ => {
                        return Err(error(
                            self.source,
                            *at,
                            format!("non-boolean condition {path}"),
                        ));
                    }
                },
                Child::Map(at, path, item, body) => {
                    let rows = scope
                        .get(*at, path)?
                        .as_array()
                        .ok_or_else(|| error(self.source, *at, format!("non-array {path}.map")))?;
                    let mut row = Scope {
                        vars: scope.vars.clone(),
                        slot: scope
                            .slot
                            .filter(|path| path.split('.').next() != Some(*item)),
                        ..*scope
                    };
                    for value in rows {
                        row.vars.insert(item, value);
                        children.extend(self.expand(body, &row, depth + 1)?);
                    }
                }
            }
        }
        let mut ids = HashSet::new();
        for child in &children {
            if let Node::Element(e) = child
                && let Some(id) = &e.id
                && !ids.insert(id)
            {
                return Err(fail(&format!("duplicate sibling key {id}")));
            }
        }
        let mut nodes = if jsx.tag == "React.Fragment" {
            // Fragments take no props but children, as in React: the prop
            // renders where the fragment stands and any other prop is refused.
            let child = props.remove("children");
            if let Some(name) = props.keys().next() {
                return Err(fail(&format!("React.Fragment prop {name}")));
            }
            if jsx.children.is_empty()
                && let Some(value) = child
            {
                child_prop(self.source, child_at, child_path, &value, &mut children)?;
            }
            children
        } else if jsx.tag.is_empty() {
            children
        } else if self.components.contains_key(jsx.tag) {
            // A false conditional is still a nested child, even with no nodes.
            if !jsx.children.is_empty() {
                props.remove("children");
            }
            self.component(jsx.tag, &Value::Object(props), &children, depth + 1)?
        } else {
            // JSX children replace a children prop, as the render call's
            // argument does in React. With no JSX children a host renders
            // the prop's scalars under the one child convention, as a
            // fragment and a component body do.
            if !jsx.children.is_empty() {
                props.remove("children");
            } else if let Some(value) = props.remove("children") {
                child_prop(self.source, child_at, child_path, &value, &mut children)?;
            }
            vec![Node::Element(
                host(jsx.tag, props, vec![], children).map_err(|why| fail(&why))?,
            )]
        };
        if let Some(key) = key {
            let [Node::Element(root)] = nodes.as_mut_slice() else {
                return Err(fail("key requires a single host root"));
            };
            let id = match key {
                Value::String(s) => s,
                Value::Number(n) if n.is_f64() => safe_integer(&n)
                    .ok_or_else(|| fail(&format!("expected a safe integer key, got {n}")))?
                    .to_string(),
                Value::Number(n) => n.to_string(),
                _ => return Err(fail("key must be a string or number")),
            };
            if !valid_id(&id) || root.id.as_ref().is_some_and(|old| *old != id) {
                return Err(fail(&format!("invalid or conflicting key {id}")));
            }
            root.id = Some(id);
        }
        Ok(nodes)
    }
}

fn text(s: String) -> Node {
    Node::Text(vec![TextPart::Literal(s)])
}

/// The one child convention, shared by the binding, fragment and
/// children-prop paths: a string or a number renders as text, a boolean or
/// null renders nothing, and an array or object is refused. Appends where
/// the child stands and reports whether the value was scalar, so a list of
/// bindings never builds a temporary node list per scalar.
fn scalar_child(value: &Value, children: &mut Vec<Node>) -> bool {
    match value {
        Value::String(s) => {
            children.push(text(s.clone()));
            true
        }
        Value::Number(n) => {
            children.push(text(number_text(n)));
            true
        }
        Value::Bool(_) | Value::Null => true,
        _ => false,
    }
}

/// A `children` prop renders where the tag stands under the one child
/// convention; anything but a scalar is refused where the prop stands. The
/// site is the winning supplier: a direct attribute's expression, or the
/// tag when the prop arrived through a spread or was overwritten by one.
fn child_prop(
    source: &str,
    at: usize,
    path: &str,
    value: &Value,
    children: &mut Vec<Node>,
) -> Result<()> {
    if scalar_child(value, children) {
        Ok(())
    } else {
        Err(error(source, at, format!("non-scalar child {path}")))
    }
}

fn safe_integer(n: &serde_json::Number) -> Option<i64> {
    let value = n.as_f64()?;
    (value.fract() == 0.0 && value.abs() <= 9_007_199_254_740_991.0).then_some(value as i64)
}

fn number_text(n: &serde_json::Number) -> String {
    let mut s = n.to_string();
    if !n.is_f64() {
        return s;
    }
    // Keep the JSON formatter's shortest, ties-to-even digits. JavaScript
    // switches to exponent notation only below 1e-6 and at 1e21.
    if s == "-0.0" {
        return "0".into();
    }
    if s.ends_with(".0") {
        s.truncate(s.len() - 2);
    } else if let Some((mantissa, exponent)) = s.split_once('e')
        && let Ok(exp @ -6..=20) = exponent.parse::<i32>()
    {
        let sign = usize::from(s.starts_with('-'));
        s.truncate(mantissa.len());
        s.retain(|c| c != '.');
        if exp < 0 {
            s.insert_str(sign, &"0.00000"[..1 + (-exp) as usize]);
        } else {
            let point = sign + 1 + exp as usize;
            s.extend(std::iter::repeat_n('0', point.saturating_sub(s.len())));
            if point < s.len() {
                s.insert(point, '.');
            }
        }
    }
    s
}

fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
}

fn attribute(tag: &str, name: &str) -> bool {
    match name {
        "role" | "aria-label" | "aria-invalid" => true,
        "href" => matches!(tag, "a" | "img" | "image"),
        "src" | "alt" => matches!(tag, "img" | "image"),
        "for" => tag == "label",
        "disabled" => matches!(tag, "input" | "textarea" | "button"),
        "required" | "name" | "value" | "placeholder" => matches!(tag, "input" | "textarea"),
        "type" | "min" | "max" | "step" => tag == "input",
        _ => false,
    }
}

fn literal(tag: &str, name: &str, value: Value) -> std::result::Result<String, String> {
    let invalid = || format!("{tag} prop {name}");
    if matches!(name, "required" | "disabled" | "aria-invalid") {
        return match value {
            Value::Bool(b) => Ok(b.to_string()),
            Value::String(s)
                if name == "aria-invalid" && matches!(s.as_str(), "true" | "false") =>
            {
                Ok(s)
            }
            _ => Err(invalid()),
        };
    }
    let mut text = match value {
        Value::String(s) => s,
        Value::Number(n) if matches!(name, "value" | "min" | "max" | "step") => number_text(&n),
        _ => return Err(invalid()),
    };
    if matches!(tag, "image" | "img") && matches!(name, "href" | "src") {
        return Ok(text);
    }
    if name == "type" {
        text.make_ascii_lowercase();
    }
    if text.contains(['{', '}']) {
        return Err(invalid());
    }
    Ok(Value::String(text).to_string())
}

fn host(
    tag: &str,
    mut props: Props,
    bindings: Vec<Binding>,
    mut children: Vec<Node>,
) -> std::result::Result<Element, String> {
    let is_text = inuit::TEXT_TAGS.contains(&tag);
    if !is_text
        && !matches!(
            tag,
            "div"
                | "main"
                | "header"
                | "footer"
                | "article"
                | "aside"
                | "nav"
                | "form"
                | "hr"
                | "br"
                | "view"
                | "group"
                | "section"
                | "list"
                | "scroll"
                | "hstack"
                | "vstack"
                | "zstack"
                | "button"
                | "image"
                | "img"
                | "input"
                | "textarea"
        )
    {
        return Err(format!("tag or component {tag}"));
    }
    if tag == "textarea" && !children.is_empty() {
        let mut text = String::new();
        for child in children.drain(..) {
            let Node::Text(parts) = child else {
                return Err("non-text textarea child".into());
            };
            for part in parts {
                let TextPart::Literal(s) = part else {
                    return Err("use value for a bound textarea".into());
                };
                text.push_str(&s);
            }
        }
        if props.insert("value".into(), Value::String(text)).is_some() {
            return Err("textarea value and children".into());
        }
    }
    if matches!(tag, "br" | "hr" | "input" | "image" | "img") && !children.is_empty() {
        return Err(format!("children of {tag}"));
    }
    if is_text {
        for child in &children {
            let Node::Element(inner) = child else {
                continue;
            };
            if inner.tag != "br" && !inuit::TEXT_TAGS.contains(&inner.tag.as_str()) {
                return Err(format!("non-text child of {tag}"));
            }
            if inner.id.is_some()
                || (inner.tag == "br" && !inner.classes.is_empty())
                || inner
                    .bindings
                    .iter()
                    .any(|b| inner.tag != "a" || !matches!(b.prop.as_str(), "href" | "aria-label"))
            {
                return Err(format!("metadata on inline {}", inner.tag));
            }
        }
    }
    if tag == "label"
        && let Some(target) = props.remove("htmlFor")
        && props.insert("for".into(), target).is_some()
    {
        return Err("both for and htmlFor".into());
    }
    if bindings
        .iter()
        .filter(|b| matches!(b.prop.as_str(), "value" | "bind"))
        .count()
        + usize::from(props.contains_key("value"))
        > 1
    {
        return Err("conflicting field values".into());
    }
    let mut element = Element {
        tag: tag.into(),
        id: None,
        classes: vec![],
        conditional_classes: vec![],
        event_handlers: vec![],
        bindings,
        animations: vec![],
        children,
    };
    let style = props.remove("style");
    for (name, value) in props {
        match (name.as_str(), value) {
            ("id", Value::String(id)) if valid_id(&id) => element.id = Some(id),
            (key, value) if attribute(tag, key) => {
                element.bindings.push(Binding {
                    origin: BindingOrigin::Literal,
                    value: literal(tag, key, value)?,
                    prop: name,
                });
            }
            ("className", Value::String(classes))
                if !classes.contains(['\n', '\r', '{', '}', '"', '\'', '=']) =>
            {
                element
                    .classes
                    .extend(classes.split_whitespace().map(str::to_owned))
            }
            ("onClick", Value::String(handler))
                if matches!(tag, "button" | "a") && valid_id(&handler) =>
            {
                element.event_handlers.push(EventHandler {
                    event: "click".into(),
                    handler,
                    modifiers: vec![],
                    model_before_listener: None,
                })
            }
            _ => return Err(format!("{tag} prop {name}")),
        }
    }
    if let Some(style) = style {
        let Value::Object(fields) = style else {
            return Err("style must be an object".into());
        };
        for (name, mut value) in fields {
            if let Value::Number(n) = &value
                && n.is_f64()
                && let Some(integer) = safe_integer(n)
            {
                value = Value::from(integer);
            }
            let class = match name.as_str() {
                "fontWeight" if value.as_u64().is_some_and(|w| (1..=1000).contains(&w)) => {
                    format!("font-[{value}]")
                }
                "fontWidth" if value.is_number() => format!("wdth-[{value}]"),
                "fontSlant" if value.is_number() => format!("slnt-[{value}]"),
                "fontOpticalSizing" if value.is_number() => format!("opsz-[{value}]"),
                "letterSpacing" if value.is_number() => format!("tracking-[{value}px]"),
                "fontStyle" if value == "italic" => "italic".into(),
                "fontStyle" if value == "normal" => "not-italic".into(),
                "width" | "height" | "minWidth" | "maxWidth" | "minHeight" | "maxHeight"
                | "padding" | "borderRadius" | "fontSize"
                    if value.is_u64() =>
                {
                    let prefix = match name.as_str() {
                        "width" => "w",
                        "height" => "h",
                        "minWidth" => "min-w",
                        "maxWidth" => "max-w",
                        "minHeight" => "min-h",
                        "maxHeight" => "max-h",
                        "padding" => "p",
                        "borderRadius" => "rounded",
                        _ => "text",
                    };
                    format!("{prefix}-[{value}px]")
                }
                "color" | "backgroundColor"
                    if value.as_str().is_some_and(|s| {
                        s.len() == 7
                            && s.starts_with('#')
                            && s[1..].bytes().all(|c| c.is_ascii_hexdigit())
                    }) =>
                {
                    let prefix = if name == "color" { "text" } else { "bg" };
                    format!("{prefix}-[{}]", value.as_str().unwrap_or_default())
                }
                _ => return Err(format!("style {name}: {value}")),
            };
            element.classes.push(class);
        }
    }
    Ok(element)
}
