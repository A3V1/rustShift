const get = id => document.getElementById(id);
const integer = new Intl.NumberFormat(undefined, { maximumFractionDigits: 0 });
const rate = new Intl.NumberFormat(undefined, { maximumFractionDigits: 1 });
const count = value => integer.format(value);
const pendingButtons = [get("capture"), get("verify"), get("benchmark"), get("reproduce")];

let project = null;
let summary = null;
let selected = null;
let busy = false;

function text(id, value) {
  get(id).textContent = value;
}

function element(tag, value, className) {
  const node = document.createElement(tag);
  if (value !== undefined) node.textContent = value;
  if (className) node.className = className;
  return node;
}

async function request(path, payload) {
  if (typeof webRequest === "function") return webRequest(path, payload);
  const options = payload === undefined ? {} : {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(payload),
  };
  const response = await fetch(path, options);
  const content = response.headers.get("Content-Type") ?? "";
  const result = content.includes("application/json") ? await response.json() : await response.text();
  if (!response.ok) {
    throw new Error(result.error ?? (result || `Request failed (${response.status})`));
  }
  return result;
}

function updateControls() {
  const readiness = [project?.cases, project?.baseline_ready, project?.baseline_ready, selected];
  pendingButtons.forEach((button, i) => { button.disabled = busy || !readiness[i]; });
  get("upload").disabled = busy || !project;
  for (const id of ["build", "edit-list", "curl", "open-spec", "open-collection", "open-mcp", "configure", "workspaces", "rules", "paste",
    "create-workspace", "try-demo", "exit-demo", "start-paste", "start-request"]) {
    if (get(id)) get(id).disabled = busy || !project;
  }
  get("refresh").disabled = busy;
  get("open-compare").disabled = busy;
  get("repeats").disabled = busy;
  for (const button of document.querySelectorAll("#group-list button, #history button")) button.disabled = busy;
}

function announce(message, kind = "success") {
  const node = get("feedback");
  node.hidden = !message;
  node.textContent = message;
  node.dataset.kind = kind;
}

async function run(label, action) {
  if (busy) return;
  busy = true;
  updateControls();
  announce(label, "pending");
  try {
    const result = await action();
    announce(result ?? "");
  } catch (error) {
    announce(error.message, "error");
  } finally {
    busy = false;
    updateControls();
  }
}

async function refresh() {
  project = await request("/api/project");
  text("source", project.source);
  text("target", project.target);
  text("config-path", project.config_path);
  const corpusName = project.corpus_path.split(/[\\/]/).at(-1);
  text("corpus-name", project.cases
    ? `${count(project.cases)} ${project.cases === 1 ? "case" : "cases"} · ${corpusName}`
    : "No valid corpus loaded");
  get("corpus-name").title = project.corpus_error ?? project.corpus_path;
  text("edit-list", typeof cases !== "undefined" && project.cases ? "Edit list" : "Build list");
  text("upload", project.cases ? "Replace JSONL" : "Import JSONL");
  renderBaselineStatus();
  await renderSummary(project.latest);
  renderHistory();
}

function renderBaselineStatus() {
  const ready = project.baseline_ready;
  get("baseline-status").dataset.ready = ready;
  text("baseline-status", ready ? "Baseline ready" : "Baseline needed");
}

