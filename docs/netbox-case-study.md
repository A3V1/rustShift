# NetBox migration walkthrough

**Decision recorded 13 December 2026. Status: planned.** We selected NetBox and scoped the first experiment. All steps below are pending. Record actual commands, versions, dates and results in the [project journal](project-journal.md) as work proceeds.

## What counts as success?

For a fixed dataset and a defined set of GET requests, can a Rust client-facing endpoint return the same status, selected headers and JSON as NetBox? Start with `GET /api/dcim/sites/`. A successful check covers only the cases we ran.

| Proposed component | Role |
| --- | --- |
| Unmodified NetBox, Django REST Framework, localhost port 8000 | Reference behavior |
| PostgreSQL with synthetic inventory | Stable data for both services |
| Rust, Axum and SQLx, localhost port 3000 | Read-only implementation of the selected route |
| RustShift, browser port 8484 | Capture, comparison, failure inspection and measurement |

## 1. Establish the reference

- [ ] Choose a tagged [NetBox Docker deployment](https://github.com/netbox-community/netbox-docker) and compatible [NetBox release](https://github.com/netbox-community/netbox). Record both versions, image digests, port mappings and startup commands. Keep upstream code unchanged.
- [ ] Use a separate local test database. Create two regions, several sites with distinct names and statuses, and one site without a region. Include enough sites for two pages. Save the seed procedure and IDs. Freeze writes during comparisons.
- [ ] Check the [REST API guide](https://docs.netbox.dev/en/stable/integrations/rest-api/) against the installed version. Use a local test identity with read access. Verify the first response is HTTP 200 and contains the seeded sites. Keep credentials out of committed files and review saved requests for sensitive headers before sharing.

**First checkpoint.** Save a sanitized example response and note the first page's IDs, total count and next link. Two matching authorization errors would give misleading parity.

## 2. Define and capture the workload

Create a separate `examples/netbox/` workspace for the config, corpus, seed scripts and Rust service. Follow [Configure a migration](project-guide.md#configure-a-migration). Give this experiment its own baseline and SQLite paths. Set NetBox as source and Axum as target.

Start the corpus with these proposed lines. Confirm the filters and ordering against the pinned release.

```jsonl
{"id":"sites-list","method":"GET","path":"/api/dcim/sites/"}
{"id":"sites-first","method":"GET","path":"/api/dcim/sites/?limit=2&ordering=name"}
{"id":"sites-next","method":"GET","path":"/api/dcim/sites/?limit=2&offset=2&ordering=name"}
{"id":"sites-active","method":"GET","path":"/api/dcim/sites/?status=active"}
{"id":"sites-search","method":"GET","path":"/api/dcim/sites/?q=London"}
```

Seed a London site for the search. Check that the active filter excludes at least one row. Capture the baseline once, then review the returned records. Record the corpus hash, snapshot ID and comparison settings before implementing the port.

## 3. Build and compare the Rust endpoint

- [ ] Trace NetBox's [DCIM implementation](https://github.com/netbox-community/netbox/tree/main/netbox/dcim) at the chosen release. Follow the view, filter, serializer and model to identify ordering, pagination defaults, related objects and nullable fields.
- [ ] Implement the list handler with Axum and SQLx. Use a read-only database role and the same frozen records. Limit this prototype to the test identity and document any permission behavior outside the scope.
- [ ] Check absolute URLs in pagination and nested objects. Configure the expected public base URL where appropriate. Preserve checks on paths and query parameters. Document any exclusions and why they are safe for the experiment.

Once the planned config and corpus exist, run these commands from the repository root. Capture during step 2. Reuse that baseline during step 3.

```powershell
$cli = '.\target\debug\rustshift.exe'
$config = '.\examples\netbox\rustshift.json'
& $cli --config $config baseline
# Start the Rust service before verification.
& $cli --config $config verify
& $cli --config $config report --format terminal
& $cli --config $config mismatches
```

## 4. Demonstrate a regression

After the first clean run, temporarily make the Rust handler ignore the offset. Verify again against the unchanged baseline. Inspect `sites-next` and compare page IDs. Restore the correct handler, restart it, reproduce the saved case and rerun the full corpus. Record all three run IDs and actual counts. See [failure inspection](project-guide.md#inspect-and-reproduce-a-regression).

## 5. Expand coverage and measure

Add site detail with a known ID and a confirmed missing ID. Then consider regions, manufacturers, device list and detail, and racks. Track each route separately. Keep permission checks and unsupported filters visible in the scope.

Build the Rust target in release mode for timing. Follow the [benchmark guide](project-guide.md#benchmark-both-services) and use `benchmark --require-parity`. Record hardware, worker counts, concurrency, cache state, repetitions, latency and throughput. Compare equivalent work and disclose omitted middleware or permission checks. Publish observed results with the exact workload and limitations.
