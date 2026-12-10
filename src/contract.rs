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
    validate_security(document)?;
    validate_refs(document, document)?;
    Ok(())
}

// Local pointers are checked without fetching anything from external hosts.
// Instance data in defaults, examples, and enums is not interpreted as schemas.
fn validate_refs(document: &Value, value: &Value) -> Result<(), String> {
    match value {
        Value::Object(fields) => {
            if let Some(reference) = fields.get("$ref").and_then(Value::as_str)
                && let Some(pointer) = reference.strip_prefix("#/")
            {
                let decoded = percent_encoding::percent_decode_str(pointer)
                    .decode_utf8()
                    .map_err(|_| "invalid OpenAPI reference encoding")?;
                let pointer = format!("/{decoded}");
                if document.pointer(&pointer).is_none() {
                    return Err(format!("unresolved local reference {reference}"));
                }
            }
            for (key, child) in fields {
                if !matches!(
                    key.as_str(),
                    "example" | "examples" | "default" | "enum" | "const" | "value"
                ) && !key.starts_with("x-")
                {
                    validate_refs(document, child)?;
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                validate_refs(document, item)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn validate_security(document: &Value) -> Result<(), String> {
    fn requirement(value: &Value, schemes: &Value) -> Result<(), String> {
        let requirements = value.as_array().ok_or("security must be an array")?;
        for alternative in requirements {
            for (name, scopes) in alternative
                .as_object()
                .ok_or("invalid security requirement")?
            {
                let scheme = schemes
                    .get(name)
                    .ok_or_else(|| format!("unknown security scheme {name}"))?;
                let scopes = scopes.as_array().ok_or("invalid security scopes")?;
                if scheme["type"] == "oauth2" {
                    let flows = scheme["flows"].as_object().ok_or("invalid OAuth flows")?;
                    for scope in scopes {
                        let scope = scope.as_str().ok_or("invalid OAuth scope")?;
                        if !flows
                            .values()
                            .any(|flow| flow["scopes"].get(scope).is_some())
                        {
                            return Err(format!("unknown OAuth scope {scope}"));
                        }
                    }
                } else if scopes.iter().any(|scope| !scope.is_string()) {
                    return Err("invalid security scope".into());
                }
            }
        }
        Ok(())
    }
    let schemes = &document["components"]["securitySchemes"];
    if let Some(security) = document.get("security") {
        requirement(security, schemes)?;
    }
    for item in document["paths"]
        .as_object()
        .ok_or("expected paths object")?
        .values()
    {
        for (method, operation) in item.as_object().ok_or("invalid path item")? {
            if is_method(method)
                && let Some(security) = operation.get("security")
            {
                requirement(security, schemes)?;
            }
        }
    }
    Ok(())
}
