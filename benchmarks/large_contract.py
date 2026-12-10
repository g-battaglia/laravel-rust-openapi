#!/usr/bin/env python3
"""Compare published crates on a synthetic 78-route, 207-schema contract.

Run with Python 3 and Cargo on the same machine. No private API or data needed.
"""
import base64
import http.client
import json
import os
from pathlib import Path
import socket
import statistics
import subprocess
import tempfile
import time

VERSIONS = ("0.0.2", "0.0.3")
ROUTES = 78
SCHEMAS = 207
SOURCE = '''use laravel::prelude::*;
use laravel_rust_openapi::{ApiRouter,OpenApiServiceProvider};
use std::sync::OnceLock;
fn contract() -> &'static serde_json::Value {
    static DOCUMENT: OnceLock<serde_json::Value> = OnceLock::new();
    DOCUMENT.get_or_init(|| serde_json::from_str(include_str!("spec.json")).unwrap())
}
async fn item() -> Json<serde_json::Value> { Json(serde_json::json!({"id":1})) }
fn routes(router: &mut ApiRouter<'_>) {
    for i in 0..78 { router.contract_get(&format!("/items/{i}"), item); }
}
fn main() -> std::process::ExitCode {
    Application::configure().with_providers(|p| {
        p.add(OpenApiServiceProvider::new("Benchmark", "1", routes)
            .with_contract(contract()).schema_enabled(true));
    }).run()
}
'''


def spec():
    components = {}
    for i in range(SCHEMAS):
        components[f"Model{i}"] = {
            "type": "object",
            "properties": {f"field{j}": {"type": "string", "description": f"Synthetic field {j} of model {i}."} for j in range(12)},
        }
    paths = {}
    for i in range(ROUTES):
        paths[f"/api/items/{i}"] = {"get": {"operationId": f"item{i}", "responses": {"200": {"description": "OK", "content": {"application/json": {"schema": {"$ref": f"#/components/schemas/Model{i}"}}}}}}}
    return {"openapi": "3.1.0", "info": {"title": "Benchmark", "version": "1"}, "paths": paths, "components": {"schemas": components}}


def request(connection, route):
    connection.request("GET", route)
    response = connection.getresponse()
    body = response.read()
    assert response.status == 200, (route, response.status)
    return body


def run(binary):
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    url = f"http://127.0.0.1:{port}"
    env = {**os.environ, "APP_ENV": "local", "APP_URL": url, "APP_KEY": "base64:" + base64.b64encode(os.urandom(32)).decode()}
    started = time.perf_counter()
    process = subprocess.Popen([str(binary), "serve", "--host", "127.0.0.1", "--port", str(port)], env=env, cwd=binary.parent, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        deadline = time.monotonic() + 15
        while time.monotonic() < deadline:
            try:
                connection = http.client.HTTPConnection("127.0.0.1", port, timeout=2)
                try:
                    doc = json.loads(request(connection, "/openapi.json"))
                finally:
                    connection.close()
                break
            except OSError:
                if process.poll() is not None:
                    raise RuntimeError("Server exited before readiness")
                time.sleep(0.005)
        else:
            raise RuntimeError("Server did not become ready")
        assert len(doc["paths"]) == ROUTES and len(doc["components"]["schemas"]) == SCHEMAS
        result = {"boot_ms": 1000 * (time.perf_counter() - started), "binary_bytes": binary.stat().st_size}
        for route in ("/api/items/0", "/openapi.json"):
            connection = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
            samples = []
            for i in range(350):
                start = time.perf_counter()
                body = request(connection, route)
                if i >= 50:
                    samples.append(1000 * (time.perf_counter() - start))
            connection.close()
            result[route] = {"bytes": len(body), "p50_ms": statistics.median(samples), "p95_ms": sorted(samples)[int(0.95 * len(samples))-1], "requests_per_s": 1000 * len(samples) / sum(samples)}
        result["rss_kib"] = int(subprocess.check_output(["ps", "-o", "rss=", "-p", str(process.pid)]).strip())
        return result
    finally:
        process.terminate()
        process.wait(timeout=5)


def main():
    with tempfile.TemporaryDirectory(prefix="openapi-benchmark-") as tmp:
        root = Path(tmp)
        target = Path(os.environ.get("CARGO_TARGET_DIR", root / "target")).resolve()
        binaries = {}
        for version in VERSIONS:
            app = root / version
            (app / "src").mkdir(parents=True)
            name = "benchmark_" + version.replace(".", "_")
            (app / "Cargo.toml").write_text(f'''[package]
name="{name}"
version="0.1.0"
edition="2024"
[dependencies]
laravel={{package="laravel-rust",version="=0.3.0",default-features=false}}
laravel-rust-openapi="={version}"
serde_json="1"
''')
            (app / "src/main.rs").write_text(SOURCE)
            (app / "src/spec.json").write_text(json.dumps(spec()))
            subprocess.run(["cargo", "build", "--release", "--manifest-path", str(app / "Cargo.toml"), "--target-dir", str(target)], check=True)
            binaries[version] = target / "release" / name
        results = {version: [] for version in VERSIONS}
        for _ in range(3):
            for version in VERSIONS:
                results[version].append(run(binaries[version]))
        print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
