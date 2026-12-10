# Preliminary performance comparison

Local macOS release builds of the 0.0.2 demo and the 0.0.3 candidate, with the default Swagger feature. Three series of sequential loopback HTTP requests to each of `/api/v1/articles` and `/openapi.json` (1,916 bytes). The median of the three run medians is shown below; first-launch startup was about 625 ms for both builds, so warm startup is reported separately.

| Metric | 0.0.2 | 0.0.3 candidate |
|---|---:|---:|
| Warm startup | 8.17 ms | 8.28 ms |
| API p50 | 0.0630 ms | 0.0628 ms |
| API p95 | 0.0726 ms | 0.0725 ms |
| API requests/s | 15,741 | 15,740 |
| Specification p50 | 0.0652 ms | 0.0605 ms |
| Specification p95 | 0.0727 ms | 0.0674 ms |
| Specification requests/s | 15,169 | 16,402 |
| Resident memory (median) | 19,376 KiB | 19,392 KiB |
| Executable | 26,228,224 bytes | 26,318,672 bytes |

These measurements are indicative, not a throughput guarantee. The implementation serializes the document once at registration and serves shared bytes rather than serializing a JSON value for every request.

## Large synthetic contract (published crates)

Run `python3 benchmarks/large_contract.py` to build two independent release consumers of the published crates and generate a fixture with 78 operations, 207 component schemas and a 208,291-byte JSON response. Each of three runs per version warms up for 50 requests and measures 300 sequential HTTP requests per URL on loopback. The versions are alternated. Results below are medians across runs, except warm startup (mean of two warm launches). Both builds use default crate features and Laravel 0.3.0.

| Metric | 0.0.2 | 0.0.3 |
|---|---:|---:|
| Warm startup | 9.41 ms | 8.47 ms |
| API p50 | 0.0683 ms | 0.0680 ms |
| API p95 | 0.0786 ms | 0.0865 ms |
| API requests/s | 14,579 | 14,334 |
| Specification p50 | 0.5528 ms | 0.0904 ms |
| Specification p95 | 0.5777 ms | 0.0992 ms |
| Specification requests/s | 1,808 | 11,109 |
| Resident memory (median) | 25,200 KiB | 23,616 KiB |
| Executable | 24,727,184 bytes | 24,835,744 bytes |

On this fixture the specification response has about 6.1× lower median latency (84% reduction), with similar median API latency. These are local macOS measurements, not concurrent-load results, and do not compare optional renderer assets or an application without documentation.
