// Small inline line icons keep both the local UI and the offline file self-contained.
const paths = {
  plus: "M5 12h14M12 5v14",
  arrow: "M4 12h16m-7-7 7 7-7 7",
  grid: "M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z",
  layers: "m3 7 9-5 9 5-9 5z M3 12l9 5 9-5 M3 17l9 5 9-5",
  bug: "M7 10a5 5 0 0 1 10 0v6a5 5 0 0 1-10 0z M7 10h10 M9 6 7 3m8 3 2-3M4 7l3 3m10 0 3-3M3 14h4m10 0h4M4 20l3-3m10 0 3 3M12 14v7",
  clock: "M3 12a9 9 0 1 0 18 0 9 9 0 1 0-18 0 M12 7v5l3 2",
  gauge: "M3 18a10 10 0 1 1 18 0z M12 15l5-6 M6 12h1m5-6v1",
  list: "M9 5h12M9 12h12M9 19h12M3 5h1M3 12h1M3 19h1",
  terminal: "M3 5l7 7-7 7m9-1h9",
  braces: "M9 3H7v6l-3 3 3 3v6h2m6 0h2v-6l3-3-3-3V3h-2",
  plug: "m14 8 4-4m0 8 4-4M8 9l7 7m-6-6-3 3a4 4 0 0 0 5 5l3-3M3 21l4-4",
  folder: "M2 6a2 2 0 0 1 2-2h5l3 3h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z",
  swap: "m8 9 4-4 4 4m-8 6 4 4 4-4",
  moon: "M20 15A9 9 0 0 1 9 3a9 9 0 1 0 11 12Z",
  sun: "M8 12a4 4 0 1 0 8 0 4 4 0 1 0-8 0M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1 1m12 12 1 1M5 19l1-1M18 6l1-1",
  refresh: "M20 10a8 8 0 1 0-1 7M20 4v6h-6",
  split: "M3 5h7v14H3zm11 0h7v14h-7z",
  camera: "M3 7h4l2-3h6l2 3h4v13H3z M8 13a4 4 0 1 0 8 0 4 4 0 1 0-8 0",
  play: "M6 4v16l13-8z",
  download: "M12 3v12m-5-5 5 5 5-5M4 15v5h16v-5",
  stack: "M3 6h18v5H3zm0 9h18v5H3z",
  pass: "M3 12a9 9 0 1 0 18 0 9 9 0 1 0-18 0m5 0 3 3 5-6",
  fail: "M3 12a9 9 0 1 0 18 0 9 9 0 1 0-18 0m6-3 6 6m0-6-6 6",
  server: "M3 4h18v6H3zm0 10h18v6H3zM7 7h1m-1 10h1",
  target: "M3 12a9 9 0 1 0 18 0 9 9 0 1 0-18 0m5 0a4 4 0 1 0 8 0 4 4 0 1 0-8 0",
  file: "M5 3h9l5 5v13H5zm9 0v6h5M9 13h6m-6 4h5",
  filters: "M3 7h4m4 0h10M3 17h10m4 0h4M7 7a2 2 0 1 0 4 0 2 2 0 1 0-4 0m6 10a2 2 0 1 0 4 0 2 2 0 1 0-4 0",
};
function drawIcon(node, name) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  const path = document.createElementNS(svg.namespaceURI, "path");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  path.setAttribute("d", paths[name]);
  svg.append(path);
  node.replaceChildren(svg);
}

