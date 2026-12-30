//! A deliberately tiny JSON-Schema subset validator.
//!
//! ponytail: the full JSON Schema spec is a thousand pages; the harness only
//! ever emits and checks the shapes its own tool registry declares
//! (`type`, `required`, `properties`, `additionalProperties: false`,
//! `items`, `enum`, string/integer bounds). Unknown keywords are ignored,
//! never silently enforced — if a tool needs a new keyword, this file grows
//! by one arm and one test. Ceiling: recursive schemas/shared definitions
//! are not followed (`$ref` is rejected rather than half-supported).

use serde_json::Value;

/// Validate `value` against the supported subset of `schema`.
/// Returns `Ok(())` or a message naming the first offending path.
pub fn validate(value: &Value, schema: &Value) -> Result<(), String> {
    validate_at(value, schema, "$")
}

fn validate_at(value: &Value, schema: &Value, path: &str) -> Result<(), String> {
    if schema.get("$ref").is_some() {
        return Err(format!("{path}: $ref is not supported by the harness validator"));
    }
    if let Some(allowed) = schema.get("enum").and_then(Value::as_array) {
        if !allowed.iter().any(|a| a == value) {
            return Err(format!("{path}: value is not one of the allowed enum values"));
        }
    }
    match schema.get("type").and_then(Value::as_str) {
        None => Ok(()),
        Some("object") => validate_object(value, schema, path),
        Some("array") => validate_array(value, schema, path),
        Some("string") => {
            let s = value.as_str().ok_or_else(|| format!("{path}: expected string"))?;
            if let Some(min) = schema.get("minLength").and_then(Value::as_u64) {
                if (s.chars().count() as u64) < min {
                    return Err(format!("{path}: string shorter than minLength {min}"));
                }
            }
            if let Some(max) = schema.get("maxLength").and_then(Value::as_u64) {
                if (s.chars().count() as u64) > max {
                    return Err(format!("{path}: string longer than maxLength {max}"));
                }
            }
            Ok(())
        }
        Some("integer") => {
            let n = value.as_i64().ok_or_else(|| format!("{path}: expected integer"))?;
            check_bounds(n as f64, schema, path)
        }
        Some("number") => {
            let n = value.as_f64().ok_or_else(|| format!("{path}: expected number"))?;
            check_bounds(n, schema, path)
        }
        Some("boolean") => {
            if value.as_bool().is_none() {
                return Err(format!("{path}: expected boolean".to_string()));
            }
            Ok(())
        }
        Some("null") => {
            if !value.is_null() {
                return Err(format!("{path}: expected null"));
            }
            Ok(())
        }
        Some(other) => Err(format!("{path}: unsupported schema type \"{other}\"")),
    }
}

fn check_bounds(n: f64, schema: &Value, path: &str) -> Result<(), String> {
    if let Some(min) = schema.get("minimum").and_then(Value::as_f64) {
        if n < min {
            return Err(format!("{path}: {n} is below minimum {min}"));
        }
    }
    if let Some(max) = schema.get("maximum").and_then(Value::as_f64) {
        if n > max {
            return Err(format!("{path}: {n} is above maximum {max}"));
        }
    }
    Ok(())
}

fn validate_object(value: &Value, schema: &Value, path: &str) -> Result<(), String> {
    let obj = value.as_object().ok_or_else(|| format!("{path}: expected object"))?;
    if let Some(required) = schema.get("required").and_then(Value::as_array) {
        for key in required.iter().filter_map(Value::as_str) {
            if !obj.contains_key(key) {
                return Err(format!("{path}: missing required property \"{key}\""));
            }
        }
    }
    let properties = schema.get("properties").and_then(Value::as_object);
    if schema.get("additionalProperties").and_then(Value::as_bool) == Some(false) {
        if let Some(props) = &properties {
            for key in obj.keys() {
                if !props.contains_key(key) {
                    return Err(format!("{path}: unexpected property \"{key}\""));
                }
            }
        }
    }
    if let Some(props) = &properties {
        for (key, subschema) in props {
            if let Some(v) = obj.get(key) {
                validate_at(v, subschema, &format!("{path}.{key}"))?;
            }
        }
    }
    Ok(())
}

fn validate_array(value: &Value, schema: &Value, path: &str) -> Result<(), String> {
    let arr = value.as_array().ok_or_else(|| format!("{path}: expected array"))?;
    if let Some(min) = schema.get("minItems").and_then(Value::as_u64) {
        if (arr.len() as u64) < min {
            return Err(format!("{path}: fewer than minItems {min}"));
        }
    }
    if let Some(max) = schema.get("maxItems").and_then(Value::as_u64) {
        if (arr.len() as u64) > max {
            return Err(format!("{path}: more than maxItems {max}"));
        }
    }
    if let Some(items) = schema.get("items") {
        for (i, item) in arr.iter().enumerate() {
            validate_at(item, items, &format!("{path}[{i}]"))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn schema() -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "minLength": 1},
                "count": {"type": "integer", "minimum": 0, "maximum": 10},
                "tags": {"type": "array", "items": {"type": "string"}},
                "mode": {"enum": ["read", "write"]}
            },
            "required": ["path"],
            "additionalProperties": false
        })
    }

    #[test]
    fn accepts_conforming_value() {
        let v = json!({"path": "a.txt", "count": 3, "tags": ["x"], "mode": "read"});
        assert!(validate(&v, &schema()).is_ok());
    }

    #[test]
    fn rejects_missing_required_and_extra_property() {
        assert!(validate(&json!({}), &schema()).unwrap_err().contains("path"));
        assert!(validate(&json!({"path": "a", "nope": 1}), &schema()).unwrap_err().contains("unexpected"));
    }

    #[test]
    fn rejects_wrong_types_bounds_and_enum() {
        assert!(validate(&json!({"path": ""}), &schema()).is_err());
        assert!(validate(&json!({"path": "a", "count": 99}), &schema()).is_err());
        assert!(validate(&json!({"path": "a", "count": 1.5}), &schema()).is_err());
        assert!(validate(&json!({"path": "a", "tags": [1]}), &schema()).is_err());
        assert!(validate(&json!({"path": "a", "mode": "delete"}), &schema()).is_err());
    }

    #[test]
    fn ref_is_refused_not_half_supported() {
        assert!(validate(&json!(1), &json!({"$ref": "#/definitions/x"})).is_err());
    }
}
