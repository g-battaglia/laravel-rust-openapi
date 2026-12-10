use schemars::{JsonSchema, SchemaGenerator, generate::SchemaSettings};
use serde_json::{Map, Value, json};

/// Separate input and output contracts: Serde may serialize a different shape
/// from the one it accepts. Schemars owns collision handling within each namespace.
pub struct Schemas {
    input: SchemaGenerator,
    output: SchemaGenerator,
}

impl Default for Schemas {
    fn default() -> Self {
        let settings = SchemaSettings::draft2020_12().with(|s| {
            s.definitions_path = "/components/schemas".into();
            s.meta_schema = None;
        });
        Self {
            input: settings.clone().for_deserialize().into_generator(),
            output: settings.for_serialize().into_generator(),
        }
    }
}

impl Schemas {
    pub fn input<T: JsonSchema>(&mut self) -> Value {
        namespace(self.input.subschema_for::<T>().to_value(), "Input_")
    }

    pub fn output<T: JsonSchema>(&mut self) -> Value {
        namespace(self.output.subschema_for::<T>().to_value(), "Output_")
    }

    pub(crate) fn parameters<T: JsonSchema>(&mut self, location: &str) -> Vec<Value> {
        // The top-level object is expanded into OpenAPI parameters; nested
        // types still use the shared component registry.
        let schema = namespace(T::json_schema(&mut self.input).to_value(), "Input_");
        let properties = schema
            .get("properties")
            .and_then(Value::as_object)
            .expect("query/path parameters must be a struct with named properties");
        let required = schema.get("required").and_then(Value::as_array);
        properties.iter().map(|(name, field)| json!({
            "name": name, "in": location,
            "required": location == "path" || required.is_some_and(|r| r.contains(&json!(name))),
            "schema": field
        })).collect()
    }

    pub(crate) fn components(&self) -> Map<String, Value> {
        let mut components = Map::new();
        for (prefix, generator) in [("Input_", &self.input), ("Output_", &self.output)] {
            for (name, schema) in generator.definitions() {
                components.insert(
                    format!("{prefix}{}", component_name(name)),
                    namespace(schema.clone(), prefix),
                );
            }
        }
        components
    }
}

// Escape arbitrary JsonSchema names to valid, collision-free component keys.
fn component_name(name: &str) -> String {
    let mut key = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.') {
            key.push(char::from(byte));
        } else {
            use std::fmt::Write;
            write!(key, "_{byte:02X}").unwrap();
        }
    }
    key
}

fn namespace(mut schema: Value, prefix: &str) -> Value {
    match &mut schema {
        Value::Object(fields) => {
            if let Some(reference) = fields.get_mut("$ref")
                && let Some(name) = reference
                    .as_str()
                    .and_then(|s| s.strip_prefix("#/components/schemas/"))
            {
                let decoded = percent_encoding::percent_decode_str(name)
                    .decode_utf8()
                    .expect("valid schema reference");
                let name = decoded.replace("~1", "/").replace("~0", "~");
                *reference = json!(format!(
                    "#/components/schemas/{prefix}{}",
                    component_name(&name)
                ));
            }
            for (key, value) in fields {
                match key.as_str() {
                    "properties" | "patternProperties" | "dependentSchemas" | "$defs" => {
                        if let Some(children) = value.as_object_mut() {
                            for child in children.values_mut() {
                                *child = namespace(std::mem::take(child), prefix);
                            }
                        }
                    }
                    "allOf"
                    | "anyOf"
                    | "oneOf"
                    | "prefixItems"
                    | "items"
                    | "additionalProperties"
                    | "unevaluatedProperties"
                    | "unevaluatedItems"
                    | "propertyNames"
                    | "contains"
                    | "not"
                    | "if"
                    | "then"
                    | "else" => {
                        *value = namespace(std::mem::take(value), prefix);
                    }
                    _ => {}
                }
            }
        }
        Value::Array(items) => {
            for value in items {
                *value = namespace(std::mem::take(value), prefix);
            }
        }
        _ => {}
    }
    schema
}
