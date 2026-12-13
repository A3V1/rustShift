# RustShift

RustShift helps you verify a Python-to-Rust API migration. Capture the source API's responses, check the target against the same requests, reproduce mismatches, and compare performance. The local browser workspace, CLI, and MCP server use the same verification engine.

## Run the browser demo

Use a current Rust toolchain with Cargo and Python 3.13. Run the commands from the repository root. Use the same Python interpreter to install dependencies and start FastAPI.

### 1. Build and prepare the demo

```sh
python -m pip install -r examples/python-api/requirements.txt -r tools/corpus_generator/requirements.txt
cargo build --locked --bin rustshift --example rust-api
```

For a fresh demo, create the configuration and generate a corpus. If you already have a demo configuration and corpus, go to step 2. `init` protects an existing configuration, and `generate` replaces the configured corpus.

```sh
cargo run --locked --bin rustshift -- init
cargo run --locked --bin rustshift -- generate --count 100 --seed 0
```

The defaults use FastAPI on port 8000, Axum on port 3000, and `corpus.jsonl` for requests. The configuration may be YAML or JSON.

### 2. Start three processes

Run each command in its own terminal from the repository root, and leave the terminals running.

| Terminal | Command | URL |
| --- | --- | --- |
| Python source | `python examples/python-api/app.py` | [http://127.0.0.1:8000](http://127.0.0.1:8000) |
| Rust target | `cargo run --locked --example rust-api` | [http://127.0.0.1:3000](http://127.0.0.1:3000) |
| RustShift workspace | `cargo run --locked --bin rustshift -- ui` | [http://127.0.0.1:8484](http://127.0.0.1:8484) |

On Windows you can run the built target and UI directly with `.\target\debug\examples\rust-api.exe` and `.\target\debug\rustshift.exe ui`. This workflow uses the project build.

### 3. Verify in the browser

1. Open [the workspace](http://127.0.0.1:8484). It loads the configured corpus, and **Import JSONL** lets you supply one from a file.
2. Click **Capture baseline**, then **Verify target**. Review passed and failed cases in **Latest verification**.
3. If a case differs, open the mismatch group to see the request and saved differences. Use **Reproduce request** to retry it after a fix.
4. Once verification passes, use **Run benchmark** to compare throughput and latency. The table also flags unexpected responses during measurement.

If the target terminal shows no prompt, check [its digest endpoint](http://127.0.0.1:3000/digest?text=hello). A JSON response confirms Axum is serving requests. See the [troubleshooting guide](docs/project-guide.md#troubleshooting) for startup, Python, and port errors.

## Run the automated demo

After the dependency install and build above, run the smoke test. It starts its own services, verifies an injected failure and its reproduction, then checks the fixed target and writes `target/demo-benchmark.json`.

**PowerShell**

```powershell
python tests/smoke.py target/debug/rustshift.exe target/debug/examples/rust-api.exe --benchmark-output target/demo-benchmark.json
```

**Linux and macOS**

```sh
python tests/smoke.py target/debug/rustshift target/debug/examples/rust-api --benchmark-output target/demo-benchmark.json








```

## Verify your own API

For a quick browser check, click **Compare one request** at the top of the workspace. Enter the two API origins, choose a method, enter a path, and click **Compare**. Open **Request options** to send headers or a body. RustShift shows both responses and their differences without creating a verification run.

Set the `source` and `target` origins in your config and supply a [JSONL request corpus](docs/project-guide.md#prepare-a-request-corpus). RustShift can also generate cases for one operation from an OpenAPI document. Select a specific project with `--config path/to/rustshift.yaml`.

The terminal workflow uses the same configuration and saved baseline as the browser workspace.

```sh
cargo run --locked --bin rustshift -- baseline
cargo run --locked --bin rustshift -- verify
cargo run --locked --bin rustshift -- report --format terminal
cargo run --locked --bin rustshift -- benchmark --require-parity
```

`verify` exits with code `1` when a case differs. `benchmark --require-parity` still writes timing results to standard output and exits with code `1` if a measured response diverges or fails in transit.

## Documentation

- [Project guide](docs/project-guide.md) covers configuration, comparison rules, saved failures, upstream HTTP replay, MCP, and troubleshooting.
- [Case studies and measurements](docs/case-study.md) document the pinned Calculator API port, the 20,000-case REST and SSE evaluation, and how to reproduce the measurements.
- [Project journal](docs/project-journal.md) records dated decisions, failed experiments, fixes and where to resume.
- [NetBox walkthrough](docs/netbox-case-study.md) outlines the planned migration of the sites endpoint.
