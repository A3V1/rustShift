// Browser-only workspace. No remote storage or request proxy.
const sample = ['https://source.example','https://target.example'];
let endpoints = sample, cases = [], baseline = [], runs = [], controller, progress;
let sequence = 0, baselineId = 0, corpusId = 0, reportUrl;
const methods = ['GET','POST','HEAD','PUT','PATCH','DELETE','OPTIONS'];
const check = (condition, message) => { if (!condition) throw new Error(message); };
function originOf(value) {
  const url = new URL(value);
  check(url.protocol === 'https:' && url.href === url.origin+'/' && !url.username && !url.password,
    'Use an HTTPS origin without a path, query or credentials.');
  return url.origin;
}
function validate(row) {
  check(typeof row?.id === 'string' && row.id.trim() && methods.includes(row.method), 'Check request ID and HTTP method.');
  check(typeof row.path === 'string' && /^\/(?!\/)/.test(row.path) && !/[\\#{}\s]/.test(row.path), 'Enter a route starting with / and fill in all path parameters.');
  check(row.body_base64 === undefined && (row.body == null || typeof row.body === 'string' && !['GET','HEAD'].includes(row.method)), 'Use text bodies only on methods that support them.');
  check(!row.headers || (typeof row.headers === 'object' && !Array.isArray(row.headers) && Object.values(row.headers).every(v=>typeof v==='string')), 'Invalid headers.');
  new Headers(row.headers || {});
  return row;
}
function parseCollection(document) {
  const data = JSON.parse(document);
  const result = [];
  function visit(entries) {
    check(Array.isArray(entries),'Choose a HAR or Postman export.');
    for (const item of entries) {
      if (item.item) { visit(item.item); continue; }
      const req = item.request;
      const address = req.url.raw || req.url;
      check(!address.includes('{{'), 'Resolve URL variables first.');
      const url = new URL(address);
      const headers = Object.create(null);
      for (const h of req.header || req.headers || []) {
        const name = h.name || h.key;
        if (!h.disabled && !/^:|authorization|cookie|token|key|secret|password|^host$|^content-length$|^referer$|^origin$/i.test(name)) headers[name] = h.value;
      }
      for (const k of Array.from(url.searchParams.keys())) if (/token|key|secret|password|auth/i.test(k)) url.searchParams.delete(k);
      const body = req.body?.raw ?? req.postData?.text;
      check(!(req.body || req.postData) || typeof body === 'string','Only raw request bodies are supported.');
      result.push({id:'import-'+(result.length+1),method:req.method,path:url.pathname+url.search,headers,body});
    }
  }
  visit(data.log?.entries || data.item);
  check(result.length,'No requests found.');
  return result;
}
async function capture(origin,row,signal) {
  const start = performance.now();
  const url = new URL(origin + row.path);
  check(url.origin === origin, 'Invalid request origin.');
  if (sample.includes(origin)) {
    const second = url.searchParams.get('offset') === '2';
    const value = url.pathname === '/sites' ? {results: second && origin === sample[0] ? ['London East','London West'] : ['Amsterdam','Delhi']} : {ok:true};
    return {status:200,type:'application/json',body:new TextEncoder().encode(JSON.stringify(value)),us:0};
  }
  try {
    const abort = AbortSignal.timeout(12000);
    const response = await fetch(url,{method:row.method,headers:row.headers,body:row.body,
      mode:'cors',credentials:'omit',redirect:'error',cache:'no-store',referrerPolicy:'no-referrer',
      signal: signal ? AbortSignal.any([signal,abort]) : abort});
    const reader = response.body?.getReader();
    let size=0;
    const parts=[];
    while (reader) {
      const {value,done}=await reader.read();
      if(done) break;
      size+=value.length;
      if(size>524288){await reader.cancel();return {error:'Response exceeds 512 KiB.'};}
      parts.push(value);
    }
    return {status:response.status,type:response.headers.get('content-type') || '',body:new Uint8Array(await new Blob(parts).arrayBuffer()),us:Math.round((performance.now()-start)*1000)};
  } catch(error) {
    if(signal?.aborted) throw new Error('Verification cancelled.');
    return {error:error.name==='TimeoutError'?'Timed out after 12 seconds.':'Request failed. Check HTTPS, redirects and CORS for '+location.origin+'. For private APIs, use the local CLI.'};
  }
}
function compare(a,b) {
  const result=[];
  const add=(kind,location,expected,actual)=>result.push({kind,location,expected:String(expected).slice(0,2000),actual:String(actual).slice(0,2000)});
  if(a.error || b.error){ add('transport','',a.error||'HTTP response',b.error||'HTTP response'); return result; }
  if(a.status!==b.status) add('status','',a.status,b.status);
  if(a.type!==b.type) add('header','Content-Type',a.type,b.type);
  const decode=x=>new TextDecoder().decode(x.body);
  const show=x=>JSON.stringify(x)??'<missing>';
  function diff(x,y,path,depth) {
    if(x===y || result.length>=100) return;
    if(depth<50 && x && y && typeof x==='object' && typeof y==='object' && Array.isArray(x)===Array.isArray(y)) {
      for(const k of new Set([...Object.keys(x),...Object.keys(y)])) {
        diff(Object.hasOwn(x,k)?x[k]:undefined,Object.hasOwn(y,k)?y[k]:undefined,path+'/'+k.replaceAll('~','~0').replaceAll('/','~1'),depth+1);
        if(result.length>=100) break;
      }
    } else add('json',path,show(x),show(y));
  }
  if(a.body.length===b.body.length && a.body.every((v,i)=>v===b.body[i])) return result;
  if(/json/i.test(a.type)) {
    try {diff(JSON.parse(decode(a)),JSON.parse(decode(b)),'',0);return result;} catch {}
  }
  add('body','',decode(a),decode(b));
  return result;
}
function confirmSend(origins,rows,times=1) {
  if(origins.every(o=>sample.includes(o))) return;
  const writes=rows.some(r=>!['GET','HEAD','OPTIONS'].includes(r.method));
  if(writes || times>1 || rows.some(r=>Object.keys(r.headers||{}).length || r.body)) {
    check(confirm('Send '+rows.length*origins.length*times+' requests to '+origins.join(' and ')+'? Review headers and bodies first. Writes can change data.'),'Cancelled.');
  }
}
function percentile(times,percent) {
  const sorted=times.filter(Number.isFinite).sort((a,b)=>a-b);
  return sorted[Math.ceil(sorted.length*percent)-1]??null;
}
async function batch(side,signal) {
  const responses=[];
  for (const row of cases) {
    if(signal?.aborted) throw new Error('Verification cancelled.');
    const response=await capture(endpoints[side],row,signal);
    if(!side && response.error) throw new Error(row.id+' · '+response.error);
    responses.push(response);
    if(signal) progress.completed++;
  }
  return responses;
}
async function verify() {
  controller=new AbortController();
  progress={total:cases.length,completed:0};
  const actual=await batch(1,controller.signal);
  const previous=runs[0]?.baselineId===baselineId ? runs[0] : null;
  const failures={},labels={},groups={},routes=new Map(),failed=[];
  cases.forEach((row,i)=>{
    const route=row.method+' '+row.path.split('?')[0];
    const e=routes.get(route)||{route,total:0,passed:0,statuses:{},kinds:[],source:[],target:[]};
    routes.set(route,e);
    e.total++;
    const response=actual[i];
    e.source.push(baseline[i].us);e.target.push(response.us);
    const status=response.status||'transport';
    e.statuses[status]=(e.statuses[status]||0)+1;
    const differences=compare(baseline[i],response);
    if(!differences.length){e.passed++;return;}
    failed.push(row.id);
    const key='case-'+i;
    labels[key]=route+' · '+row.id+' · '+differences[0].kind+' '+differences[0].location;
    groups[key]=1;
    e.kinds.push(...differences.map(d=>d.kind));
    failures[key]={fingerprint:key,baseline:{case:row,response:baseline[i]},actual:response.error?null:response,differences};
  });
  const endpointsReport=Array.from(routes.values(),e=>({...e,
    previous_passed:previous?.readiness.endpoints.find(v=>v.route===e.route)?.passed,
    source_p95_us:percentile(e.source,.95),target_p95_us:percentile(e.target,.95)}));
  const passed=cases.length-failed.length;
  const version={baseline:'baseline-'+baselineId,corpus:'list-'+corpusId};
  const report={run_id:++sequence,created_at:new Date().toISOString(),baselineId,version,failed,passed,total:cases.length,
    parity_percent:passed*100/cases.length,target_p95_us:percentile(actual.map(x=>x.us),.95),groups,failures,
    readiness:{labels,version,endpoints:endpointsReport,previous_run:previous?.run_id,
      new_failures:failed.filter(id=>!previous?.failed.includes(id)),resolved:previous?.failed.filter(id=>!failed.includes(id))||[]}};
  runs.unshift(report);
  if(runs.length>10) runs.pop();
  return report;
}

async function webRequest(path,p={}) {
  if(path==='/api/project') return {source:endpoints[0],target:endpoints[1],corpus_path:'requests.jsonl',config_path:'This tab only',cases:cases.length,baseline_ready:!!baseline.length,latest:baseline.length&&runs[0]?.baselineId===baselineId?runs[0]:null,history:runs};
  if(path==='/api/progress') return progress;
  if(path==='/api/cancel'){controller?.abort();return;}
  const run=runs.find(r=>r.run_id===p.run_id);
  switch(p.action){
    case 'operations': {
      const spec=jsyaml.load(p.document,{schema:jsyaml.JSON_SCHEMA});
      const ops=Object.entries(spec.paths||{}).flatMap(([path,entry])=>methods.filter(m=>entry[m.toLowerCase()]).map(method=>({method,path})));
      check(String(spec.openapi).startsWith('3.')&&ops.length,'Choose an OpenAPI 3 document with routes.');
      return ops;
    }
    case 'collection': return parseCollection(p.document);
    case 'upload': {
      const rows=p.corpus.split('\n').filter(l=>l.trim()).map(l=>validate(JSON.parse(l)));
      check(rows.length && rows.length<=50 && new Set(rows.map(x=>x.id)).size===rows.length,'Enter 1–50 cases with unique IDs.');
      cases=rows;corpusId++;baseline=[];
      return {cases:rows.length};
    }
    case 'compare': {
      const urls=[originOf(p.source),originOf(p.target)];
      confirmSend(urls,[validate(p.request)]);
      const [source,target]=await Promise.all(urls.map(u=>capture(u,p.request)));
      return {source,target,differences:compare(source,target)};
    }
    case 'baseline':
      confirmSend([endpoints[0]],cases);
      baseline=await batch(0);baselineId++;
      return {cases:cases.length};
    case 'verify':confirmSend([endpoints[1]],cases);return verify();
    case 'report':return run;
    case 'inspect':return run.failures[p.fingerprint];
    case 'reproduce': {
      const saved=Object.values(run.failures).find(f=>f.baseline.case.id===p.case).baseline;
      confirmSend([endpoints[1]],[saved.case]);
      return {current_differences:compare(saved.response,await capture(endpoints[1],saved.case))};
    }
    case 'benchmark': {
      check(endpoints!==sample,'Connect two real APIs for timing measurements.');
      confirmSend(endpoints,cases,p.repeats);
      const rows=[];
      for(let repeat=1;repeat<=p.repeats;repeat++) for(const side of [0,1]){
        const start=performance.now(), answers=await batch(side);
        const times=answers.map(x=>x.us).filter(Number.isFinite);
        rows.push({service:side?'target':'source',repeat,requests_per_second:cases.length*1000/(performance.now()-start),
          latency_us:{mean:times.length?times.reduce((a,b)=>a+b,0)/times.length:null,p50:percentile(times,.5),p95:percentile(times,.95),p99:percentile(times,.99)},
          unexpected_responses:answers.filter((x,i)=>compare(baseline[i],x).length).length});
      }
      return rows;
    }
    default:throw new Error('Use the local CLI for this action.');
  }
}
function exportReport(report) {
  if(reportUrl) URL.revokeObjectURL(reportUrl);
  const pre=document.createElement('pre');
  pre.textContent='RustShift · Run #'+report.run_id+' · '+report.passed+'/'+report.total+' passed\n\n'+report.readiness.endpoints.map(e=>e.route+'  '+e.passed+'/'+e.total).join('\n');
  reportUrl=URL.createObjectURL(new Blob(['<!doctype html><meta charset="utf-8"><title>RustShift report</title>',pre.outerHTML],{type:'text/html'}));
  get('download').href=reportUrl;
  get('download').download='rustshift.html';
}
async function startBrowser() {
  get('host').textContent=location.origin;
  get('configure').onclick=()=>get('settings').showModal();
  get('dismiss').onclick=()=>get('settings').close();
  get('reset-demo').onclick=()=>location.reload();
  get('origins').onsubmit=async event=>{
    event.preventDefault();
    try{
      const pair=[originOf(get('from').value),originOf(get('to').value)];
      check(!pair.some(o=>sample.includes(o)),'Enter your own API origins.');
      endpoints=pair; cases=[];baseline=[];runs=[];draft.value='';
      get('compare-form').reset();get('compare-result').hidden=true;get('compare-feedback').hidden=true;
      get('settings').close();clearBenchmark();announce('');
      text('notice','Browser requests require CORS. Add up to 50 cases, then capture a baseline and verify.');
      await refresh();
    }catch(e){text('invalid',e.message);}
  };
  text('notice','Interactive demo · Sample data runs offline. Choose Use your APIs for live comparisons.');
  cases=['/health','/sites?limit=2','/sites?limit=2&offset=2'].map((path,i)=>({id:['ping','first','next'][i],path,method:'GET'}));
  corpusId++;
  await webRequest('/api/action',{action:'baseline'});
  await verify();
  await refresh();
}
if(location.protocol!=='file:' && 'serviceWorker' in navigator){
  navigator.serviceWorker.register('./sw.js', {updateViaCache:'none'}).then(()=>navigator.serviceWorker.ready).then(()=>document.querySelector('.sidebar-footer').textContent='Offline ready').catch(()=>{});
}