async function renderSummary(next) {
  if (summary?.run_id !== next?.run_id) {
    selected = null;
    get("failure").hidden = true;
  }
  summary = next;
  const historical = summary && summary.run_id !== project.latest?.run_id;
  text("results-heading", historical ? "Saved verification" : "Latest verification");
  get("stale").hidden = !historical && !project.stale;
  text("stale", historical ? "Viewing a historical run. Refresh to return to current results." :
    "The last run used different inputs or has no version information. Verify this workspace to see current results.");
  get("download").hidden = !summary;
  if (!summary) get("download").removeAttribute("href");
  else if (typeof exportReport === "function") exportReport(summary);
  else if (summary) get("download").href = "/api/report/" + summary.run_id;
  renderReadiness();
  const failed = summary ? summary.total - summary.passed : 0;
  text("run-id", summary ? `Run #${summary.run_id}` : "No run yet");
  text("total", summary ? count(summary.total) : "—");
  text("passed", summary ? count(summary.passed) : "—");
  text("failed", summary ? count(failed) : "—");
  get("failed").dataset.hasFailures = failed > 0;
  text("parity", summary ? `${rate.format(summary.parity_percent)}%` : "—");
  get("arc").setAttribute("stroke-dasharray", (summary?.parity_percent || 0) + " 100");
  get("arc").parentElement.dataset.failed = failed > 0;
  text("alert-count", count(failed));
  get("alert-count").hidden = !failed;
  const groups = Object.entries(summary?.groups ?? {}).sort((a, b) => b[1] - a[1]);
  text("group-count", groups.length ? `${count(groups.length)} ${groups.length === 1 ? "group" : "groups"}` : "");
  const list = get("group-list");
  list.hidden = groups.length === 0;
  async function inspect(fingerprint, button) {
    selected = await request("/api/action", { action: "inspect", run_id: summary.run_id, fingerprint });
    for (const group of list.querySelectorAll("button")) group.setAttribute("aria-pressed", String(group === button));
    renderFailure(selected);
  }
  list.replaceChildren(...groups.map(([fingerprint, size]) => {
    const button = element("button", undefined, "group");
    button.type = "button";
    button.setAttribute("aria-pressed", String(selected?.fingerprint === fingerprint));
    button.title = fingerprint;
    button.append(element("code", summary.readiness?.labels[fingerprint] ?? fingerprint), element("span", `${count(size)} ${size === 1 ? "case" : "cases"}`));
    const row = element("li");
    row.append(button);
    button.addEventListener("click", () => run("Reading saved mismatch…", () => inspect(fingerprint, button)));
    return row;
  }));
  text("regression-empty", summary ? "No regressions in this run." : "Verify the target to see mismatch groups here.");
  get("regression-empty").hidden = groups.length > 0;
  if (groups.length && !selected) await inspect(groups[0][0], list.querySelector("button"));
  else if (selected) renderFailure(selected);
}

function renderDifferences(differences, title, output = get("differences")) {
  output.replaceChildren(element("h4", title));
  if (!differences.length) {
    output.append(element("p", "This request now matches the saved baseline.", "metadata"));
    return;
  }
  const list = element("div", undefined, "diff-list");
  for (const diff of differences) {
    const block = element("article", undefined, "diff");
    const change = diff.expected === "<missing>" ? "Added" : diff.actual === "<missing>" ? "Removed" : "Changed";
    const heading = element("header");
    heading.append(element("code", diff.location || "(root)"), element("span", change + " · " + diff.kind));
    block.append(heading);
    for (const [side, value, label] of [["before", diff.expected, "− Expected"], ["after", diff.actual, "+ Observed"]]) {
      const line = element("div", undefined, side);
      line.append(element("span", label), element("pre", value));
      block.append(line);
    }
    list.append(block);
  }
  output.append(list);
}

function responseText(response) {
  if (!response) return "No response was saved.";
  let body;
  try {
    body = new TextDecoder("utf-8", { fatal: true }).decode(Uint8Array.from(response.body));
  } catch {
    body = `Binary body (${count(response.body.length)} bytes)`;
  }
  return `HTTP ${response.status}\n\n${body}`;
}

function renderFailure(failure) {
  const requestCase = failure.baseline.case;
  text("request-path", `${requestCase.method} ${requestCase.path}`);
  text("case-id", `Case ${requestCase.id} · Run #${summary.run_id}`);
  renderDifferences(failure.differences, "Recorded differences");
  const entries = [
    ["Request", JSON.stringify(requestCase, null, 2)],
    ["Source baseline", responseText(failure.baseline.response)],
    ["Observed target", responseText(failure.actual)],
  ];
  get("captures").replaceChildren(...entries.map(([name, value]) => {
    const block = element("div");
    block.append(element("h3", name), element("pre", value));
    return block;
  }));
  get("failure").hidden = false;
}

function renderBenchmark(rows) {
  const duration = microseconds => microseconds == null ? "—" : `${rate.format(microseconds / 1000)} ms`;
  const unexpected = rows.reduce((sum, row) => sum + row.unexpected_responses, 0);
  text("benchmark-status", unexpected
    ? `${count(unexpected)} unexpected responses across all repeats.`
    : "Every measured response matched the saved baseline.");
  get("benchmark-rows").replaceChildren(...rows.map(row => {
    const tr = element("tr");
    const values = [
      row.service === "source" ? "Source" : "Target",
      row.repeat, rate.format(row.requests_per_second), duration(row.latency_us?.mean),
      duration(row.latency_us?.p50),
      duration(row.latency_us?.p95), duration(row.latency_us?.p99),
      duration(row.first_event_us?.p50), count(row.unexpected_responses),
    ];
    tr.append(...values.map(value => element("td", value)));
    return tr;
  }));
  get("benchmark-results").hidden = false;
}

