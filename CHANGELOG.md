# Changelog

## 0.0.4

- Optional typed headers and cookies, and explicit UTF-8 text and binary request bodies using Laravel's body limits.
- Group-level documentation tags and security requirements, with operation overrides taking precedence; document and info metadata builders.
- Describe both plain and keyed Laravel JSON streams; document native JSON input errors and detect case-insensitive header collisions.
- Preserve explicit Schemars constraints and existing `JsonSchema` derives in DTO macros.
- Expanded integration tests and reproducible large-contract benchmark.

## 0.0.3

- Optional DTO attribute macros for Laravel input, query and output models, with selected static validation constraints reflected in the schema.
- Typed form, multipart, upload, header and cookie contracts; static JSON response statuses and explicit result alternatives.
- Additional Laravel HTTP response and dependency types, multi-method routes and operation metadata.
- Typed security schemes and requirements (documentation only, not authorization).
- Cached specification bytes with conditional HTTP requests, optional locally hosted ReDoc and Scalar renderers.
- `openapi:check` to compare documented method/path pairs with the final route table, and checks for duplicate IDs, local references and security requirements.
- Existing imported contracts and typed route registration remain supported.

## 0.0.2

Imported OpenAPI 3.1 contracts, root routes, optional documentation and aliases, security metadata and shared CLI export.

## 0.0.1

Initial typed route registration, OpenAPI generator and bundled Swagger UI.
