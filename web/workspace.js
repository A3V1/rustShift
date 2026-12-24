// Named snapshots are explicit. Browsing the demo or comparing live APIs never
// writes response data to disk until the user chooses Save snapshot.
let workspaceName = '';
const lastKey = 'rustshift:last-workspace';
function remember(name) {
  try { localStorage.setItem(lastKey, name); } catch { /* storage may be blocked */ }
}
async function snapshots(operation, ...args) {
  const db = await new Promise((resolve, reject) => {
    const open = indexedDB.open('rustshift-workspaces', 1);
    open.onupgradeneeded = () => open.result.createObjectStore('snapshots');
    open.onerror = () => reject(open.error);
    open.onsuccess = () => resolve(open.result);
  });
  try {
    return await new Promise((resolve, reject) => {
      const writable = operation === 'put' || operation === 'delete';
      const tx = db.transaction('snapshots', writable ? 'readwrite' : 'readonly');
      const task = tx.objectStore('snapshots')[operation](...args);
      tx.oncomplete = () => resolve(task.result);
      tx.onabort = () => reject(tx.error);
    });
  } finally { db.close(); }
}

function updateWorkspaceName() {
  const empty = endpoints.length === 0;
  const demo = endpoints === sample;
  const name = workspaceName || (empty ? 'Workspaces' : demo ? 'Demo workspace' : 'Unsaved workspace');
  document.body.toggleAttribute('data-start', empty);
  get('snapshot-controls').hidden = get('back-to-start').hidden = empty;
  get('exit-demo').hidden = !demo;
  text('workspace-name',name);
  text('current-name', name);
  text('notice', demo
    ? 'Offline demo · One request fails on purpose. Choose “Use your APIs” to start your own checks.'
    : 'Add up to 50 cases, capture a baseline, then verify. Save changes in Workspaces.');
  text('configure', endpoints === sample ? 'Use your APIs' : 'Switch APIs');
  text('config-path', workspaceName ? 'Local snapshot · save changes in Workspaces' : 'This tab only');
}
async function switchWorkspace(name, snapshot) {
  endpoints = snapshot.demo ? sample : snapshot.endpoints.map(originOf);
  workspaceName = name;
  ({cases, baseline, runs, rules, sequence, corpusId, baselineId, rulesId} = snapshot);
  draft.value = '';
  get('draft-form').reset();
  get('compare-form').reset();
  get('compare-result').hidden = true;
  get('compare-feedback').hidden = true;
  if (reportUrl) {
    URL.revokeObjectURL(reportUrl);
    reportUrl = undefined;
  }
  text('request-path','');
  text('case-id','');
  get('captures').replaceChildren();
  get('differences').replaceChildren();
  get('curl-value').value = '';
  selected = summary = null;
  get('failure').hidden = true;
  clearBenchmark();
  announce('');
  if (location.hash) location.hash = 'workspace';
  get('menu').setAttribute('aria-expanded', 'false');
  updateWorkspaceName();
  await refresh();
  updateControls();
}
async function startFresh(pair = []) {
  await switchWorkspace('', {demo:false, endpoints:pair, cases:[], baseline:[], runs:[],
    rules:{}, sequence:0, corpusId:0, baselineId:0, rulesId:0});
}

// The only path that generates example traffic is an explicit Try Demo click.
async function tryDemo() {
  const rows = ['/health','/sites?limit=2','/sites?limit=2&offset=2'].map((path,i) =>
    ({id:['ping','first','next'][i],path,method:'GET'}));
  await switchWorkspace('', {demo:true, cases:rows, baseline:[], runs:[],
    rules:{}, sequence:0, corpusId:1, baselineId:0, rulesId:0});
  await webRequest('/api/action',{action:'baseline'});
  await verify();
  await refresh();
}