// Parse a deliberately small subset as data. No shell, environment or file access.
function parseCurl(input) {
  const tokens = [];
  let word = "", quote = "", started = false;
  const source = input.replace(/(?:\\|\^)\r?\n/g, " ").trim();
  for (let i = 0; i < source.length; i++) {
    const ch = source[i];
    if (!quote && /\s/.test(ch)) {
      if (started) tokens.push(word);
      word = "";
      started = false;
      continue;
    }
    started = true;
    if (ch === quote) quote = "";
    else if (!quote && (ch === "'" || ch === '"')) quote = ch;
    else if (ch === "\\" && quote !== "'") {
      if (++i >= source.length) throw new Error("Incomplete escape in cURL command.");
      word += source[i];
    } else if (quote !== "'" && (ch === "$" || ch.charCodeAt(0) === 96) || !quote && /[;|<>]/.test(ch)) {
      throw new Error("Use a single literal cURL command without shell expressions.");
    } else word += ch;
  }
  if (quote) throw new Error("Close all quotes first.");
  if (started) tokens.push(word);
  if (!/^curl(?:\.exe)?$/i.test(tokens.shift())) throw new Error("Start with curl and an HTTP URL.");
  let address, method, body;
  const headers = Object.create(null);
  const next = () => {
    if (!tokens.length) throw new Error("Missing argument in cURL command.");
    return tokens.shift();
  };
  while (tokens.length) {
    const arg = next();
    if (arg === "-X" || arg === "--request") method = next().toUpperCase();
    else if (arg === "-H" || arg === "--header") {
      const header = next(), colon = header.indexOf(":");
      if (colon < 1 || header.startsWith("@")) throw new Error("Use literal headers with a name and value.");
      const name = header.slice(0, colon).trim().toLowerCase();
      if (!/authorization|auth|cookie|token|key|secret|password|^host$|^content-length$|^origin$|^referer$/i.test(name)) {
        headers[name] = header.slice(colon + 1).trim();
      }
    } else if (["--data", "-d", "--data-raw", "--data-binary", "--json"].includes(arg)) {
      if (body !== undefined) throw new Error("Use a single request body.");
      body = next();
      if (body.startsWith("@") && arg !== "--data-raw") throw new Error("Paste the body directly instead of a file reference.");
      headers["content-type"] ??= arg === "--json" ? "application/json" : "application/x-www-form-urlencoded";
      if (arg === "--json") headers.accept ??= "application/json";
    } else if (!address && (!arg.startsWith("-") || arg === "--url")) {
      address = arg === "--url" ? next() : arg;
    } else throw new Error("Unsupported argument. Use one URL, -X, -H, --json or -d.");
  }
  const url = new URL(address);
  if (!/^https?:$/.test(url.protocol) || url.username || url.password) throw new Error("Use an HTTP URL without credentials.");
  for (const key of Array.from(url.searchParams.keys())) {
    if (/auth|token|key|secret|password|signature/i.test(key)) url.searchParams.delete(key);
  }
  return { method: method || (body === undefined ? "GET" : "POST"), path: url.pathname + url.search, headers, body };
}

function renderDraftRows() {
  const container = get("draft-rows");
  container.replaceChildren();
  const lines = draft.value.split("\n").filter(line => line.trim());
  // Keep the editable JSONL field responsive even for large native imports.
  if (lines.length > 100) return;
  lines.forEach((line, index) => {
    let row;
    try { row = JSON.parse(line); } catch { return; }
    if (!row?.method || !row.path) return;
    const item = element("div", undefined, "list-row");
    const duplicate = element("button", "Duplicate", "link");
    const remove = element("button", "Remove", "link danger");
    duplicate.onclick = () => {
      try { appendCases([row]); } catch { builderError("Fix the draft JSON first."); }
    };
    remove.onclick = () => {
      lines.splice(index, 1);
      draft.value = lines.join("\n");
      updateDraft();
    };
    item.append(element("span", row.method, "method"), element("code", row.path), duplicate, remove);
    container.append(item);
  });
}

function setupControls() {
  for (const node of document.querySelectorAll("[data-i]")) drawIcon(node, node.dataset.i);
  const menu = get("menu");
  menu.onclick = () => menu.setAttribute("aria-expanded", String(menu.getAttribute("aria-expanded") !== "true"));
  get("sections").addEventListener("click", event => {
    if (event.target.closest("button,a")) menu.setAttribute("aria-expanded", "false");
  });
  function theme(dark) {
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    get("theme").setAttribute("aria-pressed", String(dark));
    drawIcon(get("theme").firstElementChild, dark ? "sun" : "moon");
  }
  try { theme(localStorage.getItem("rustshift:theme") === "dark"); } catch { theme(false); }
  get("theme").onclick = () => {
    theme(document.documentElement.dataset.theme !== "dark");
    try { localStorage.setItem("rustshift:theme", document.documentElement.dataset.theme); } catch { /* private browsing */ }
  };
  get("toggle-filter").onclick = () => {
    get("filters").hidden = !get("filters").hidden;
    get("toggle-filter").setAttribute("aria-expanded", String(!get("filters").hidden));
  };
  get("parse-curl").onclick = () => {
    get("draft-form").hidden = true;
    try {
      const row = parseCurl(get("curl-value").value);
      get("draft-method").value = row.method;
      if (!get("draft-method").value) throw new Error("Unsupported HTTP method.");
      get("draft-path").value = row.path;
      get("draft-headers").value = JSON.stringify(row.headers, null, 2);
      get("draft-body").value = row.body ?? "";
      get("draft-form").querySelector("details").open = true;
      get("draft-form").hidden = false;
      get("curl-value").value = "";
      text("instructions", "The original host and common credential fields were omitted. Review the path, headers and body for secrets before adding.");
      builderError();
    } catch (error) { builderError(error.message); }
  };
}
