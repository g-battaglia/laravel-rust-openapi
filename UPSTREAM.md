# Proposal: optional typed route metadata in Laravel Rust

This is a design proposal for future framework integration, not an official Laravel API or an upstream pull request.

## Motivation

The package provides a workable code-first experience on Laravel 0.3 without changing the framework. Its only architectural compromise is an opt-in wrapper around `Router`. The public `RouteTable` exposes the final URI, HTTP methods and handler identity but cannot recover a function's erased input and output types. A ServiceProvider alone therefore cannot generate schemas for arbitrary pre-existing routes.

## Proposed extension

1. At registration, allow an opt-in typed metadata producer alongside the existing `Handler<T>` implementation, before the async function signature is erased into a `MethodRouter`.
2. Attach the metadata to `Route` and carry it through prefix, resource and domain composition. Expose it via the finalized `RouteTable`, with a supported accessor in the application/console/provider lifecycle.
3. Keep the HTTP crate independent of OpenAPI document generation. Feature-gate any built-in schema traits or dependency on Schemars. The package should consume the resulting metadata and continue to own OpenAPI assembly, UI, configuration and export.

Stable Rust cannot automatically choose a specialized implementation for arbitrary types which might or might not implement `JsonSchema`. Avoid globally strengthening the existing `Handler<T>` bounds: HTML pages, raw `Request` endpoints, custom extractors and routes with opaque response values must remain valid. A separate opt-in typed registration method or documented route group is a feasible first hook; replacing every ordinary `router.get` with schema-aware behavior is not guaranteed without a further framework design decision.

## Compatibility and tests

Preserve `route:list`, URL generation, existing public handler signatures and default build dependencies. Test resource-generated routes, nested prefixes, multiple registrations of the same function, custom bindings, middleware, opaque routes and independent app instances. Let consumers override security and dynamic errors without altering runtime behavior.

Discuss this extension with maintainers before choosing a public interface or proposing an upstream change. No upstream PR is opened by this repository.
