//! UTF-8 XML for SVG. Keep only elements and attributes, but check text too.
//! No document types, entity declarations or external resources.

use crate::ImageError;
use alloc::{borrow::Cow, string::String, vec::Vec};

const INVALID: ImageError = ImageError::Damaged("invalid SVG XML");
const MAX_DEPTH: usize = 64;

#[derive(Debug)]
pub(super) struct Node<'a> {
    pub name: &'a str,
    pub children: Vec<Node<'a>>,
    attributes: Vec<(&'a str, Cow<'a, str>)>,
}

impl Node<'_> {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.as_ref())
    }
}

pub(super) fn parse(bytes: &[u8]) -> Result<Node<'_>, ImageError> {
    let text = core::str::from_utf8(bytes).map_err(|_| INVALID)?;
    if !text.chars().all(xml_char) {
        return Err(INVALID);
    }
    let mut input = Reader(text);
    input.take("\u{feff}");
    if input
        .0
        .strip_prefix("<?xml")
        .is_some_and(|rest| rest.starts_with(space))
    {
        input.declaration()?;
    }
    input.misc()?;
    let root = input.element(MAX_DEPTH)?;
    input.misc()?;
    if !input.0.is_empty() {
        return Err(INVALID);
    }
    Ok(root)
}

struct Reader<'a>(&'a str);

impl<'a> Reader<'a> {
    fn take(&mut self, prefix: &str) -> bool {
        if let Some(rest) = self.0.strip_prefix(prefix) {
            self.0 = rest;
            true
        } else {
            false
        }
    }

    fn until(&mut self, end: &str) -> Result<&'a str, ImageError> {
        let (value, rest) = self.0.split_once(end).ok_or(INVALID)?;
        self.0 = rest;
        Ok(value)
    }

    fn spaces(&mut self) -> bool {
        let before = self.0.len();
        self.0 = self.0.trim_start_matches(space);
        self.0.len() != before
    }

    fn name(&mut self) -> Result<&'a str, ImageError> {
        if !self.0.starts_with(name_start) {
            return Err(INVALID);
        }
        let before = self.0;
        self.0 = before.trim_start_matches(|c| {
            name_start(c) || matches!(c, '-' | '.' | '0'..='9' | '\u{b7}' | '\u{300}'..='\u{36f}' | '\u{203f}'..='\u{2040}')
        });
        Ok(&before[..before.len() - self.0.len()])
    }

    fn attribute(&mut self) -> Result<(&'a str, &'a str), ImageError> {
        let key = self.name()?;
        self.spaces();
        if !self.take("=") {
            return Err(INVALID);
        }
        self.spaces();
        let value = if self.take("'") {
            self.until("'")?
        } else if self.take("\"") {
            self.until("\"")?
        } else {
            return Err(INVALID);
        };
        if value.contains('<') {
            return Err(INVALID);
        }
        Ok((key, value))
    }

    fn declaration(&mut self) -> Result<(), ImageError> {
        self.take("<?xml");
        self.spaces();
        if self.attribute()? != ("version", "1.0") {
            return Err(INVALID);
        }
        let mut separated = self.spaces();
        if separated && self.0.starts_with("encoding") {
            let (key, encoding) = self.attribute()?;
            if key != "encoding" || !encoding.eq_ignore_ascii_case("UTF-8") {
                return Err(INVALID);
            }
            separated = self.spaces();
        }
        if separated && self.0.starts_with("standalone") {
            if !matches!(self.attribute()?, ("standalone", "yes" | "no")) {
                return Err(INVALID);
            }
            self.spaces();
        }
        self.take("?>").then_some(()).ok_or(INVALID)
    }

    fn misc(&mut self) -> Result<(), ImageError> {
        loop {
            self.spaces();
            if self.take("<!--") {
                self.until("--")?;
                if !self.take(">") {
                    return Err(INVALID);
                }
            } else if self.take("<?") {
                if self.name()?.eq_ignore_ascii_case("xml") {
                    return Err(INVALID);
                }
                if !self.take("?>") {
                    if !self.spaces() {
                        return Err(INVALID);
                    }
                    self.until("?>")?;
                }
            } else {
                return Ok(());
            }
        }
    }

    fn element(&mut self, remaining: usize) -> Result<Node<'a>, ImageError> {
        if remaining == 0 || !self.take("<") {
            return Err(INVALID);
        }
        let mut node = Node {
            name: self.name()?,
            children: Vec::new(),
            attributes: Vec::new(),
        };
        loop {
            let separated = self.spaces();
            if self.take("/>") {
                return Ok(node);
            }
            if self.take(">") {
                break;
            }
            // Bound the work of checking each name against earlier attributes.
            if !separated || node.attributes.len() >= 256 {
                return Err(INVALID);
            }
            let (key, value) = self.attribute()?;
            if node.attr(key).is_some() {
                return Err(INVALID);
            }
            node.attributes.try_reserve(1).map_err(|_| INVALID)?;
            node.attributes.push((key, decode(value)?));
        }
        loop {
            self.misc()?;
            if self.take("</") {
                let end = self.name()?;
                self.spaces();
                if end != node.name || !self.take(">") {
                    return Err(INVALID);
                }
                return Ok(node);
            } else if self.take("<![CDATA[") {
                self.until("]]>")?;
            } else if self.0.starts_with('<') {
                let child = self.element(remaining - 1)?;
                node.children.try_reserve(1).map_err(|_| INVALID)?;
                node.children.push(child);
            } else {
                let (text, rest) = self.0.split_at(self.0.find('<').ok_or(INVALID)?);
                if text.contains("]]>") {
                    return Err(INVALID);
                }
                for reference in text.split('&').skip(1) {
                    entity(reference.split_once(';').ok_or(INVALID)?.0)?;
                }
                self.0 = rest;
            }
        }
    }
}

