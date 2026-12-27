//! Crepus JSX rejects spreads and has no module grammar. Keep source offsets
//! through expansion, including expressions in a branch with no current rows.
use super::*;
mod markup;
pub use markup::{lower_html, lower_svelte};

struct Reader<'a> {
    source: &'a str,
    rest: &'a str,
}

impl<'a> Reader<'a> {
    fn pos(&self) -> usize {
        self.source.len() - self.rest.len()
    }

    fn space(&mut self) {
        self.rest = self.rest.trim_start();
    }

    fn eat(&mut self, token: &str) -> bool {
        self.space();
        if let Some(rest) = self.rest.strip_prefix(token) {
            if token.ends_with(|c: char| c.is_ascii_alphanumeric())
                && rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
            {
                return false;
            }
            self.rest = rest;
            true
        } else {
            false
        }
    }

    fn need(&mut self, token: &str) -> Result<()> {
        if self.eat(token) {
            Ok(())
        } else {
            Err(self.unexpected(token))
        }
    }

    fn unexpected(&self, expected: &str) -> LowerError {
        let line = self.rest.lines().next().unwrap_or("end of file");
        error(
            self.source,
            self.pos(),
            format!(
                "{} (expected {expected})",
                line.chars().take(64).collect::<String>()
            ),
        )
    }