function clearBenchmark() {
  get("benchmark-results").hidden = true;
  get("benchmark-rows").replaceChildren();
  text("benchmark-status", "Run both APIs against the saved baseline to compare throughput and latency.");
}

get("refresh").addEventListener("click", () => run("Refreshing workspace…", refresh));
get("upload").addEventListener("click", () => get("corpus-file").click());
get("corpus-file").addEventListener("change", event => {
  const file = event.target.files[0];
  event.target.value = "";
  if (!file) return;
  run("Validating corpus…", async () => {
    const result = await request("/api/action", { action: "upload", corpus: await file.text() });
    clearBenchmark();
    await refresh();
    return `Imported ${count(result.cases)} ${result.cases === 1 ? "case" : "cases"}.`;
  });
});
get("capture").addEventListener("click", () => run("Capturing source baseline…", async () => {
  const result = await request("/api/action", { action: "baseline" });
  clearBenchmark();
  await refresh();
  return `Captured baseline for ${count(result.cases)} ${result.cases === 1 ? "case" : "cases"}.`;
}));
get("verify").addEventListener("click", () => run("Verifying target…", async () => {
  get("running").hidden = false;
  get("progress").removeAttribute("value");
  text("completed", "Checking inputs…");
  get("cancel").disabled = false;
  const timer = setInterval(async () => {
    const status = await request("/api/progress").catch(() => null);
    if (!status?.total) return;
    get("progress").max = status.total;
    get("progress").value = status.completed;
    text("completed", count(status.completed) + " / " + count(status.total));
  }, 350);
  try {
    const result = await request("/api/action", {action:"verify"});
    await refresh();
    return count(result.passed) + " of " + count(result.total) + " cases matched.";
  } finally {
    clearInterval(timer);
    get("running").hidden = true;
  }
}));
get("reproduce").addEventListener("click", () => run("Replaying saved request…", async () => {
  const result = await request("/api/action", { action: "reproduce", run_id: summary.run_id, case: selected.baseline.case.id });
  renderDifferences(result.current_differences, "Reproduction differences");
  return result.current_differences.length ? "The request still differs from the baseline." : "The request now matches.";
}));
get("benchmark-form").addEventListener("submit", event => {
  event.preventDefault();
  run("Benchmarking both APIs…", async () => {
    const rows = await request("/api/action", { action: "benchmark", repeats: get("repeats").valueAsNumber });
    renderBenchmark(rows);
    return "Benchmark complete.";
  });
});

const compareDialog = get("compare-dialog");
get("open-compare").addEventListener("click", () => {
  if (!get("compare-source").value) get("compare-source").value = project?.source ?? "";
  if (!get("compare-target").value) get("compare-target").value = project?.target ?? "";
  compareDialog.showModal();
});
get("close-compare").addEventListener("click", () => compareDialog.close());

get("compare-form").addEventListener("submit", async event => {
  event.preventDefault();
  const submit = get("compare-submit");
  if (submit.disabled) return;
  const feedback = get("compare-feedback");
  feedback.hidden = false;
  feedback.dataset.kind = "pending";
  feedback.textContent = "Comparing responses…";
  get("compare-result").hidden = true;
  submit.disabled = true;
  try {
    const headers = JSON.parse(get("compare-headers").value.trim() || "{}");
    if (!headers || Array.isArray(headers) || typeof headers !== "object" ||
        Object.values(headers).some(value => typeof value !== "string")) {
      throw new Error("Enter headers as a JSON object with string values.");
    }
    const body = get("compare-body").value;
    const result = await request("/api/action", {
      action: "compare",
      source: get("compare-source").value.trim(),
      target: get("compare-target").value.trim(),
      request: {
        id: "quick-compare",
        method: get("compare-method").value,
        path: get("compare-path").value.trim(),
        headers,
        body: body || undefined,
      },
    });
    text("compare-source-response", result.source.error ?? responseText(result.source));
    text("compare-target-response", result.target.error ?? responseText(result.target));
    const differences = get("compare-differences");
    differences.replaceChildren();
    const transportError = result.source.error || result.target.error;
    if (result.differences.length) renderDifferences(result.differences, "Differences", differences);
    feedback.dataset.kind = transportError || result.differences.length ? "error" : "success";
    feedback.textContent = transportError ? "A request failed. Check the response panels."
      : result.differences.length ? "The responses differ." : "The responses match.";
    get("compare-result").hidden = false;
  } catch (error) {
    feedback.dataset.kind = "error";
    feedback.textContent = error.message;
  } finally {
    submit.disabled = false;
  }
});

