# RustShift project journal

**Resume here (20 December 2026).** Use `rustshift demo` for a temporary walkthrough. The [migration tools](migration-tools.md) describe run compatibility, data handling, traffic shadowing and local testing. The [expanded NetBox experiment](netbox-case-study.md#extended-experiment) adds validation and permission cases to the original study.

This journal records decisions, experiments and outcomes. Dates use India time. The [project guide](project-guide.md) explains how to build and operate RustShift. The [case studies](case-study.md) contain the longer experiments.

## Knowledge transfer checklist

Use a fresh checkout and a separate test directory. A new maintainer should be able to complete these tasks without the original developer's local databases or build outputs.

1. Follow the [README quickstart](../README.md#run-the-browser-demo) and confirm the fixed demo passes 100 requests. Explain which files store requests, expected responses and run history.
2. [Trace one request](project-guide.md#trace-one-request-in-the-rust-code) from the CLI through HTTP capture, comparison and storage. Use the [implementation map](project-guide.md#implementation-map) to find the corresponding tests.
3. Run the [NetBox regression demo](netbox-case-study.md#present-the-migration). Confirm 18, 17 and 18 passes. Inspect the failed run using its local ID and explain why HTTP 200 was insufficient.
4. Open the [benchmark report](netbox-benchmark.md) from the saved JSON. Explain the two-route scope, the separate database CPU measurement and the limitations of short memory samples.
5. Review the [CI workflow](../.github/workflows/ci.yml). The NetBox CI job runs the separate crate tests with `cargo test --locked --manifest-path examples/netbox/Cargo.toml` because the root Cargo commands do not cover that crate.

## 2026-12-08 | Initial repository

Commit `58674e1` contains the README and Git ignore rules. Run `git show --stat 58674e1` to inspect the starting point. This was the only commit available when we compiled this history. It does not establish when individual features were built.

## Existing work reviewed on 2026-12-13 | Build dates unknown

We wanted a way to check whether clients would see the same behavior after moving a Python API to Rust. The repository implements that check in four steps.

1. **Define the workload.** A JSONL corpus gives each request an ID, method and path. The bundled Python generator can produce repeatable cases from a seed. See [corpus preparation](project-guide.md#prepare-a-request-corpus).
2. **Capture expected behavior.** Run the original service and save its responses with `baseline`. This lets us repeat verification without calling the original service each time.
3. **Compare the port.** Run `verify` against the Rust service. RustShift compares status, selected headers and bodies. It saves results in SQLite and groups differences by fingerprint. The CLI and browser use the same files.
4. **Investigate and measure.** Use `inspect` for the saved evidence and `reproduce` for a fresh target request. Benchmark after checking parity. See the [implementation map](project-guide.md#implementation-map) to follow this through the code.

Two earlier experiments are documented in the repository. Their original run dates are unknown. We did not rerun them while compiling this journal.

| Experiment | What the earlier report established | Reproduce |
| --- | --- | --- |
| Calculator | The scoped Axum port matched 34/34 numeric cases with seed 2026. Timestamps and request UUIDs were excluded. | [Pinned upstream and commands](case-study.md#reproduce-the-calculator-check) |
| Digest | The fixed port matched 20,000/20,000 REST and SSE cases with seed 2718. A separate deliberate bug changed `/sha256`. | [Measurements](case-study.md) and [bug walkthrough](project-guide.md#practice-with-a-deliberate-digest-bug) |

## 2026-12-13 | Tested a public API

**Question.** Can RustShift catch a response difference when a live service returns HTTP 200?

We put two expected responses in [examples/public-api/expected/todos](../examples/public-api/expected/todos) and two GET requests in [corpus.jsonl](../examples/public-api/corpus.jsonl). The local server supplied the baseline. JSONPlaceholder was the live target. The [configuration](../examples/public-api/rustshift.json) excluded header equality and sent one request at a time.

| Local run | Outcome | Finding |
| --- | --- | --- |
| 1 | 0/2 passed | Python served extensionless files as `application/octet-stream`. For `todo-1`, the compact local body was 68 bytes and the formatted live body was 83 bytes. Both returned 200. |
| 2 | 2/2 passed | We served the same values as JSON using [reference.py](../examples/public-api/reference.py) on port 8766, recaptured the baseline and verified again. |

**Lesson.** Even with header comparison disabled, the baseline media type determines whether RustShift can compare JSON structurally. Check that before changing comparison rules.

### Revisit the evidence

From the repository root in PowerShell, these commands read the original local database without sending requests.

```powershell
$cli = '.\target\debug\rustshift.exe'
$config = '.\examples\public-api\rustshift.json'
& $cli --config $config report --run-id 1 --format terminal
& $cli --config $config inspect --run-id 1 --case todo-1
& $cli --config $config report --run-id 2 --format terminal
```

We rechecked both reports on 13 December. Run IDs belong to `target/public-demo.sqlite`. Cleaning the build directory can remove that evidence. On a fresh checkout, [repeat the demo](project-guide.md#test-a-live-public-api) and use the new run IDs. The intentional browser edit to `/completed` remains an untested exercise.

## 2026-12-13 | Chose NetBox

The public demo proved we could check two live responses against fixtures. We wanted to go further and migrate real business logic. A public API such as GitHub exposes responses without necessarily exposing the implementation. An open-source service lets us inspect the original code and control the test data.

We considered Mealie, Healthchecks, HTTPBin, Pretix, Open Library, Paperless-ngx and NetBox. We chose NetBox. Its sites endpoint gives us a small starting point with pagination, filters and related objects. The [migration plan](netbox-case-study.md) explains how to test those behaviors and what evidence to collect.

## 2026-12-13 | Prepared the GitHub handoff

The docs allowlist excluded this journal and the NetBox plan. We changed it to include Markdown files and added ignore rules for local environment files, keys and SQLite databases. The two public demo requests and their expected responses belong in Git. Generated baselines and verification databases stay local.

We ran the [CI checks](../.github/workflows/ci.yml) locally on Windows with Cargo 1.100.1 and Python 3.13. Formatting, Clippy, all Rust test targets, the example builds and the browser workspace HTTP test passed. The smoke test matched 100/100 cases. The Python tests used dependencies already installed under `target/python`. A clean Linux run remains for GitHub Actions.

## 2026-12-13 | Built a read-only slice of the NetBox sites API

We chose the exact projection `fields=id,name,slug,status` to exercise a nested status object, filtering and pagination without claiming parity for every NetBox field. The [Axum package](../examples/netbox/Cargo.toml) uses SQLx with PostgreSQL and has its own lockfile. The main RustShift binary still uses SQLite for run history.

Docker Desktop failed to mount its WSL data disk and C: reported no free space. We switched to a native Windows setup with temporary data and dependency caches on D:. We downloaded the upstream 4.4.10 source archive and supplied an external settings module. For this machine we resolved Python dependency hashes from PyPI and installed the wheels from a mirror with hash checks because the direct downloads stalled. The [setup script](../examples/netbox/setup.ps1) uses the default Python index.

We used Python 3.13, PostgreSQL 16.4 and a disposable Redis 3.0.503 process. The Redis client warned about falling back to RESP2. The [runner](../examples/netbox/run.py) generates fresh credentials, applies Django migrations, seeds synthetic sites and starts the two services. See the [walkthrough](netbox-case-study.md) for the exact commands. The Rust pagination test and Clippy passed. The six-case corpus on Windows had SHA-256 `123C0C66639FFFD9FE1217C87BB8D24DD20612BD54FE6B312AECF52E41D5A674` after normalizing line endings to LF.

### Saved NetBox results

| Run | Passed | Observation |
| --- | --- | --- |
| 1 | 6/6 | The four projected fields, pagination links, HTTP status and content type matched the local NetBox service. |
| 2 | 5/6 | With the deliberate offset bug, only `sites-next` failed. RustShift recorded eight JSON differences. At `/results/0/name`, NetBox returned London East and Rust returned Amsterdam. |
| 3 | 6/6 | Restarting the Rust service with normal offset handling restored parity against the same baseline. |

These IDs are local to `examples/netbox/target/sites.sqlite`. The run used the CLI with `--regression`. We checked the six site names, both two-row pages, four active rows, two London results and an empty search. The temporary services stopped after verification. The browser session and performance comparison remain untested.

## 2026-12-13 | Expanded NetBox to full site lists and detail

Starting from repository revision `69c43f1` and the uncommitted six-case example, we retried Docker Desktop. Engine 29.10.1 was available. The [Compose project](../examples/netbox/compose.yaml) runs NetBox 4.4.10, PostgreSQL 16 and Redis 7 using pinned image digests. RustShift and the Axum port run on the Windows host.

We extended the [seed](../examples/netbox/seed.py) with a group, tenant, ASN, tag, coordinates, time zone and a scoped prefix for London West. The Rust role now has read access to the tables needed for these relationships. The [SQL query](../examples/netbox/src/sites.sql) selects the page and counts matching rows in a single statement, then serializes complete sites. Rust handles requested field selection, pagination links and the missing-site response.

We kept the original six requests and added four full list checks, six full detail checks, a partial detail and a missing ID. In local run 4, only 7/18 passed. The saved differences for `site-west` and `site-unassigned` showed what needed to change.

| Difference | Correction |
| --- | --- |
| Coordinates appeared as strings | Preserve JSON numbers from PostgreSQL. |
| A missing time zone appeared as an empty string | Convert the blank value to null. |
| Nested region and group counts showed actual membership | Match the [nested serializer defaults](https://github.com/netbox-community/netbox/blob/v4.4.10/netbox/dcim/api/serializers_/sites.py) for this response. NetBox omits the count annotation on these nested objects. |
| Tags included description but lacked a display link | Use the embedded tag representation observed on the sites endpoint. |

We rebuilt the port and reran `verify` against the same baseline. Run 5 passed 18/18 without excluding any JSON paths. The missing-site case returned HTTP 404 on both sides. The [walkthrough](netbox-case-study.md) includes the exact build, regression and inspection commands.

### Fresh Docker regression check

From the repository root we ran `py -3.13 examples/netbox/run.py --docker --regression`. The runner created a new Compose project, applied the migrations, seeded six sites, captured 18 responses and stopped the services after these checks.

| Local run | Passed | Result |
| --- | --- | --- |
| 6 | 18/18 | A fresh database reproduced the corrected result. |
| 7 | 17/18 | Only `sites-next` failed. The broken offset returned Amsterdam and Delhi in place of London East and London West. |
| 8 | 18/18 | Normal offset handling restored all matches against the run 6 baseline. |

Inspect the eight recorded differences locally with `.\target\debug\rustshift.exe --config examples/netbox/rustshift.json inspect --run-id 7 --case sites-next`. The dashboard HTTP endpoint also returned the 18-case project and run 5 summary before the fresh run. Formatting, both pagination tests and Clippy passed for the NetBox crate. The expanded corpus SHA-256 with LF line endings is `1fc4589d4a0246a386374aa9627730b3467575dd22a4ffad64f6bc41489793a1`.

## 2026-12-13 | Measured NetBox and Rust under the same Docker limits

The interactive demo runs Django's development server in Docker and a debug Rust binary on Windows. For timing we used separate Linux application containers with the same CPU quota and memory limit. NetBox used NGINX Unit and Rust used an optimized build. Both read the same PostgreSQL data. We measured PostgreSQL CPU separately because the Rust port builds nested responses in SQL.

We added mean latency to RustShift's CLI and dashboard, tested the timing summary and ran the UI HTTP test. We built the image and started the Compose source separately, then invoked the [benchmark runner](../examples/netbox/benchmark.py) against that project. The [repeat instructions](netbox-benchmark.md#repeat-the-experiment) combine those steps. We removed the benchmark containers and volumes after the run.

The preflight matched 540/540 responses. All 6,480 timed requests matched across three batches per API at each concurrency. Median throughput at concurrency 1 was 7.26 requests/s for NetBox and 328.25 for Rust. At concurrency 8 it was 9.75 and 1,440.12 respectively. The [saved samples](../examples/netbox/results/2026-12-13.json) include every batch. We recomputed the medians from them and checked the HTML report in Edge. The Rust batches at concurrency 8 had only five memory samples each. These figures describe a two-route port on a small synthetic dataset.

## 2026-12-13 | Prepared the public quickstart and handoff

We reorganized the [README](../README.md) around installing the CLI, checking an existing API pair and running the optional examples. We used the saved NetBox pagination failure for the [dashboard screenshot](../assets/rustshift-workspace.png). The local locked installation succeeded, with Cargo warnings about yanked Serde packages. We verified the example workflow with temporary services, checked local documentation links and ran the automated demo with 100/100 passing cases.

At handoff review, the latest local NetBox report was run 13 with 18/18 matches. The saved benchmark contained 6,480 requests with zero unexpected responses or transport errors. These checks used local evidence. The new files still needed to be committed, published and tested from a fresh clone.

## 2026-12-20 | Readiness and larger workloads

Added versioned verification history, streaming verification, dashboard history and exports, imports, scenarios, minimization, local traffic shadowing and build workflows. The native NetBox run exercised 27 cases on 10,000 sites, detected four deliberate changes and returned to full parity. The [Docker benchmark on 10,000 sites](netbox-benchmark.md#larger-inventory) matched all 2,880 timed responses. A separate [local scale test](migration-tools.md#local-scale-results) measured RustShift on 10,000 and 100,000 digest requests.

## Add an entry after each milestone

Copy this block under the last dated entry. Update the resume note above when the next task changes. Keep tokens, private inventory and raw credentials out of the journal.

```markdown
## YYYY-MM-DD | Milestone

- Goal and reason for the decision
- Starting revision, service versions and data snapshot
- Changes made and links to relevant files
- Commands run, from which directory, with any secrets redacted
- Observed result, run ID, case counts and link to durable evidence
- Failure, diagnosis, fix and retest result if applicable
- Remaining uncertainty and next action
```
