# Migrating NetBox sites to Rust

On 13 December 2026 the Rust port matched all 18 requests against NetBox 4.4.10. The first attempt matched 7. See the [development journal](project-journal.md) for the changes between runs.

The [Axum service](../examples/netbox/src/main.rs) implements `GET /api/dcim/sites/` and `GET /api/dcim/sites/{id}/` against the same synthetic PostgreSQL data as NetBox. The list and detail routes return all 29 site fields by default. A client can also select fields. The rest of NetBox remains outside this port.

## Run with Docker Desktop on Windows

Use PowerShell from the repository root with Linux containers running, Docker Compose v2 or later, Cargo and Python 3.13. The Docker runner uses the Python standard library. It does not require the native NetBox environment.

```powershell
cargo build --locked --bin rustshift
cargo build --locked --manifest-path examples/netbox/Cargo.toml
py -3.13 .\examples\netbox\run.py --docker --regression
```

The first run downloads three images. Each session applies the upstream Django migrations to a new database, which can take several minutes. The [Compose file](../examples/netbox/compose.yaml) pins NetBox, PostgreSQL and Redis by digest. The [runner](../examples/netbox/run.py) generates temporary credentials, starts a uniquely named Compose project and launches the Rust service on the host. It removes that project's containers and volumes on normal exit.

| Service | Address | Role |
| --- | --- | --- |
| NetBox | http://127.0.0.1:18080 | Reference API |
| Axum | http://127.0.0.1:13000 | Replacement sites API |
| PostgreSQL | 127.0.0.1 port 15432 | Shared synthetic inventory, read-only access for Rust |
| Redis | Internal Compose network | NetBox cache and queues |
| RustShift | http://127.0.0.1:8484 | Optional browser workspace |

NetBox allows anonymous site reads in this [local configuration](../examples/netbox/demo_config.py). Use only synthetic data on a trusted machine. The Rust service uses a separate database role with SELECT on the tables needed by the [sites query](../examples/netbox/src/sites.sql). Neither service implements a production access policy in this demo.

## Present the migration

For the browser demo run the following command after the build steps. It performs one verification and keeps the services running.

```powershell
py -3.13 .\examples\netbox\run.py --docker --ui
```

1. Open [London West in NetBox](http://127.0.0.1:18080/api/dcim/sites/1/?format=json) and [the Rust response](http://127.0.0.1:13000/api/dcim/sites/1/). Compare the nested region, group, tenant, ASN, tag, coordinates and prefix count. Both sides emit links with the reference origin so RustShift can compare complete URLs.
2. Open [RustShift](http://127.0.0.1:8484). Review the latest verification. Click **Verify target** to repeat the comparison against the same baseline.
3. Stop the session with Ctrl+C before launching another. Use `--docker --regression` to run the automated exercise. It expects 18 passes, then 17, then 18. The broken service ignores the offset when selecting rows. It returns Amsterdam and Delhi on page two instead of London East and London West. The runner inspects the failure, restarts the corrected service and verifies the same baseline.
4. Read the saved report after shutdown. Replace 4 with a failed run ID from your own database. The first recorded failure for `site-west` was run 4 on the development machine. For the deliberate pagination failure use `sites-next` and its run ID.

```powershell
$cli = '.\target\debug\rustshift.exe'
$config = '.\examples\netbox\rustshift.json'
& $cli --config $config report --format terminal
& $cli --config $config inspect --run-id 4 --case site-west
```

RustShift stores results in `examples/netbox/target/sites.sqlite`. Each new session replaces `sites-baseline.jsonl` in that directory because the timestamps are fresh. The verifier compares HTTP status, content type and structural JSON. It ignores no JSON paths.

## What the 18 requests cover

The [seed script](../examples/netbox/seed.py) creates two regions and six sites. London West has the richest set of relationships. Unassigned has no region. The [corpus](../examples/netbox/corpus.jsonl) exercises the following behavior.

| Requests | Expected behavior |
| --- | --- |
| 6 original list checks | Project four fields, follow two pages, filter four active sites, find two London sites and handle an empty result |
| 4 complete list checks | Return all sites, filter planned sites, find the LON-01 facility and order by descending name with a page limit |
| 6 complete detail checks | Retrieve each seeded record by ID with all 29 fields, including null values, related objects and counts |
| 1 projected detail | Return ID, name, region and tenant |
| 1 missing detail | Match HTTP 404 and the JSON error message |

Passing these cases establishes parity for this workload. Other filters, invalid query validation, authorization, translated labels, custom field definitions, arbitrary sorting and production performance have not been verified. The interactive demo uses a Django development server. For timing, use the [separate Docker benchmark](netbox-benchmark.md) with NGINX Unit and release-built Rust.

## Native Windows fallback

The original Windows setup remains available without Docker. It uses an older Redis 3.0.503 binary, embedded PostgreSQL 16.4, the NetBox 4.4.10 archive and a prebuilt psycopg driver. It also needs uv, curl.exe and tar.exe. The expanded corpus was tested with Docker. The native fallback previously ran the six-case projection.

```powershell
powershell.exe -NoProfile -File .\examples\netbox\setup.ps1
.\target\nb-env\Scripts\python.exe .\examples\netbox\run.py --regression
```

## Extended experiment

The extended runner uses a separate workspace at `examples/netbox/target/extended`. It adds 9,994 synthetic warehouses, five page offsets up to 10,001, a projected region list, an invalid status, an invalid token and an anonymous POST with an empty object. Use the disposable fixture provided by the runner. The port rejects writes and unsupported credentials. It does not implement NetBox's general authorization model.

```powershell
cargo build --locked --bin rustshift
cargo build --locked --manifest-path examples/netbox/Cargo.toml
py -3.13 examples/netbox/run.py --docker --extended
```

For an installed native environment, run `target/nb-env/Scripts/python.exe examples/netbox/run.py --extended`. The runner captures once and exercises each deliberately broken target in isolation. It checks the named failing case and verifies the restored target against the same baseline.

### Observed on 20 December 2026

The Windows native run matched 27 of 27 requests at concurrency 8 before and after the four changes. [Saved mutation counts](../examples/netbox/results/2026-12-20-mutations.json) show the following results.

| Deliberate change | Failing cases | Example case |
| --- | ---: | --- |
| Ignore the page offset | 6 | `sites-next` |
| Remove status filtering | 2 | `sites-planned` |
| Omit the slug | 15 | `site-west` |
| Allow an invalid test token | 1 | `invalid-token` |

This tests four specific changes. The failure counts overlap across runs. The port only supports the region projection `fields=id,name,slug`. A correct denial for a synthetic request says nothing about privileges granted to a real authenticated account.