async function listSnapshots() {
  const list = get('snapshot-list');
  list.replaceChildren();
  const keys = await snapshots('getAllKeys');
  if (!keys.length) list.append(element('p','No saved workspaces yet.','metadata'));
  for (const name of keys) {
    const row = element('div',undefined,'list-row');
    const open = element('button','Open','button small');
    const remove = element('button','Delete','link danger');
    open.onclick = () => storageAction(async () => {
      if (endpoints.length && !confirm('Open ' + name + '? Unsaved changes in this tab will be lost.')) return;
      const data = await snapshots('get',name);
      check(data, 'This snapshot no longer exists.');
      await switchWorkspace(name, data);
      remember(name);
      get('workspace-dialog').close();
    });
    remove.onclick = () => storageAction(async () => {
      if (!confirm('Delete the saved snapshot of ' + name + ' from this browser?')) return;
      await snapshots('delete',name);
      if (workspaceName === name) {
        workspaceName = '';
        remember('');
        updateWorkspaceName();
      }
      await listSnapshots();
    });
    row.append(element('strong',name),open,remove);
    list.append(row);
  }
}
async function storageAction(action) {
  const dialog = get('workspace-dialog');
  if (dialog.hasAttribute('aria-busy')) return;
  dialog.setAttribute('aria-busy','true');
  text('storage-status','');
  try { await action(); }
  catch (error) { text('storage-status', 'Workspace storage error. ' + error.message); }
  finally { dialog.removeAttribute('aria-busy'); }
}

function setupSnapshots() {
  get('workspaces').onclick = () => {
    get('snapshot-name').value = workspaceName;
    get('workspace-dialog').showModal();
    storageAction(listSnapshots);
  };
  get('back-to-start').onclick = () => {
    if (!confirm('Return to the start screen? Unsaved changes will be lost. Saved snapshots will stay on this device.')) return;
    get('workspace-dialog').close();
    run('Closing workspace…', () => startFresh());
  };
  get('save-workspace').onsubmit = event => {
    event.preventDefault();
    storageAction(async () => {
      const name = get('snapshot-name').value.trim();
      check(name, 'Enter a workspace name.');
      if ((await snapshots('getAllKeys')).includes(name) && !confirm('Replace the snapshot of ' + name + '?')) return;
      await snapshots('put',{demo:endpoints === sample, endpoints, cases, baseline, runs,
        rules, sequence, corpusId, baselineId, rulesId},name);
      workspaceName = name;
      remember(name);
      updateWorkspaceName();
      await listSnapshots();
      text('storage-status','Snapshot saved in this browser.');
    });
  };
}

function setupRules() {
  const mode = get('json-mode');
  mode.onchange = () => { get('pointer-rules').hidden = mode.value === 'exact'; };
  function populate(settings) {
    mode.value = settings.json_comparison || 'structural';
    mode.onchange();
    get('ignored').value = (settings.ignore_json_pointers || []).join('\n');
    get('tolerance').value = settings.json_number_tolerances ? JSON.stringify(settings.json_number_tolerances,null,2) : '';
    text('rule-error','');
  }
  get('defaults').onclick = () => populate({});
  get('rules').onclick = () => { populate(rules); get('rules-dialog').showModal(); };
  get('rule-form').onsubmit = async event => {
    event.preventDefault();
    try {
      const next = {};
      if (mode.value === 'exact') next.json_comparison = 'exact';
      else {
        const ignore = get('ignored').value.split('\n').map(s=>s.trim()).filter(Boolean);
        const limits = JSON.parse(get('tolerance').value.trim() || '{}');
        const pointer = path => path.startsWith('/') && !/~(?![01])/.test(path);
        check(ignore.every(pointer), 'Use JSON pointers starting with / for ignored fields.');
        check(limits && typeof limits === 'object' && !Array.isArray(limits) &&
          Object.entries(limits).every(([k,v]) => (!k || pointer(k)) && Number.isFinite(v) && v >= 0),
          'Enter a JSON object mapping pointers to nonnegative numbers.');
        if (ignore.length) next.ignore_json_pointers = ignore;
        if (Object.keys(limits).length) next.json_number_tolerances = limits;
      }
      if (JSON.stringify(next) !== JSON.stringify(rules)) {
        rules = next;
        rulesId++;
        clearBenchmark();
        get('compare-result').hidden = get('compare-feedback').hidden = true;
        await refresh();
        updateControls();
        announce('Rules updated. Verify again to refresh results.');
      }
      get('rules-dialog').close();
    } catch (error) { text('rule-error',error.message); }
  };
  get('paste').onclick = () => {
    text('json-result','');
    text('json-rule-label',rules.json_comparison === 'exact' ? 'Exact comparison' : 'Structural comparison');
    get('json-box').showModal();
  };
  get('json-form').onsubmit = event => {
    event.preventDefault();
    try {
      const [a,b] = ['expected','observed'].map(id => {
        const data = get(id).value;
        JSON.parse(data);
        return {status:200,type:'application/json',body:new TextEncoder().encode(data)};
      });
      const diffs = compare(a,b);
      if (diffs.length) renderDifferences(diffs,'Differences (up to 64)',get('json-result'));
      else text('json-result','JSON responses match.');
    } catch (error) { text('json-result',error.message); }
  };
}