    fn name(&mut self) -> Result<&'a str> {
        self.space();
        let end = self
            .rest
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .unwrap_or(self.rest.len());
        if end == 0 || self.rest.as_bytes()[0].is_ascii_digit() {
            return Err(self.unexpected("identifier"));
        }
        let (name, rest) = self.rest.split_at(end);
        self.rest = rest;
        Ok(name)
    }

    fn attribute_name(&mut self) -> Result<&'a str> {
        for name in ["aria-label", "aria-invalid"] {
            if self.eat(name) {
                return Ok(name);
            }
        }
        self.name()
    }

    fn path(&mut self) -> Result<&'a str> {
        self.space();
        let start = self.rest;
        self.name()?;
        while self.rest.starts_with('.') {
            self.rest = &self.rest[1..];
            if self.rest.starts_with(char::is_whitespace) {
                return Err(self.unexpected("property"));
            }
            self.name()?;
        }
        Ok(&start[..start.len() - self.rest.len()])
    }

    // Consume only a type grammar, never arbitrary tokens up to the next `)`.
    fn annotation(&mut self, depth: usize) -> Result<()> {
        if depth > LIMIT {
            return Err(self.unexpected("shallower type"));
        }
        if self.eat("{") {
            while !self.eat("}") {
                self.name()?;
                self.eat("?");
                self.need(":")?;
                self.annotation(depth + 1)?;
                if !self.eat(";") && !self.eat(",") {
                    self.need("}")?;
                    break;
                }
            }
        } else {
            self.path()?;
        }
        while self.eat("[") {
            self.need("]")?;
        }
        Ok(())
    }

    fn quoted(&mut self) -> Result<Value> {
        Ok(Value::String(self.quoted_str()?.into()))
    }

    fn quoted_str(&mut self) -> Result<&'a str> {
        self.space();
        let Some(q @ ('\'' | '"')) = self.rest.chars().next() else {
            return Err(self.unexpected("string"));
        };
        let Some(end) = self.rest[1..].find(q) else {
            return Err(self.unexpected("closing quote"));
        };
        let text = &self.rest[1..=end];
        if text.contains(['\\', '\n', '&']) {
            return Err(self.unexpected("plain string without escapes or entities"));
        }
        self.rest = &self.rest[end + 2..];
        Ok(text)
    }

    fn expr(&mut self, depth: usize) -> Result<Expr<'a>> {
        self.space();
        if depth > LIMIT {
            return Err(self.unexpected("shallower expression"));
        }
        let at = self.pos();
        if self.eat("{") {
            let mut fields = vec![];
            while !self.eat("}") {
                let name = if self.eat("...") {
                    None
                } else if self.rest.starts_with(['\'', '"']) {
                    let key = self.quoted_str()?;
                    self.need(":")?;
                    Some(key)
                } else {
                    self.space();
                    let at = self.pos();
                    let key = self.name()?;
                    // A value may take the shorthand of its key, `{ key }`,
                    // which names the path of that key.
                    if self.eat(":") {
                        Some(key)
                    } else {
                        fields.push((Some(key), Expr::Path(at, key)));
                        if !self.eat(",") {
                            self.need("}")?;
                            break;
                        }
                        continue;
                    }
                };
                fields.push((name, self.expr(depth + 1)?));
                if !self.eat(",") {
                    self.need("}")?;
                    break;
                }
            }
            return Ok(Expr::Object(at, fields));
        }
        if self.rest.starts_with(['\'', '"']) {
            return Ok(Expr::Literal(self.quoted()?));
        }
        if let Some(n) = self.number()? {
            return Ok(Expr::Literal(Value::Number(n)));
        }
        let path = self.path()?;
        self.space();
        if self.rest.starts_with('(') {
            return Err(error(self.source, at, format!("call to {path}")));
        }
        Ok(match path {
            "true" => Expr::Literal(Value::Bool(true)),
            "false" => Expr::Literal(Value::Bool(false)),
            "null" => Expr::Literal(Value::Null),
            _ => Expr::Path(at, path),
        })
    }

    fn number(&mut self) -> Result<Option<serde_json::Number>> {
        if !self
            .rest
            .starts_with(|c: char| c == '-' || c.is_ascii_digit())
        {
            return Ok(None);
        }
        let mut values = serde_json::Deserializer::from_str(self.rest).into_iter();
        let n = values
            .next()
            .and_then(|v| v.ok())
            .ok_or_else(|| self.unexpected("number"))?;
        self.rest = &self.rest[values.byte_offset()..];
        Ok(Some(n))
    }

    fn child(&mut self, depth: usize) -> Result<Child<'a>> {
        self.space();
        if let Some(n) = self.number()? {
            self.need("}")?;
            return Ok(Child::Text(number_text(&n)));
        }
        let at = self.pos();
        let path = self.path()?;
        let child = if let Some(list) = path.strip_suffix(".map").filter(|_| self.eat("(")) {
            let parens = self.eat("(");
            let item = self.name()?;
            if parens {
                self.need(")")?;
            }
            self.need("=>")?;
            let body = self.jsx(depth)?;
            self.need(")")?;
            if !body.props.iter().any(|(k, _)| *k == Some("key")) {
                return Err(error(self.source, body.at, "map requires an explicit key"));
            }
            Child::Map(at, list, item, body)
        } else if self.eat("&&") {
            Child::If(at, path, self.jsx(depth)?)
        } else {
            if self.rest.starts_with('(') {
                return Err(error(self.source, at, format!("call to {path}")));
            }
            Child::Binding(at, path)
        };
        self.need("}")?;
        Ok(child)
    }

    fn jsx(&mut self, depth: usize) -> Result<Jsx<'a>> {
        if depth > LIMIT {
            return Err(self.unexpected("shallower JSX"));
        }
        let parens = self.eat("(");
        let at = self.pos();
        self.need("<")?;
        self.space();
        let (tag, close) = if self.rest.starts_with('>') {
            ("", "")
        } else {
            let name = self.name()?;
            if self.rest.starts_with('.') {
                self.rest = &self.rest[1..];
                let member = self.name()?;
                if name == "React" && member == "Fragment" {
                    ("React.Fragment", "React.Fragment")
                } else {
                    return Err(error(self.source, at, format!("component {name}.{member}")));
                }
            } else {
                (name, name)
            }
        };
        let mut props = vec![];
        let mut seen = HashSet::new();
        while !self.eat(">") {
            if self.eat("/>") {
                if parens {
                    self.need(")")?;
                }
                return Ok(Jsx {
                    at,
                    tag,
                    props,
                    children: vec![],
                });
            }
            if self.eat("{") {
                self.need("...")?;
                props.push((None, self.expr(0)?));
                self.need("}")?;
            } else {
                let name = self.attribute_name()?;
                if !seen.insert(name) {
                    return Err(self.unexpected("unique JSX attribute"));
                }
                let value = if !self.eat("=") {
                    if !matches!(name, "disabled" | "required") {
                        return Err(self.unexpected("="));
                    }
                    Expr::Literal(Value::Bool(true))
                } else if self.eat("{") {
                    let expr = self.expr(0)?;
                    self.need("}")?;
                    expr
                } else {
                    Expr::Literal(self.quoted()?)
                };
                props.push((Some(name), value));
            }
        }
        let mut children = vec![];
        while !self.rest.starts_with("</") {
            if self.rest.starts_with('<') {
                children.push(Child::Element(self.jsx(depth + 1)?));
            } else if self.rest.starts_with('{') {
                self.rest = &self.rest[1..];
                children.push(self.child(depth + 1)?);
            } else {
                let Some(end) = self.rest.find(['<', '{']) else {
                    return Err(self.unexpected("closing tag"));
                };
                let text = &self.rest[..end];
                if text.contains(['&', '}', '>']) {
                    return Err(self.unexpected("plain JSX text"));
                }
                self.rest = &self.rest[end..];
                let mut lines = text.split('\n').enumerate().peekable();
                let mut text = String::new();
                while let Some((index, mut line)) = lines.next() {
                    if index != 0 {
                        line = line.trim_start();
                    }
                    if lines.peek().is_some() {
                        line = line.trim_end();
                    }
                    if !line.is_empty() {
                        if !text.is_empty() {
                            text.push(' ');
                        }
                        text.push_str(line);
                    }
                }
                if !text.is_empty() {
                    children.push(Child::Text(text));
                }
            }
        }
        self.need("</")?;
        self.need(close)?;
        self.need(">")?;
        if parens {
            self.need(")")?;
        }
        Ok(Jsx {
            at,
            tag,
            props,
            children,
        })
    }
}