function updateNavigation() {
  const hash = location.hash || "#workspace";
  for (const link of document.querySelectorAll("nav a")) {
    if (link.hash === hash) {
      link.setAttribute("aria-current", "location");
      text("page-name", link.childNodes[1].textContent.trim());
    }
    else link.removeAttribute("aria-current");
  }
}
window.addEventListener("hashchange", updateNavigation);
updateNavigation();


get("cancel").addEventListener("click", async () => {
  get("cancel").disabled = true;
  try { await request("/api/cancel", {}); }
  catch (error) { announce(error.message, "error"); get("cancel").disabled = false; }
});

function ms(us) {
  return us == null ? "—" : (us / 1000).toFixed(2) + " ms";
}

function renderHistory() {
  const rows = get("history-rows");
  rows.replaceChildren();
  const max = Math.max(1, ...project.history.map(r => r.target_p95_us ?? 0));
  for (const saved of project.history) {
    const row = rows.insertRow();
    const button = element("button", "#" + saved.run_id, "button");
    button.addEventListener("click", () => run("Opening report…", async () => {
      await renderSummary(await request("/api/action", {action:"report", run_id:saved.run_id}));
      location.hash = "workspace";
      get("workspace").scrollIntoView();
    }));
    row.insertCell().append(button);
    row.insertCell().textContent = saved.created_at ? new Date(saved.created_at).toLocaleString() : "Legacy run";
    row.insertCell().textContent = saved.version?.baseline.slice(0, 10) ?? "—";
    for (const [value, limit, label] of [[saved.passed, saved.total, rate.format(100*saved.passed/saved.total)+"%"],
      [saved.target_p95_us, max, ms(saved.target_p95_us)]]) {
      const cell = row.insertCell();
      if (value != null) {
        const bar = element("progress");
        bar.max = limit;
        bar.value = value;
        bar.setAttribute("aria-label",label);
        cell.append(bar);
      }
      cell.append(label);
    }
  }
  if (!project.history.length) rows.insertRow().insertCell().textContent = "No saved runs.";
}

function renderReadiness() {
  const report = summary?.readiness;
  get("no-report").hidden = !!report;
  get("toggle-filter").disabled = get("blocked").disabled = !report;
  get("endpoint-report").hidden = !report;
  get("ready-status").hidden = !report;
  if (!report) {
    get("endpoint-rows").replaceChildren();
    text("report-note", "");
    text("ready-status", "");
    text("changes", summary ? "This older run has no endpoint metrics." : "Verify the target to see matching endpoints and blockers.");
    return;
  }
  const blockers = report.endpoints.filter(row => row.total !== row.passed).length;
  get("ready-status").dataset.ready = !blockers;
  text("ready-status", blockers ? count(blockers) + " blocked" : "All tested cases match");
  text("changes", report.previous_run ?
    "Since #" + report.previous_run + " · " + report.new_failures.length + " new failures · " + report.resolved.length + " resolved" +
    (report.new_failures.length ? " · New " + report.new_failures.slice(0,6).join(", ") : "") +
    (report.resolved.length ? " · Resolved " + report.resolved.slice(0,6).join(", ") : "")
    : "First verification for this corpus, baseline and settings.");
  text("report-note", "Baseline " + report.version.baseline.slice(0,12) + " · Corpus " + report.version.corpus.slice(0,12) +
    (report.revision ? " · Commit " + report.revision.slice(0,12) : "") +
    " · Timings use paired responses from capture and verification. Use benchmarks for controlled measurements.");
  const options = (id, label, values) => get(id).replaceChildren(new Option(label, ""), ...Array.from(new Set(values)).sort().map(v => new Option(v, v)));
  options("kind-filter", "All failure types", report.endpoints.flatMap(e => e.kinds ?? []));
  options("method-filter", "All methods", report.endpoints.map(e => e.route.split(" ")[0]));
  options("status-filter", "All statuses", report.endpoints.flatMap(e => Object.keys(e.statuses)));
  get("route-filter").value = "";
  get("blocked").checked = false;
  renderEndpoints();
}

