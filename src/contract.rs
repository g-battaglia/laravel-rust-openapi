//! Assemble an imported contract from the operations actually registered on Laravel.
use serde_json::{Map, Value};
use std::collections::HashSet;

pub(crate) fn assemble(
    source: &Value,
    mut paths: Map<String, Value>,
    security: Option<(Value, Value)>,
) -> Result<Value, String> {
    if !source["openapi"]
        .as_str()
        .is_some_and(|version| version.starts_with("3.1."))
    {
        return Err("expected an OpenAPI 3.1 document".into());
    }
    let expected = source["paths"].as_object().ok_or("expected paths object")?;
    for (path, item) in expected {
        let item = item
            .as_object()
            .ok_or_else(|| format!("invalid path item {path}"))?;
        let registered = paths
            .get_mut(path)
            .and_then(Value::as_object_mut)
            .ok_or_else(|| format!("unregistered path {path}"))?;
        for (key, value) in item {
            if is_method(key) {
                if !registered.contains_key(key) {
                    return Err(format!("unregistered operation {key} {path}"));
                }
            } else if key == "$ref" {
                return Err(format!("referenced path items are not supported: {path}"));
            } else {
                registered.insert(key.clone(), value.clone());
            }
        }
    }
    if paths.len() != expected.len() {
        return Err("extra registered path".into());
    }
    let mut document = source.clone();
    if let Some((schemes, requirements)) = security {
        // Preserve public operations, including ones inheriting an empty root security declaration.
        let inherited = source
            .get("security")
            .and_then(Value::as_array)
            .is_some_and(|rules| !rules.is_empty());
        for path in paths.values_mut() {
            for (method, operation) in path.as_object_mut().expect("registered path item") {
                if !is_method(method) {
                    continue;
                }
                let protected = operation
                    .get("security")
                    .and_then(Value::as_array)
                    .map_or(inherited, |rules| !rules.is_empty());
                if protected {
                    operation["security"] = requirements.clone();
                }
            }
        }
        document["components"]["securitySchemes"] = schemes;
        if source.get("security").is_some() && inherited {
            document["security"] = requirements;
        }
    }
    document["paths"] = Value::Object(paths);
    Ok(document)
}

pub(crate) fn is_method(method: &str) -> bool {
    matches!(
        method,
        "get" | "post" | "put" | "patch" | "delete" | "options" | "head" | "trace"
    )
}

pub(crate) fn check_ids(document: &Value) -> Result<(), String> {
    let mut ids = HashSet::new();
    let paths = document["paths"]
        .as_object()
        .ok_or("expected paths object")?;
    for item in paths.values() {
        for (method, operation) in item.as_object().ok_or("invalid path item")? {
            if is_method(method)
                && let Some(id) = operation.get("operationId").and_then(Value::as_str)
                && !ids.insert(id)
            {
                return Err(format!("duplicate operation ID {id}"));
            }
        }
    }
    Ok(())
}