impl<'a> ReactScreen<'a> {
    /// Read one module. No code from the module is executed.
    pub fn parse(source: &'a str) -> Result<Self> {
        Self::module(source, false)
    }

    /// Parse and erase TSX annotations without evaluating or type checking them.
    pub fn parse_tsx(source: &'a str) -> Result<Self> {
        Self::module(source, true)
    }

    fn module(source: &'a str, typed: bool) -> Result<Self> {
        let mut r = Reader {
            source,
            rest: source,
        };
        let mut components = HashMap::new();
        let mut entry = None;
        r.space();
        while !r.rest.is_empty() {
            let at = r.pos();
            let default = r.eat("export");
            let alias = typed && r.eat("type");
            if alias || (typed && r.eat("interface")) {
                r.name()?;
                if alias {
                    r.need("=")?;
                } else if !r.rest.trim_start().starts_with('{') {
                    return Err(r.unexpected("interface fields"));
                }
                r.annotation(0)?;
                r.eat(";");
                r.space();
                continue;
            }
            if default {
                r.need("default")?;
            }
            r.need("function")?;
            let name = r.name()?;
            if !name.starts_with(|c: char| c.is_ascii_uppercase()) || components.contains_key(name)
            {
                return Err(error(
                    source,
                    at,
                    format!("invalid or duplicate component {name}"),
                ));
            }
            if default && entry.replace(name).is_some() {
                return Err(error(source, at, "multiple default exports"));
            }
            r.need("(")?;
            let params = if r.eat("{") {
                let mut names = vec![];
                while !r.eat("}") {
                    names.push(r.name()?);
                    if !r.eat(",") {
                        r.need("}")?;
                        break;
                    }
                }
                Params::Fields(names)
            } else if r.rest.starts_with(')') {
                Params::Fields(vec![])
            } else {
                Params::All(r.name()?)
            };
            if typed && r.eat(":") {
                r.annotation(0)?;
            }
            r.need(")")?;
            if typed && r.eat(":") {
                r.annotation(0)?;
            }
            r.need("{")?;
            r.need("return")?;
            if r.rest
                .split(['(', '<'])
                .next()
                .unwrap_or_default()
                .contains('\n')
            {
                return Err(r.unexpected("JSX on return line"));
            }
            let body = r.jsx(0)?;
            r.eat(";");
            r.need("}")?;
            r.eat(";");
            r.space();
            components.insert(name, (params, body));
        }
        let entry = entry.ok_or_else(|| error(source, 0, "missing export default function"))?;
        Ok(Self {
            source,
            components,
            entry,
        })
    }
}
