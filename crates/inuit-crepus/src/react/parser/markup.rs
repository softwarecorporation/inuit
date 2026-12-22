//! Parse markup into native nodes, not into a string to be parsed a second time.
use super::*;
use crepuscularity_core::ast::{Binding, BindingOrigin, IfBlock};

/// Lower an HTML fragment or a document with an explicit body.
pub fn lower_html(source: &str) -> Result<String> {
    let mut r = Reader {
        source,
        rest: source,
    };
    let doctype = r.eat("<!doctype html>") || r.eat("<!DOCTYPE html>");
    let document = r.eat("<html");
    if document {
        if r.eat("lang") {
            r.need("=")?;
            r.quoted()?;
        }
        r.need(">")?;
        if r.eat("<head>") {
            while !r.eat("</head>") {
                if r.eat("<title>") {
                    let end = r.rest.find('<').ok_or_else(|| r.unexpected("</title>"))?;
                    r.rest = &r.rest[end..];
                    r.need("</title>")?;
                } else {
                    r.need("<meta")?;
                    r.need("charset")?;
                    r.need("=")?;
                    if !r
                        .quoted()?
                        .as_str()
                        .is_some_and(|s| s.eq_ignore_ascii_case("utf-8"))
                    {
                        return Err(r.unexpected("UTF-8"));
                    }
                    r.eat("/");
                    r.need(">")?;
                }
            }
        }
    } else if doctype {
        return Err(r.unexpected("<html>"));
    }
    let nodes = if document {
        r.need("<body")?;
        let body = r.markup_element("body", false, 0)?;
        r.need("</html>")?;
        if body.classes.is_empty() && body.id.is_none() && body.bindings.is_empty() {
            body.children
        } else {
            vec![Node::Element(body)]
        }
    } else {
        r.markup(false, 0)?
    };
    r.finish_markup(nodes)
}

/// Keep Svelte paths, input bindings and branches in the IR for each frame.
pub fn lower_svelte(source: &str) -> Result<String> {
    let mut r = Reader {
        source,
        rest: source,
    };
    if r.eat("<script") {
        let typed = r.eat("lang");
        if typed {
            r.need("=")?;
            if r.quoted()? != "ts" {
                return Err(r.unexpected("lang=\"ts\""));
            }
        }
        r.need(">")?;
        while !r.eat("</script>") {
            r.need("export")?;
            r.need("let")?;
            r.name()?;
            if typed && r.eat(":") {
                r.annotation(0)?;
            }
            r.eat(";");
        }
    }
    let nodes = r.markup(true, 0)?;
    r.finish_markup(nodes)
}