function renderEndpoints() {
  const rows = get("endpoint-rows");
  rows.replaceChildren();
  for (const e of summary.readiness.endpoints) {
    if (!e.route.toLowerCase().includes(get("route-filter").value.toLowerCase()) ||
      (get("method-filter").value && !e.route.startsWith(get("method-filter").value+" ")) ||
      (get("status-filter").value && !Object.hasOwn(e.statuses, get("status-filter").value)) ||
      (get("kind-filter").value && !e.kinds?.includes(get("kind-filter").value)) ||
      (get("blocked").checked && e.total === e.passed)) continue;
    const row = rows.insertRow();
    row.dataset.failed = e.total !== e.passed;
    const ratio = e.target_p95_us && e.passed === e.total ? (e.source_p95_us/e.target_p95_us).toFixed(2)+"×" : "—";
    const [method, ...route] = e.route.split(" ");
    const tag = element("span", method, "method");
    tag.dataset.method = method;
    row.insertCell().append(tag, element("code", route.join(" ")));
    const progress = element("progress");
    progress.max = e.total;
    progress.value = e.passed;
    progress.setAttribute("aria-label", "Matches");
    row.insertCell().append(progress, e.passed + "/" + e.total);
    for (const value of [e.previous_passed == null ? "—" : e.previous_passed+"/"+e.total, ms(e.source_p95_us), ms(e.target_p95_us),ratio]) row.insertCell().textContent = value;
    const badge = element("span", e.total === e.passed ? "Passed" : "Failed", "status");
    badge.dataset.ready = e.total === e.passed;
    row.insertCell().append(badge);
  }
  if (!rows.children.length) {
    const cell = rows.insertRow().insertCell();
    cell.colSpan = 7;
    cell.textContent = "No matching endpoints";
  }
}
for (const name of ["route-filter","method-filter","status-filter","kind-filter","blocked"]) get(name).addEventListener("input",renderEndpoints);

