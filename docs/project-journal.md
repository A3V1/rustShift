# RustShift project journal

**Resume here (13 December 2026).** We chose NetBox for our next migration. The first task is to run an unchanged local NetBox instance and capture a successful sites list. Follow the [NetBox walkthrough](netbox-case-study.md). No NetBox service, port or benchmark has been built yet.

This journal records decisions, experiments and outcomes. Dates use India time. The [project guide](project-guide.md) explains how to build and operate RustShift. The [case studies](case-study.md) contain the longer experiments.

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