impl Reader<'_> {
    fn finish_markup(&mut self, nodes: Vec<Node>) -> Result<String> {
        self.space();
        if !self.rest.is_empty() || nodes.is_empty() {
            return Err(self.unexpected("complete screen"));
        }
        inuit::lower_nodes(&nodes, None)
    }

    fn markup(&mut self, svelte: bool, depth: usize) -> Result<Vec<Node>> {
        if depth > LIMIT {
            return Err(self.unexpected("shallower markup"));
        }
        let mut nodes = Vec::new();
        while !self.rest.is_empty() && !self.rest.starts_with("</") {
            if svelte && (self.rest.starts_with("{:else}") || self.rest.starts_with("{/if}")) {
                break;
            }
            if self.rest.starts_with("<!--") {
                let (_, rest) = self.rest[4..]
                    .split_once("-->")
                    .ok_or_else(|| self.unexpected("-->"))?;
                self.rest = rest;
            } else if self.rest.starts_with('<') {
                self.rest = &self.rest[1..];
                let tag = self.name()?;
                if tag == "body" {
                    return Err(self.unexpected("body only in an HTML document"));
                }
                nodes.push(Node::Element(self.markup_element(tag, svelte, depth)?));
            } else if svelte && self.rest.starts_with('{') {
                self.rest = &self.rest[1..];
                if self.eat("#if") {
                    let condition = self.path()?.to_owned();
                    self.need("}")?;
                    let then_children = self.markup(true, depth + 1)?;
                    let else_children = if self.eat("{:else}") {
                        Some(self.markup(true, depth + 1)?)
                    } else {
                        None
                    };
                    self.need("{/if}")?;
                    nodes.push(Node::If(IfBlock {
                        condition,
                        then_children,
                        else_children,
                    }));
                } else {
                    let path = self.path()?;
                    self.need("}")?;
                    nodes.push(Node::Text(vec![TextPart::Expr(path.into())]));
                }
            } else {
                let end = self
                    .rest
                    .find(|c| c == '<' || (svelte && c == '{'))
                    .unwrap_or(self.rest.len());
                let (literal, rest) = self.rest.split_at(end);
                if !literal.trim().is_empty() || !literal.contains('\n') && depth > 0 {
                    let mut decoded = String::new();
                    let mut parts = literal.split('&');
                    decoded.push_str(parts.next().unwrap_or_default());
                    for part in parts {
                        let (entity, tail) = part
                            .split_once(';')
                            .ok_or_else(|| self.unexpected("HTML entity"))?;
                        decoded.push(match entity {
                            "amp" => '&',
                            "lt" => '<',
                            "gt" => '>',
                            "quot" => '"',
                            "apos" => '\'',
                            _ => return Err(self.unexpected("basic HTML entity")),
                        });
                        decoded.push_str(tail);
                    }
                    nodes.push(text(decoded));
                }
                self.rest = rest;
            }
        }
        Ok(nodes)
    }

    fn markup_element(&mut self, tag: &str, svelte: bool, depth: usize) -> Result<Element> {
        let at = self.pos() - tag.len() - 1;
        let field = matches!(tag, "input" | "textarea");
        let mut props = Props::new();
        let mut bindings = Vec::new();
        let mut seen = HashSet::new();
        let empty = loop {
            if self.eat(">") {
                break matches!(tag, "input" | "img" | "br" | "hr");
            }
            if self.eat("/>") {
                break true;
            }
            let name = self.attribute_name()?;
            if !seen.insert(name) {
                return Err(self.unexpected("unique attribute"));
            }
            if svelte && field && name == "bind" {
                self.need(":value")?;
                self.need("=")?;
                self.need("{")?;
                let value = self.path()?.into();
                self.need("}")?;
                bindings.push(Binding {
                    origin: BindingOrigin::Expression,
                    prop: "bind".into(),
                    value,
                });
            } else if svelte && tag == "button" && name == "on" {
                self.need(":click")?;
                self.need("=")?;
                self.need("{")?;
                props.insert("onClick".into(), Value::String(self.name()?.into()));
                self.need("}")?;
            } else {
                let boolean = matches!(name, "required" | "disabled");
                if !self.eat("=") {
                    if !boolean || !attribute(tag, name) {
                        return Err(self.unexpected("="));
                    }
                    props.insert(name.into(), Value::Bool(true));
                    continue;
                }
                if svelte && attribute(tag, name) && self.eat("{") {
                    let expr = self.expr(0)?;
                    self.need("}")?;
                    match expr {
                        Expr::Literal(value) => {
                            props.insert(name.into(), value);
                        }
                        // Secure entry depends on knowing the type when the field is lowered.
                        Expr::Path(_, path) if name != "type" => bindings.push(Binding {
                            origin: BindingOrigin::Expression,
                            prop: name.into(),
                            value: path.into(),
                        }),
                        _ => return Err(self.unexpected("supported attribute value")),
                    }
                    continue;
                }
                let value = self.quoted()?;
                if svelte && value.as_str().is_some_and(|s| s.contains(['{', '}'])) {
                    return Err(self.unexpected("static attribute"));
                }
                match name {
                    _ if attribute(tag, name) => {
                        // In HTML a boolean attribute is true by its presence.
                        props.insert(name.into(), if boolean { Value::Bool(true) } else { value });
                    }
                    "id" | "class" => {
                        props.insert(
                            if name == "class" { "className" } else { "id" }.into(),
                            value,
                        );
                    }
                    _ => return Err(error(self.source, at, format!("{tag} attribute {name}"))),
                }
            }
        };
        let children = if empty {
            Vec::new()
        } else {
            let nodes = self.markup(svelte, depth + 1)?;
            self.need("</")?;
            self.need(tag)?;
            self.need(">")?;
            nodes
        };
        let native = if tag == "body" { "div" } else { tag };
        host(native, props, bindings, children).map_err(|why| error(self.source, at, why))
    }
}
