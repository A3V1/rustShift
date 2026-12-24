import { readFileSync, writeFileSync, mkdirSync, copyFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';

process.chdir(fileURLToPath(new URL('.', import.meta.url)));
const out = '../target/pages/';
mkdirSync(out, { recursive: true });
const read = file => readFileSync(file, 'utf8');
const ui = file => read('../src/ui/' + file);
const write = (file, data) => writeFileSync(out + file, data);
const asset = file => read(out + file);

const target = 'wasm32-unknown-unknown';
execFileSync('cargo', ['build', '--release', '--locked', '--target', target,
  '--target-dir', 'wasm/target', '--manifest-path', 'wasm/Cargo.toml'], { stdio: 'inherit' });
const wasm = readFileSync('wasm/target/' + target + '/release/rustshift_web.wasm');
write('browser.js', "const wasmData = '" + wasm.toString('base64') + "';\n" + read('browser.js') + '\n' + read('workspace.js'));
write('app.js', ui('controls.js') + '\n' + ui('app.js'));
write('app.css', ui('app.css') + '\n' + read('welcome.css'));
copyFileSync('node_modules/js-yaml/dist/js-yaml.min.js', out + 'yaml.js');
copyFileSync('node_modules/js-yaml/LICENSE', out + 'yaml-license.txt');
copyFileSync('../LICENSE', out + 'LICENSE.txt');
const extras = ['manifest.webmanifest', 'icon-192.png', 'icon-512.png'];
for (const file of extras) copyFileSync(file, out + file);

const scripts = ['yaml.js', 'browser.js', 'app.js'];
const slots = {
  head: '<meta name="theme-color" content="#2055eb">',
  switch: '<button id="workspaces" title="Workspaces · save or open a snapshot" aria-label="Workspaces" class="workspace-switch"><i data-i="folder"></i><span id="workspace-name">Workspaces</span><i data-i="swap"></i></button>',
  welcome: read('welcome.html'),
  leave: '<button class="button" id="exit-demo" hidden>Exit demo</button>',
  tools: '<button id="paste"><i data-i="braces"></i>Compare JSON</button><button id="rules"><i data-i="filters"></i>Comparison rules</button>',
  configure: '<button id="configure" class="link">Use your APIs</button>',
  dialogs: read('controls.html'),
};
function render(offline) {
  const downloads = '<button id="install" class="button" title="Install app" hidden><i data-i="plus"></i>Install app</button><a class="button" href="./offline.html" title="Download offline" download="RustShift.html"><i data-i="download"></i>Download offline</a>';
  const manifest = '<link rel="manifest" href="./manifest.webmanifest"><link rel="icon" href="./icon-192.png">';
  const tags = scripts.map(file => offline
    ? '<script>' + asset(file).replaceAll('</script', '<\\/script') + '</script>'
    : '<script defer src="./' + file + '"></script>').join('\n');
  return ui('index.html')
    .replace('<body>', '<body data-start>')
    .replace('Local workspace', offline ? 'Offline file' : 'Browser session')
    .replace('MCP setup', 'CLI &amp; MCP docs')
    .replace('Last 50 runs · all versions', 'Last 10 runs')
    .replace('Configuration <code', 'Storage <code')
    .replace('<!-- web:download -->', offline ? '' : downloads)
    .replace(/<!-- web:(\w+) -->/g, (_, slot) => slots[slot])
    .replace('<link rel="stylesheet" href="/app.css">', () => offline
      ? '<style>' + asset('app.css') + '</style>'
      : manifest + '<link rel="stylesheet" href="./app.css">')
    .replace('<script src="/app.js" defer></script>', () => offline ? '' : tags)
    .replace('</body>', () => (offline ? tags : '') + '</body>');
}
write('index.html', render(false));
write('offline.html', render(true));
const hash = createHash('sha256').update(read('sw.js'));
for (const file of ['index.html', 'offline.html', ...extras]) hash.update(readFileSync(out + file));
write('sw.js', read('sw.js').replace('CACHE_ID', hash.digest('hex').slice(0, 16)));
