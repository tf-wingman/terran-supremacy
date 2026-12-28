//! Both runtimes must produce the same closed objects, arrays and strings.
//! Parse errors stay generic because provider output can include user code.
use anyhow::{Context, Result, ensure};
use serde_json::Value;

pub(super) const MAX_OUTPUT: usize = 4 * 1024 * 1024;

pub(super) fn parse(text: &str, schema: &Value) -> Result<Value> {
    ensure!(text.len() <= MAX_OUTPUT, "Agent output is too large");
    let output: Value =
        serde_json::from_str(text).context("Expected a JSON response from the agent")?;
    ensure!(
        matches_schema(&output, schema),
        "Agent output did not match the requested structure"
    );
    Ok(output)
}

// The fleet uses the strict JSON Schema subset required by both adapters.
// Reject undeclared fields even if a provider relaxed its output constraints.
fn matches_schema(value: &Value, schema: &Value) -> bool {
    if let Some(options) = schema["enum"].as_array()
        && !options.contains(value)
    {
        return false;
    }

    match (schema["type"].as_str(), value) {
        (Some("object"), Value::Object(actual)) => {
            let Some(fields) = schema["properties"].as_object() else {
                return false;
            };
            actual.len() == fields.len()
                && fields.iter().all(|(field, shape)| {
                    actual.get(field).is_some_and(|v| matches_schema(v, shape))
                })
        }
        (Some("array"), Value::Array(items)) => {
            let count = items.len() as u64;
            count >= schema["minItems"].as_u64().unwrap_or(0)
                && count <= schema["maxItems"].as_u64().unwrap_or(u64::MAX)
                && items.iter().all(|v| matches_schema(v, &schema["items"]))
        }
        (Some("string"), Value::String(text)) => {
            let length = text.chars().count() as u64;
            !text.contains('\0')
                && length >= schema["minLength"].as_u64().unwrap_or(0)
                && length <= schema["maxLength"].as_u64().unwrap_or(u64::MAX)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_accept_the_declared_file_shape() {
        let shape = json!({
            "type":"object", "additionalProperties":false, "required":["files"],
            "properties":{"files":{
                "type":"array", "minItems":1, "items":{
                    "type":"object", "additionalProperties":false, "required":["path", "body"],
                    "properties":{"path":{"type":"string", "minLength":1},"body":{"type":"string"}}
                }
            }}
        });
        let valid = json!({"files":[{"path":"index.html","body":"<button>Hi</button>"}]});
        assert_eq!(parse(&valid.to_string(), &shape).unwrap(), valid);
        for invalid in [
            "{}",
            r#"{"files":[]}"#,
            r#"{"files":[{"path":"index.html"}]}"#,
            r#"{"files":[{"path":"index.html","body":null}]}"#,
            r#"{"files":[{"path":"index.html","body":"","run":"false"}]}"#,
            r#"{"files":[{"path":"","body":"a"}]}"#,
            r#"{"files":[{"path":"i\u0000","body":"a"}]}"#,
            r#"{"files":[{"path":"i","body":""}]} extra"#,
        ] {
            assert!(parse(invalid, &shape).is_err());
        }
    }

    #[test]
    fn enforce_transport_and_value_bounds() {
        let shape = json!({"type":"string","enum":["●","X","YY"],"maxLength":1});
        assert!(parse(r#""●""#, &shape).is_ok());
        assert!(parse(r#""Y""#, &shape).is_err());
        assert!(parse(r#""YY""#, &shape).is_err());
        let large = " ".repeat(MAX_OUTPUT + 1);
        assert_eq!(
            parse(&large, &shape).unwrap_err().to_string(),
            "Agent output is too large"
        );
    }
}
