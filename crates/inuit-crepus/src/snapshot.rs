//! Evaluate a display-only template on the host, where Crepus can see the
//! program data. Do not freeze editable paths or handlers into a snapshot.
use crate::{LowerError, inuit, template_context};
use crepuscularity_core::{
    ast::{Node, TextPart},
    context::{TemplateContext, TemplateValue, value_to_str},
    eval::{eval_condition, eval_expr},
    parser::{parse_template, unescape_crepus_text_literal},
};
use serde_json::Value;
use std::borrow::Cow;

/// Lower text, containers and scoped branches to one self-contained frame.
/// Call again with new data for the next frame. For live bindings use
/// [`crate::lower_for_inuit`] instead.
pub fn lower_snapshot(source: &str, data: &Value) -> Result<String, LowerError> {
    let nodes = parse_template(source).map_err(template_error)?;
    let resolved = resolve(&nodes, &template_context(data)?)?;
    inuit::lower_nodes(&resolved, None)
}

fn template_error(error: crepuscularity_core::CrepusError) -> LowerError {
    LowerError::Template(error.to_string())
}

fn resolve(nodes: &[Node], parent: &TemplateContext) -> Result<Vec<Node>, LowerError> {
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
                    out.extend(resolve(&block.body, &child)?);
                }
            }
            Node::If(block) => {
                let branch = if eval_condition(&block.condition, &scope).map_err(template_error)? {
                    &block.then_children[..]
                } else {
                    block.else_children.as_deref().unwrap_or_default()
                };
                out.extend(resolve(branch, &scope)?);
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
                    children: resolve(body, &scope)?,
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
            Node::Element(element) => {
                if !element.bindings.is_empty()
                    || !element.event_handlers.is_empty()
                    || !element.conditional_classes.is_empty()
                    || !element.animations.is_empty()
                    || element.classes.iter().any(|class| class.contains('{'))
                    || !(inuit::TEXT_TAGS.contains(&element.tag.as_str())
                        || matches!(
                            element.tag.as_str(),
                            "div"
                                | "view"
                                | "group"
                                | "section"
                                | "list"
                                | "scroll"
                                | "vstack"
                                | "hstack"
                                | "zstack"
                                | "divider"
                                | "spacer"
                        ))
                {
                    return Err(LowerError::Unsupported(format!(
                        "{} or its attributes in a display snapshot",
                        element.tag
                    )));
                }
                let mut resolved = element.clone();
                resolved.children = resolve(&element.children, &scope)?;
                out.push(Node::Element(resolved));
            }
            Node::RawHtml(_) | Node::Embed(_) | Node::Include(_) => out.push(node.clone()),
        }
    }
    Ok(out)
}
