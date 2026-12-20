# NetBox sites benchmark

[Jump to the 10,000-site follow-up](#larger-inventory) for results with the streaming runner.

**13 December 2026.** All 6,480 timed responses matched the NetBox baseline. At eight requests in flight, the Rust sites port handled 1,440 requests/s compared with 9.75 for NetBox. The [12 measured batches](../examples/netbox/results/2026-12-13.json) include 360 expected 404s and zero transport errors.

**Interpretation.** This is a comparison of a full NetBox instance with a two-route implementation on six records. The [Rust query](../examples/netbox/src/sites.sql) builds nested JSON directly in PostgreSQL. The port omits much of NetBox's middleware, permissions, extensibility and query behavior. Those design differences are part of the result. The measurements do not isolate the effect of the programming language.

## Throughput and latency

Values are medians of three batches per service and concurrency level. All latency columns are in milliseconds.

| In flight | API | Requests/s | Mean | P50 | P95 | P99 |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 1 | NetBox | 7.26 | 137.76 | 138.06 | 180.70 | 506.18 |
| 1 | Rust sites | 328.25 | 3.04 | 2.74 | 5.46 | 6.13 |
| 8 | NetBox | 9.75 | 786.05 | 755.34 | 1,272.51 | 1,422.64 |
| 8 | Rust sites | 1,440.12 | 4.10 | 3.77 | 7.46 | 8.71 |

The throughput ratios were 45.2 times at concurrency 1 and 147.8 times at concurrency 8. At eight in flight the three NetBox batches ranged from 9.55 to 9.98 requests/s. The Rust batches ranged from 1,437 to 1,561 requests/s.

## Resource use

| In flight | API | API CPU, % of one core | API CPU ms/request | PostgreSQL CPU ms/request | Sampled peak API anonymous MiB |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1 | NetBox | 52.0 | 72.014 | 73.963 | 241.39 |
| 1 | Rust sites | 14.5 | 0.453 | 1.825 | 1.26 |
| 8 | NetBox | 99.8 | 102.598 | 87.482 | 243.76 |
| 8 | Rust sites | 47.6 | 0.376 | 2.261 | 1.31 |

At concurrency 8, NetBox used nearly its entire one-core allocation. PostgreSQL consumed more CPU per request than the Rust application itself. The Rust batches at this level took only 0.35 to 0.38 seconds of HTTP time. Each had five memory observations, so short peaks may have been missed. Use longer trials and a larger dataset before estimating capacity.

The machine had an AMD Ryzen 7 6800H. Docker Desktop reported Engine 29.10.1, 16 logical CPUs, 7.38 GiB of VM memory and cgroup v2. The measured build used Rust 1.100 and NetBox's Python 3.12 runtime.

To open an offline report from the saved data without starting Docker, run these commands from the repository root.

```powershell
py -3.13 examples/netbox/report.py examples/netbox/results/2026-12-13.json
Start-Process .\examples\netbox\results\2026-12-13.html
```

## Repeat the experiment

Start Docker Desktop with Linux containers and Compose v2. Stop the interactive demo first to free ports 18080, 13000 and 15432. From the repository root in PowerShell with Rust and Python 3.13 installed, run the following commands.

```powershell
cargo build --release --locked --bin rustshift
py -3.13 examples/netbox/benchmark.py
```

Allow time for the first image build, Django migrations and repeated requests. The runner prints each measured throughput and writes `benchmark.json` and `benchmark.html` to `examples/netbox/target/`. It creates a separate Compose project, uses a temporary baseline and database, then removes the project's containers and volumes. The interactive demo's run history is unchanged.

Open the HTML report to compare both concurrency levels. Expand **Show all 6 timed batches** to inspect run-to-run variation. Each chart has its own scale. To regenerate the report from the latest local JSON without running Docker, use `py -3.13 examples/netbox/report.py`.

To view the medians in PowerShell, run the following command.

```powershell
(Get-Content examples/netbox/target/benchmark.json -Raw | ConvertFrom-Json).medians | Format-Table
```

## What was measured

The [runner](../examples/netbox/benchmark.py) expands the [18 requests](../examples/netbox/corpus.jsonl) into 30 ordered cycles with distinct IDs. It records the original responses and verifies the port before timing. Each batch has 510 expected HTTP 200 responses and 30 expected HTTP 404 responses for the missing site. RustShift checks status, content type and structural JSON against the baseline, including the error body. Any mismatch or transport error stops the experiment.

Each concurrency level starts with a full unmeasured batch per API. Three timed pairs follow. NetBox goes first in pairs one and three, and Rust goes first in pair two. Each service receives the same requests sequentially at concurrency 1 and with up to eight in flight at concurrency 8. RustShift creates a new client per batch and uses connection pooling within it. This is a closed-loop workload. A request starts when a slot is available.

The [Compose overlay](../examples/netbox/benchmark.yaml) gives each application one CPU of quota and 1 GiB of memory. NetBox 4.4.10 runs under [NGINX Unit](../examples/netbox/unit.json) with one process and eight threads. Axum runs a [release build](../examples/netbox/Dockerfile) with one Tokio worker. Both expose loopback ports through Docker Desktop and query the same six synthetic sites in PostgreSQL 16. NetBox also uses Redis 7. The client runs on the Windows host.

### Reading the measurements

- Throughput uses the elapsed time of the HTTP batch. Latency includes the request through the last response body byte. The arithmetic mean and nearest-rank percentiles are calculated within a batch. The summary reports the median of each metric across three batches. Its p99 is the median of three p99 values.
- API CPU per request uses the change in the container's cgroup v2 `usage_usec` divided by the batch size. CPU utilization uses that change divided by elapsed time, with 100% representing one core. The monitoring window surrounds the RustShift process, so it includes client setup and response comparison time. HTTP throughput and latency exclude that extra time.
- Memory is sampled anonymous memory from `memory.stat` in each API container at the beginning, roughly every 100 ms and at the end. It includes worker processes and the small monitoring shell, excludes file-backed pages, and can miss brief peaks. The table reports the median of the sampled peaks. It is not total system RAM.
- PostgreSQL CPU is measured separately over the batch window. Redis, Docker infrastructure and client CPU are excluded. These are warm, read-only measurements with a small dataset. They cannot establish production capacity, overall infrastructure savings or performance at larger data sizes.

## Larger inventory

On 20 December 2026, the Docker benchmark used 10,000 synthetic sites, eight concurrent requests and the same 18 read-only cases. The [four saved batches](../examples/netbox/results/2026-12-20.json) cover 40 cycles per batch and two timed batches per service. The preflight matched 720/720 cases. All 2,880 timed responses matched, including 160 expected HTTP 404 responses. No transport errors occurred. The [27-case mutation study](netbox-case-study.md#extended-experiment) tests correctness separately.

| API | Requests/s | Mean ms | P95 ms | API CPU ms/request | DB CPU ms/request | Sampled peak API anonymous MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| NetBox | 7.15 | 1116.25 | 1841.12 | 139.85 | 95.07 | 240.61 |
| Rust sites | 120.89 | 64.54 | 297.43 | 1.03 | 62.34 | 2.15 |

Each value is the median across the two runs. Both applications had the same container limits. NetBox ran first in the first timed pair and Rust ran first in the second pair. The streaming runner includes baseline parsing and response comparison in batch throughput. Per-request latency ends at the last response body byte.

The specialized Rust port still handles only two routes. The inventory size, runner and host load changed from the earlier experiment. Other builds ran on the same host during part of this experiment. These results describe the two implementations under this workload.

Reproduce the workload from the repository root in a fresh PowerShell session with Docker Desktop running.

```powershell
cargo build --locked --release --bin rustshift
$env:NB_SITE_COUNT="10000"
$env:RUSTSHIFT_CYCLES="40"
$env:RUSTSHIFT_LEVELS="8"
$env:RUSTSHIFT_REPEATS="2"
py -3.13 examples/netbox/benchmark.py
```

The runner saves the raw results and HTML report in `examples/netbox/target/benchmark-10000.json` and `benchmark-10000.html`.
