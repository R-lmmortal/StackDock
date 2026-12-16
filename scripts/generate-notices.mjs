import { execFileSync } from 'node:child_process';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const ui = join(root, 'frontend');
const target = 'x86_64-pc-windows-msvc';
const maxBuffer = 32 * 1024 * 1024;
const texts = new Map();
const index = new Map();
const read = path => readFileSync(path, 'utf8').replace(/\r\n/g, '\n').trim();
const extra = name => read(join(root, 'scripts', 'licenses', name + '.txt'));

function licenseFiles(dir) {
  return readdirSync(dir, { withFileTypes: true })
    .filter(f => f.isFile() && /^(licen[cs]e|copying|copyright|notice|unlicense)\b|^license_/i.test(f.name))
    .map(f => f.name).sort().map(name => read(join(dir, name)));
}

function add(name, source, documents) {
  const files = [...new Set(documents.filter(Boolean))];
  if (!files.length) throw new Error('Missing license text for ' + name);
  const refs = files.map(text => {
    if (!texts.has(text)) texts.set(text, texts.size + 1);
    return '[' + texts.get(text) + ']';
  });
  index.set(name, [name + '  ' + refs.join(' '), source].filter(Boolean).join('\n  '));
}

function addRust() {
  const raw = execFileSync('cargo', [
    'metadata', '--manifest-path', 'src-tauri/Cargo.toml', '--locked',
    '--format-version', '1', '--filter-platform', target,
  ], { cwd: root, maxBuffer, encoding: 'utf8' });
  const crates = JSON.parse(raw).packages.filter(p => p.source);
  const files = pkg => licenseFiles(dirname(pkg.manifest_path));
  // 同一工作区部分子 crate 没有单独打包仓库根目录的许可证。
  const siblings = { 'alloc-stdlib': 'alloc-no-stdlib', selectors: 'cssparser', 'tauri-plugin': 'tauri' };
  for (const pkg of crates) {
    const docs = files(pkg);
    if (!docs.length && siblings[pkg.name]) docs.push(...files(crates.find(p => p.name === siblings[pkg.name])));
    if (!docs.length && pkg.name.startsWith('webview2-com')) docs.push(extra('webview2-rs'));
    const id = pkg.name + '@' + pkg.version;
    add('Cargo ' + id + ' (' + pkg.license + ')',
      'https://crates.io/crates/' + pkg.name + '/' + pkg.version + '/download', docs);
  }
}

function addFrontend() {
  const raw = execFileSync(process.execPath, [
    process.env.npm_execpath, 'list', '--prod', '--depth', 'Infinity', '--json',
  ], { cwd: ui, encoding: 'utf8', maxBuffer });
  const queue = Object.values(JSON.parse(raw)[0].dependencies);
  // 生产包还内联了 Tailwind 的样式和 Vite 的运行时辅助函数。
  for (const name of ['tailwindcss', 'vite']) queue.push({ path: join(ui, 'node_modules', name) });
  const visited = new Set();
  while (queue.length) {
    const dep = queue.pop();
    if (visited.has(dep.path)) continue;
    visited.add(dep.path);
    const pkg = JSON.parse(read(join(dep.path, 'package.json')));
    const docs = licenseFiles(dep.path);
    if (pkg.name.startsWith('@tauri-apps/plugin-')) docs.push(...licenseFiles(join(ui, 'node_modules/@tauri-apps/api')));
    if (pkg.name === 'lucide-react') docs.push(extra('feather'));
    add('npm ' + pkg.name + '@' + pkg.version + ' (' + pkg.license + ')',
      'https://www.npmjs.com/package/' + pkg.name + '/v/' + pkg.version, docs);
    queue.push(...Object.values(dep.dependencies ?? {}));
  }
}

add('StackDock (MIT OR Apache-2.0)', 'https://github.com/Venustar-ZL/StackDock',
  [read(join(root, 'LICENSE-MIT')), read(join(root, 'LICENSE-APACHE'))]);
add('NSIS (Windows installer)', 'https://nsis.sourceforge.io/', [extra('nsis')]);
add('nsis-tauri-utils (Windows installer, MIT)', 'https://github.com/tauri-apps/nsis-tauri-utils',
  [extra('nsis-tauri-utils')]);
add('SQLite', 'https://sqlite.org/copyright.html', ['SQLite is in the public domain.']);
addRust();
addFrontend();
const header = 'StackDock — Open source notices / 开源许可\n' +
  'Windows x64. Includes build and test dependencies. Numbers refer to the texts below.\n' +
  'Source archives for unmodified MPL-2.0 components are linked in the Cargo index.\n';
const body = [...texts].map(([text, id]) => '===== [' + id + '] =====\n' + text);
const output = [header, ...[...index.values()].sort(), ...body].join('\n\n') + '\n';
writeFileSync(join(ui, 'public/THIRD_PARTY_NOTICES.txt'), output);
console.log('Open source notices: %d entries, %d distinct texts.', index.size, texts.size);