const builder = get("builder");
const draft = get("draft");
const fileInput = get("import-document");
const hints = {
  curl: "Paste one cURL command with an HTTP URL. Only the path, method, body and safe headers are imported. Review them before adding the request.",
  manual: "Add routes for both APIs. Review the list below to rename requests or remove lines before saving.",
  spec: "Choose an OpenAPI 3 JSON or YAML file. Select a route and fill in path values, query parameters and any required body. Use the CLI for generated test data.",
  collection: "Choose a Postman collection or HAR file. Imports append to this draft. Review routes and replace masked credentials before saving.",
};
let mode;
let revision = 0;
function builderError(message = "") {
  text("builder-error", message);
  get("builder-error").hidden = !message;
}
function updateDraft() {
  const size = draft.value.split("\n").filter(line => line.trim()).length;
  text("draft-count", count(size) + (size === 1 ? " request" : " requests"));
  get("save-list").disabled = !size;
  renderDraftRows();
  builderError();
}
function changeMode(next) {
  mode = next;
  revision++;
  for (const button of get("modes").children) button.setAttribute("aria-pressed", button.dataset.mode === mode);
  text("instructions", hints[mode]);
  fileInput.hidden = mode === "manual" || mode === "curl";
  get("curl-fields").hidden = mode !== "curl";
  get("curl-value").value = "";
  get("draft-form").querySelector("details").open = false;
  fileInput.accept = mode === "spec" ? ".json,.yaml,.yml" : ".json,.har";
  fileInput.value = "";
  get("operation-label").hidden = true;
  get("draft-form").hidden = mode !== "manual";
  get("draft-form").reset();
  builderError();
}
for (const button of get("modes").children) button.onclick = () => changeMode(button.dataset.mode);
for (const [id, type] of [["build","manual"], ["edit-list","manual"], ["curl","curl"], ["open-spec","spec"], ["open-collection","collection"]]) {
  get(id).onclick = () => {
    if (id === "edit-list" && !draft.value && typeof cases !== "undefined") {
      draft.value = cases.map(row => JSON.stringify(row)).join("\n");
    }
    changeMode(type);
    updateDraft();
    text("destination", "Save to " + project.corpus_path.split(/[\\/]/).at(-1) + " for " + project.source + " → " + project.target +
      ". Saving sends no API requests." + (project.cases ? " This replaces all existing cases." : ""));
    text("save-list", project.cases ? "Replace request list" : "Save request list");
    builder.showModal();
  };
}
get("close-builder").onclick = () => builder.close();
builder.onclose = () => { revision++; get("curl-value").value = ""; };
draft.oninput = updateDraft;
function appendCases(rows) {
  const ids = new Set(draft.value.split("\n").filter(line => line.trim()).map(line => JSON.parse(line).id));
  const lines = rows.map(row => {
    let id = row.id;
    for (let n = 2; ids.has(id); n++) id = row.id + "-" + n;
    ids.add(id);
    return JSON.stringify({ ...row, id });
  });
  draft.value = [draft.value.trimEnd(), ...lines].filter(Boolean).join("\n");
  draft.scrollTop = draft.scrollHeight;
  updateDraft();
}
get("draft-form").onsubmit = event => {
  event.preventDefault();
  const path = get("draft-path").value.trim();
  if (!path.startsWith("/") || path.startsWith("//") || /[{}\s#]/.test(path)) {
    builderError("Use a relative path starting with / and replace any {parameters} with test values.");
    return;
  }
  const row = { id: "request", method: get("draft-method").value, path };
  const headers = get("draft-headers").value.trim();
  if (headers) {
    try {
      row.headers = JSON.parse(headers);
      if (!row.headers || typeof row.headers !== "object" || Array.isArray(row.headers) ||
          Object.values(row.headers).some(value => typeof value !== "string")) throw new Error();
    } catch {
      builderError("Enter headers as a JSON object with string values.");
      return;
    }
  }
  if (get("draft-body").value) row.body = get("draft-body").value;
  try {
    appendCases([row]);
    get("draft-form").reset();
    if (mode === "spec") get("operation").onchange();
  } catch { builderError("Fix the JSON in the draft before adding another request."); }
};
get("operation").onchange = () => {
  const [method, path] = get("operation").value.split(" ");
  get("draft-method").value = method;
  get("draft-path").value = path;
  builderError();
};
fileInput.onchange = async () => {
  const file = fileInput.files[0];
  if (!file) return;
  const current = ++revision;
  get("operation-label").hidden = get("draft-form").hidden = true;
  builderError();
  try {
    const action = mode === "spec" ? "operations" : "collection";
    const data = await request("/api/action", { action, document: await file.text() });
    if (current !== revision) return;
    if (mode === "collection") {
      appendCases(data);
      fileInput.value = "";
    } else {
      get("operation").replaceChildren(...data.map(op => new Option(op.method + " " + op.path)));
      get("operation-label").hidden = get("draft-form").hidden = false;
      get("operation").onchange();
    }
  } catch (error) { if (current === revision) builderError(error.message); }
};
get("save-list").onclick = async () => {
  if (project.cases && !confirm("Replace all " + project.cases + " saved requests with this draft?")) return;
  const controls = [...builder.querySelectorAll("button, input, textarea, select")];
  controls.forEach(control => { control.disabled = true; });
  builder.oncancel = event => event.preventDefault();
  try {
    const result = await request("/api/action", { action: "upload", corpus: draft.value });
    draft.value = "";
    builder.close();
    clearBenchmark();
    await run("Refreshing workspace…", async () => {
      await refresh();
      return "Saved " + count(result.cases) + (result.cases === 1 ? " request." : " requests.") +
        (project.baseline_ready ? "" : " Capture a baseline to verify the target.");
    });
  } catch (error) { builderError(error.message); }
  finally {
    controls.forEach(control => { control.disabled = false; });
    builder.oncancel = null;
  }
};
get("open-mcp").onclick = () => run("Preparing MCP configuration…", async () => {
  const config = await request("/api/action", { action: "mcp_setup" });
  text("mcp-config", JSON.stringify(config, null, 2));
  text("copy-result", "");
  get("mcp-dialog").showModal();
});
get("close-mcp").onclick = () => get("mcp-dialog").close();
get("copy-config").onclick = async () => {
  try {
    await navigator.clipboard.writeText(get("mcp-config").textContent);
    text("copy-result", "Copied");
  } catch { text("copy-result", "Select the configuration above and copy it manually."); }
};
setupControls();
run("Loading workspace…", typeof startBrowser === "function" ? startBrowser : refresh);
