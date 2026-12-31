//! Lowers Crepus, JSX, TSX, HTML and Svelte screens to View IR.
//!
//! An `.inui` file has the Crepus format. This crate hands it to
//! Crepuscularity's parser and lowering, which resolve a template and its
//! context into View IR version 7. Everything after this point works from the
//! View IR alone, so a consumer with no standard library, such as Space's
//! guest, reads the same JSON and never needs the parser.
//!
//! Crepuscularity is the source of truth for the format. This crate adds no
//! syntax and no class of its own: [`lower`] writes its View IR as it stands,
//! and [`lower_for_inuit`] keeps the parts of a screen that View IR leaves out.

use crepuscularity_core::context::{TemplateContext, TemplateValue};
use crepuscularity_native::IR_VERSION;
pub mod inuit;
mod react;
mod snapshot;

pub use inuit::{lower_for_frame_at, lower_for_inuit, lower_for_inuit_at};
pub use react::{ReactScreen, lower_html, lower_react, lower_svelte, lower_tsx};
pub use snapshot::{OfflineSurface, lower_snapshot, lower_snapshot_with_surfaces};
use serde_json::Value;

/// The one View IR version this build reads.
pub const VIEW_IR_VERSION: u32 = 7;

const _: () = assert!(IR_VERSION == VIEW_IR_VERSION);

/// What went wrong while lowering a template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LowerError {
    /// The template or an expression in it is not valid Crepus.
    Template(String),
    /// A construct of the format that Inuit does not lower yet.
    Unsupported(String),
    /// The context is not an object, or holds a value a template cannot read.
    Context(String),
}

impl core::fmt::Display for LowerError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Template(message) => write!(f, "template: {message}"),
            Self::Unsupported(construct) => {
                write!(f, "Inuit does not lower a `{construct}` yet")
            }
            Self::Context(message) => write!(f, "context: {message}"),
        }
    }
}

impl std::error::Error for LowerError {}

/// Lowers one `.inui` template with its context to View IR as compact JSON.
pub fn lower(source: &str, context: &Value) -> Result<String, LowerError> {
    let context = template_context(context)?;
    let ir = crepuscularity_native::render_template_to_ir(source, &context)
        .map_err(|error| LowerError::Template(error.to_string()))?;
    crepuscularity_native::to_json(&ir).map_err(|error| LowerError::Template(error.to_string()))
}

/// Changes a JSON object into the context Crepuscularity evaluates against.
///
/// An object becomes a scope and an array of objects becomes a list. A list of
/// values that are not objects has no form in a template's `for` loop yet, so
/// it is refused by name.
fn template_context(value: &Value) -> Result<TemplateContext, LowerError> {
    let Value::Object(fields) = value else {
        return Err(LowerError::Context("expected a JSON object".into()));
    };
    let mut context = TemplateContext::new();
    for (name, value) in fields {
        context
            .vars
            .insert(name.clone(), template_value(value)?);
    }
    Ok(context)
}

fn template_value(value: &Value) -> Result<TemplateValue, LowerError> {
    match value {
        Value::Null => Ok(TemplateValue::Null),
        Value::Bool(flag) => Ok(TemplateValue::Bool(*flag)),
        Value::String(text) => Ok(TemplateValue::Str(text.clone())),
        Value::Number(number) => Ok(match number.as_i64() {
            Some(integer) => TemplateValue::Int(integer),
            None => TemplateValue::Float(number.as_f64().unwrap_or(0.0)),
        }),
        Value::Object(_) => {
            let fields = template_context(value)?;
            Ok(TemplateValue::Scope(TemplateContext {
                vars: fields.vars,
                ..TemplateContext::new()
            }))
        }
        Value::Array(items) => {
            let mut list = Vec::with_capacity(items.len());
            for item in items {
                let Value::Object(_) = item else {
                    return Err(LowerError::Context(
                        "a list must hold objects; a list of plain values is not supported".into(),
                    ));
                };
                let fields = template_context(item)?;
                list.push(TemplateContext {
                    vars: fields.vars,
                    ..TemplateContext::new()
                });
            }
            Ok(TemplateValue::List(list))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_template_and_its_context_become_view_ir_version_7() {
        let source = "vstack gap-2\n  span\n    \"{title}\"\n";
        let ir: Value = serde_json::from_str(&lower(source, &json!({ "title": "Basil" })).unwrap())
            .unwrap();
        assert_eq!(ir["version"], VIEW_IR_VERSION);
        assert_eq!(ir["root"][0]["kind"], "stack");
        assert_eq!(ir["root"][0]["children"][0]["bind"], "title");
    }

    #[test]
    fn a_list_holds_objects_and_a_plain_list_is_refused() {
        let source = "for item in {items}\n  span\n    \"{item.label}\"\n";
        let ok = lower(source, &json!({ "items": [{ "label": "Next" }] }));
        assert!(ok.is_ok(), "{ok:?}");
        let refused = lower(source, &json!({ "items": ["Next"] }));
        assert!(matches!(refused, Err(LowerError::Context(_))), "{refused:?}");
    }

    #[test]
    fn a_context_that_is_not_an_object_is_refused() {
        let error = lower("span\n  \"x\"\n", &json!([])).unwrap_err();
        assert!(matches!(error, LowerError::Context(_)));
    }
}
