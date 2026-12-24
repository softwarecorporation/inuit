//! Web elements share the existing stack, text, divider and field readers.
use super::{Element, LowerError, Node, TextPart, Value, attribute, json, raw_attribute};

pub(super) fn container(tag: &str) -> bool {
    matches!(
        tag,
        "body" | "main" | "header" | "footer" | "article" | "aside" | "nav" | "form"
    )
}

pub(super) fn validate(element: &Element, inline: bool) -> Result<(), LowerError> {
    let tag = element.tag.as_str();
    let field = matches!(tag, "input" | "textarea");
    if !container(tag) && !field && !matches!(tag, "a" | "br" | "hr" | "label") {
        return Ok(());
    }
    if matches!(tag, "br" | "hr" | "input") && !element.children.is_empty() {
        return Err(LowerError::Unsupported(format!("children of {tag}")));
    }
    if inline && element.id.is_some() {
        return Err(LowerError::Unsupported(format!("id on inline {tag}")));
    }
    for handler in &element.event_handlers {
        if !(tag == "a" && handler.event == "click"
            || field && matches!(handler.event.as_str(), "input" | "change"))
        {
            return Err(LowerError::Unsupported(format!(
                "{tag} event {}",
                handler.event
            )));
        }
    }
    let mut seen = std::collections::HashSet::new();
    // The indented parser can leave :name=value in classes. Validate these
    // alongside bindings, without treating placeholder:text-* as a property.
    let attributes = element.classes.iter().filter_map(|class| {
        class
            .strip_prefix(':')?
            .split_once('=')
            .map(|(name, _)| name)
    });
    let bindings = element.bindings.iter().map(|binding| binding.prop.as_str());
    for name in bindings.chain(attributes) {
        let prop = name.trim_start_matches(':');
        let supported = match prop {
            "aria-label" | "ariaLabel" => !inline || tag == "a",
            "role" | "aria-invalid" | "ariaInvalid" | "invalid" | "required" => !inline,
            "href" => tag == "a",
            "for" | "htmlFor" => tag == "label" && !inline,
            "bind" | "label" | "disabled" | "name" | "formName" | "placeholder" | "value"
            | "formValue" => field,
            "type" | "inputType" | "min" | "max" | "step" | "formMin" | "formMax" | "formStep" => {
                tag == "input"
            }
            _ => false,
        };
        if !supported {
            return Err(LowerError::Unsupported(format!("{tag} attribute {prop}")));
        }
        if !seen.insert(prop) {
            return Err(LowerError::Template(format!(
                "duplicate {tag} attribute {prop}"
            )));
        }
    }
    if tag == "input"
        && let Some(kind) = attribute(element, "type").or_else(|| attribute(element, "inputType"))
        && !kind.starts_with('{')
        && !matches!(
            kind.to_ascii_lowercase().as_str(),
            "text" | "search" | "email" | "password" | "tel" | "url" | "number"
        )
    {
        return Err(LowerError::Unsupported(format!("input type {kind}")));
    }
    Ok(())
}

pub(super) fn textarea_value(element: &Element) -> Result<&str, LowerError> {
    if raw_attribute(element, "value")
        .or_else(|| raw_attribute(element, "formValue"))
        .is_some()
    {
        return Err(LowerError::Template(
            "textarea takes either value or text".into(),
        ));
    }
    if let [Node::Text(parts)] = element.children.as_slice()
        && let [TextPart::Literal(text)] = parts.as_slice()
    {
        return Ok(text);
    }
    Err(LowerError::Unsupported(
        "non-literal textarea content".into(),
    ))
}

// Decorate the whole range after lowering its children. A styled span or
// line break within one anchor must not introduce a second focus target.
pub(super) fn link(
    element: &Element,
    parts: &mut [Value],
    next: &mut usize,
) -> Result<(), LowerError> {
    let action = element
        .event_handlers
        .iter()
        .find(|h| h.event == "click")
        .map(|h| h.handler.clone())
        .or_else(|| attribute(element, "href"))
        .filter(|action| !action.trim().is_empty())
        .ok_or_else(|| LowerError::Unsupported("anchor without href or click handler".into()))?;
    if parts.is_empty() {
        return Err(LowerError::Unsupported("anchor without text".into()));
    }
    let label = attribute(element, "aria-label").or_else(|| attribute(element, "ariaLabel"));
    let key = next.to_string();
    *next += 1;
    for part in parts {
        if part.get("link").is_some() {
            return Err(LowerError::Unsupported("an anchor inside an anchor".into()));
        }
        part["link"] = json!(key);
        part["onClick"] = json!(action);
        if let Some(label) = &label {
            part["ariaLabel"] = json!(label);
        }
    }
    Ok(())
}
