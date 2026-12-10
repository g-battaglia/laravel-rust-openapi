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

These measurements are indicative, not a throughput guarantee. They do not measure concurrent clients, a large contract, the optional renderer assets, or an application without documentation. The implementation serializes the document once at registration and serves shared bytes rather than serializing a JSON value for every request.