async function startBrowser() {
  for (const button of document.querySelectorAll('[data-close]')) button.onclick = () => button.closest('dialog').close();
  get('open-mcp').onclick = () => window.open('https://github.com/A3V1/rustShift#install','_blank','noopener,noreferrer');
  text('host', location.origin);
  get('start-paste').onclick = () => get('paste').click();
  get('start-request').onclick = () => get('open-compare').click();
  get('try-demo').onclick = () => run('Loading demo…', tryDemo);
  get('exit-demo').onclick = () => run('Closing demo…', () => startFresh());
  get('create-workspace').onclick = get('configure').onclick = () => {
    const switching = endpoints.length > 0 && endpoints !== sample;
    text('connect-title', switching ? 'Switch APIs' : 'Create Workspace');
    text('use-endpoints', switching ? 'Use endpoints' : 'Create Workspace');
    get('switch-warning').hidden = !switching;
    get('from').value = switching ? endpoints[0] : '';
    get('to').value = switching ? endpoints[1] : '';
    text('invalid','');
    get('settings').showModal();
  };
  get('origins').onsubmit = async event => {
    event.preventDefault();
    try {
      const pair = [originOf(get('from').value),originOf(get('to').value)];
      check(!pair.some(o=>sample.includes(o)), 'Enter your own API origins.');
      if (pair.some((url,i) => url !== endpoints[i])) {
        if (endpoints.length && endpoints !== sample && !confirm('Switch APIs? Unsaved changes in this tab will be lost.')) return;
        await startFresh(pair);
      }
      get('settings').close();
    } catch (error) { text('invalid',error.message); }
  };
  setupSnapshots();
  setupRules();
  let name;
  try { name = localStorage.getItem(lastKey); } catch { /* start without a snapshot */ }
  if (name) {
    try {
      const snapshot = await snapshots('get', name);
      if (snapshot) return await switchWorkspace(name, snapshot);
    } catch (error) {
      await startFresh();
      throw new Error('Could not restore the saved workspace. ' + error.message);
    }
  }
  await startFresh();
}
if (location.protocol !== 'file:' && 'serviceWorker' in navigator) {
  navigator.serviceWorker.register('./sw.js',{updateViaCache:'none'})
    .then(() => navigator.serviceWorker.ready)
    .then(() => { document.getElementById('connection').textContent = 'Offline ready'; })
    .catch(() => { document.getElementById('connection').textContent = 'Online only'; });
  window.addEventListener('beforeinstallprompt', event => {
    event.preventDefault();
    const button = document.getElementById('install');
    button.hidden = false;
    button.onclick = async () => { button.hidden = true; await event.prompt(); };
  });
}
