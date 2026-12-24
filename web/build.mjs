import {readFileSync,writeFileSync,mkdirSync,copyFileSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
process.chdir(fileURLToPath(new URL('.',import.meta.url)));
const out = '../target/pages/';
mkdirSync(out,{recursive:true});
const read = file=>readFileSync(file,'utf8');
const ui = file=>read('../src/ui/'+file);
const write = (file,data)=>writeFileSync(out+file,data);
copyFileSync('node_modules/js-yaml/dist/js-yaml.min.js',out+'yaml.js');
copyFileSync('node_modules/js-yaml/LICENSE',out+'yaml-license.txt');
copyFileSync('../LICENSE',out+'LICENSE.txt');
write('index.html',ui('index.html')
.replace('<script src="/app.js"', '<meta name="referrer" content="no-referrer"><script defer src="/yaml.js"></script><script defer src="/browser.js"></script><script src="/app.js"')
.replace('Local workspace','Browser session')
.replace('<span>Workspace</span>','<span>Browser workspace</span>')
.replace('Refresh workspace','Refresh results')
.replace('Verify behavior and measure performance across your source and target APIs.', 'Requests run in this tab. Reloading clears your data.')
.replace('API endpoints</h2>', 'API endpoints</h2><button id="configure" class="button">Use your APIs</button>')
.replace('<div class="endpoint-grid">','<p class="note" id="notice"></p><div class="endpoint-grid">')
.replace('MCP setup','Local tools').replace('Connect an AI client','Rust CLI and MCP setup')
.replace('Last 50 runs · all versions','Last 10 runs in this tab')
.replace('Configuration <code','Storage <code')
.replace('Verify target <span aria-hidden="true">→</span>', 'Verify target')
.replace('<dialog class="studio" id="builder"',`
<dialog class="studio" id="settings">
<header class="panel-heading"><h2>Connect your APIs</h2><button class="button" id="dismiss">Close</button></header>
<form class="studio-body" id="origins">
<p>Use HTTPS origins without paths. Both APIs must allow browser requests from <strong id="host"></strong>. Use test credentials only. Request headers and bodies go to both services.</p>
<label>Source URL<input type="url" required id="from" placeholder="https://stable.example.com"></label>
<label>Target URL<input type="url" required id="to" placeholder="https://candidate.example.com"></label>
<p>Switching endpoints clears the request list, baseline and history. Add your own cases after connecting.</p>
<p role="alert" id="invalid"></p>
<div class="actions"><button class="button primary">Use endpoints</button><button type="button" id="reset-demo" class="button">Restore demo</button></div>
</form></dialog>
<dialog class="studio" id="builder"`));
write('app.css',ui('app.css')+ `
#notice {padding:12px 18px;background:#edf3ff;color:#294782;font-size:14px}
#configure{margin-left:auto}
#invalid{color:#933820}
.button, .metadata, .corpus, .connections small, table, .studio label {font-size:14px}
.panel-heading,.topbar{flex-wrap:wrap;gap:10px}
.topbar{padding-block:12px}
#host{overflow-wrap:anywhere}
.studio-body{font-size:16px}
#origins label{min-width:0}
@media(max-width:720px){.sidebar{height:auto}.content{grid-template-columns:minmax(0,1fr)}.topbar .actions{flex-wrap:wrap}}
`);
write('browser.js',read('browser.js'));
write('app.js',ui('app.js')
.replace(/async function request\(path, payload\) \{[^]*?\n\}/,'const request = webRequest;')
.replace('if (summary) get("download").href = "/api/report/" + summary.run_id;', 'if (summary) exportReport(summary);')
.replace('get("refresh").disabled = busy;', 'get("configure").disabled = busy; get("refresh").disabled = busy;')
.replace('run("Loading workspace…", refresh);','run("Loading workspace…", startBrowser);')
.replace('draft.value = "";','draft.value = "";')
.replace(/get\("open-mcp"\).onclick = [^]*$/, 'get("open-mcp").onclick = () => window.open("https://github.com/A3V1/rustShift#install", "_blank", "noopener,noreferrer");'));
import {createHash} from 'node:crypto';
const asset = file=>read(out+file);
let page=asset('index.html').replace('<span>Workspace</span>','<span>Browser workspace</span>').replace('<span>Browser workspace</span>','<a class="button" href="/offline.html" download="RustShift.html">Download offline</a>');
page=page.replace('<div class="content">','<div class="content"><button class="button" id="paste">Compare JSON offline</button>').replace('</body>',`
<dialog class="studio" id="json-box">
<header class="panel-heading"><h2>Compare JSON offline</h2><button class="button" id="done">Close</button></header>
<form class="studio-body" id="json-form">
<p>Paste two response bodies. Nothing leaves this tab.</p>
<div class="compare-fields">
<label>Expected<textarea id="expected" required rows="8">{"stock":7}</textarea></label>
<label>Observed<textarea id="observed" required rows="8">{"stock":"7"}</textarea></label>
</div>
<button class="button primary">Compare JSON</button><div id="json-result" role="status"></div>
</form></dialog></body>`);
write('index.html',page.replaceAll('src="/', 'src="./').replaceAll('href="/', 'href="./'));
write('browser.js',asset('browser.js')+`
document.getElementById('paste').onclick=()=>get('json-box').showModal();
document.getElementById('done').onclick=()=>get('json-box').close();
document.getElementById('json-form').onsubmit=event=>{
  event.preventDefault();
  try{
    const [a,b]=['expected','observed'].map(id=>{
      const data=get(id).value;
      JSON.parse(data);
      return {status:200,type:'application/json',body:new TextEncoder().encode(data)};
    });
    const diffs=compare(a,b);
    if(diffs.length) renderDifferences(diffs,'Differences (up to 100)',get('json-result'));
    else text('json-result','JSON responses match.');
  }catch(error){text('json-result',error.message);}
};`);
const scripts=['yaml.js','browser.js','app.js'];
const inline=page.replace(/<script [^>]*src="[^"]+"[^>]*><\/script>/g,'')
  .replace('<link rel="stylesheet" href="/app.css">',()=>'<style>'+asset('app.css')+'</style>')
  .replace(/<a class="button" href="\/offline.html".*?<\/a>/,'<span>Offline workspace</span>')
  .replace('</body>',()=>scripts.map(f=>'<script>'+asset(f).replaceAll('</script','<\\/script')+'</script>').join('')+'</body>');
write('offline.html',inline);
write('sw.js',read('sw.js').replace('CACHE_ID',createHash('sha256').update(inline+page+read('sw.js')).digest('hex').slice(0,16)));