fn space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

fn xml_char(c: char) -> bool {
    (c >= ' ' || space(c)) && !matches!(c, '\u{fffe}' | '\u{ffff}')
}

// XML 1.0 NameStartChar. Colons belong to the name; do not strip prefixes.
fn name_start(c: char) -> bool {
    matches!(c, ':' | '_' | 'A'..='Z' | 'a'..='z' | '\u{c0}'..='\u{d6}' | '\u{d8}'..='\u{f6}'
        | '\u{f8}'..='\u{2ff}' | '\u{370}'..='\u{37d}' | '\u{37f}'..='\u{1fff}'
        | '\u{200c}'..='\u{200d}' | '\u{2070}'..='\u{218f}' | '\u{2c00}'..='\u{2fef}'
        | '\u{3001}'..='\u{d7ff}' | '\u{f900}'..='\u{fdcf}' | '\u{fdf0}'..='\u{fffd}'
        | '\u{10000}'..='\u{effff}')
}

fn entity(name: &str) -> Result<char, ImageError> {
    let (digits, radix) = match name {
        "amp" => return Ok('&'),
        "lt" => return Ok('<'),
        "gt" => return Ok('>'),
        "quot" => return Ok('"'),
        "apos" => return Ok('\''),
        _ if name.starts_with("#x") => (&name[2..], 16),
        _ if name.starts_with('#') => (&name[1..], 10),
        _ => return Err(INVALID),
    };
    if digits.starts_with('+') {
        return Err(INVALID);
    }
    let code = u32::from_str_radix(digits, radix).map_err(|_| INVALID)?;
    char::from_u32(code).filter(|&c| xml_char(c)).ok_or(INVALID)
}

fn decode(value: &str) -> Result<Cow<'_, str>, ImageError> {
    if !value.contains(['&', '\t', '\n', '\r']) {
        return Ok(Cow::Borrowed(value));
    }
    // Neither line ending normalization nor a reference can grow the value.
    let mut out = String::new();
    out.try_reserve(value.len()).map_err(|_| INVALID)?;
    let mut input = Reader(value);
    while let Some(c) = input.0.chars().next() {
        input.0 = &input.0[c.len_utf8()..];
        out.push(match c {
            '&' => entity(input.until(";")?)?,
            '\r' => {
                input.take("\n");
                ' '
            }
            '\t' | '\n' => ' ',
            _ => c,
        });
    }
    Ok(Cow::Owned(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_element_order_case_and_prefixes() {
        let svg = "\u{feff}<?xml version='1.0' encoding='utf-8' standalone='yes'?>
            <!-- icon --><svg viewBox = '0 0 8 8'><?editor note?>
            <title>A &amp; B<![CDATA[<ignored>]]></title><g><use xlink:href=\"&#35;星\"/></g>
            </svg ><!-- end -->";
        let root = parse(svg.as_bytes()).unwrap();
        assert_eq!(root.name, "svg");
        assert_eq!(root.attr("viewBox"), Some("0 0 8 8"));
        assert_eq!(root.attr("viewbox"), None);
        assert_eq!(root.children.len(), 2);
        assert_eq!(root.children[0].name, "title");
        assert_eq!(root.children[1].children[0].attr("xlink:href"), Some("#星"));
    }

    #[test]
    fn normalizes_literal_whitespace_before_resolving_references_once() {
        let root = parse(b"<svg a='&lt;&amp;gt;&quot;&apos;&gt;\r\n\t&#10;&#x1f600;'/>").unwrap();
        assert_eq!(root.attr("a"), Some("<&gt;\"'>  \n😀"));
    }

    #[test]
    fn refuses_malformed_documents_and_entity_declarations() {
        for xml in [
            "",
            "text",
            "<svg/",
            "<svg/><svg/>",
            "<svg/>tail",
            "<svg><g></svg></g>",
            "<?xml version='1.0'standalone='yes'?><svg/>",
            "<?xml version='1.0' encodingX='UTF-8'?><svg/>",
            "<svg></SVG>",
            "<svg>",
            "<1/>",
            "<svg a/>",
            "<svg a=1/>",
            "<svg a='1/>",
            "<svg a='1'a='2'/>",
            "<svg a='1' a='2'/>",
            "<svg a='<'/>",
            "<svg a='&x;'/>",
            "<svg>&amp</svg>",
            "<svg>&#+1;</svg>",
            "<svg>&#xD800;</svg>",
            "<svg>&#0;</svg>",
            "<svg>\0</svg>",
            "<svg>]]></svg>",
            "<!-- -- --><svg/>",
            "<?xml?><svg/>",
            "<!DOCTYPE svg SYSTEM 'file.svg'><svg/>",
            "<!DOCTYPE svg [<!ENTITY a 'b'>]><svg/>",
        ] {
            assert_eq!(parse(xml.as_bytes()).unwrap_err(), INVALID, "{xml:?}");
        }
        assert_eq!(parse(b"<svg>\xff</svg>").unwrap_err(), INVALID);
    }

    #[test]
    fn limits_nesting_including_empty_elements() {
        let tree = |n| format!("{}<g/>{}", "<g>".repeat(n), "</g>".repeat(n));
        assert!(parse(tree(MAX_DEPTH - 1).as_bytes()).is_ok());
        assert_eq!(parse(tree(MAX_DEPTH).as_bytes()).unwrap_err(), INVALID);
    }
}
