import { execFileSync } from 'node:child_process';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const ui = join(root, 'frontend');
const maxBuffer = 32 * 1024 * 1024;
const texts = new Map();
const index = new Map();
const read = path => readFileSync(path, 'utf8').replace(/\r\n/g, '\n').trim();
const extra = name => read(join(root, 'scripts', 'licenses', name + '.txt'));

function resolveTarget() {
  const override = process.env.STACKDOCK_TARGET?.trim();
  if (override) return override;
  try {
    const info = execFileSync('rustc', ['-vV'], { cwd: root, encoding: 'utf8' });
    const host = info.match(/^host:\s*(\S+)/m)?.[1];
    if (host) return host;
  } catch {
    // Fall back to Node platform/arch mapping below.
  }
  if (process.platform === 'darwin') {
    return process.arch === 'arm64' ? 'aarch64-apple-darwin' : 'x86_64-apple-darwin';
  }
  if (process.platform === 'win32') {
    return process.arch === 'arm64' ? 'aarch64-pc-windows-msvc' : 'x86_64-pc-windows-msvc';
  }
  return process.arch === 'arm64' ? 'aarch64-unknown-linux-gnu' : 'x86_64-unknown-linux-gnu';
}

function targetLabel(triple) {
  switch (triple) {
    case 'x86_64-pc-windows-msvc':
      return 'Windows x64';
    case 'aarch64-pc-windows-msvc':
      return 'Windows arm64';
    case 'aarch64-apple-darwin':
      return 'macOS arm64';
    case 'x86_64-apple-darwin':
      return 'macOS x64';
    default:
      return triple;
  }
}

const target = resolveTarget();
const isWindowsTarget = target.includes('windows');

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
    if (!docs.length && siblings[pkg.name]) {
      const sibling = crates.find(p => p.name === siblings[pkg.name]);
      if (sibling) docs.push(...files(sibling));
    }
    if (!docs.length && pkg.name.startsWith('webview2-com')) docs.push(extra('webview2-rs'));
    if (!docs.length && (pkg.repository || '').includes('madsmtm/objc2')) docs.push(extra('objc2'));
    // mac-notification-sys declares MIT/Apache-2.0 but omits the texts from its crate.
    if (!docs.length && pkg.name === "mac-notification-sys" && pkg.license === "MIT/Apache-2.0") {
      docs.push(read(join(root, "LICENSE-APACHE")));
    }
    const id = pkg.name + '@' + pkg.version;
    add('Cargo ' + id + ' (' + pkg.license + ')',
      'https://crates.io/crates/' + pkg.name + '/' + pkg.version + '/download', docs);
  }
}

function addFrontend() {
  const pnpmBin = process.env.npm_execpath;
  const raw = pnpmBin
    ? execFileSync(process.execPath, [pnpmBin, 'list', '--prod', '--depth', 'Infinity', '--json'], {
        cwd: ui, encoding: 'utf8', maxBuffer,
      })
    : execFileSync('pnpm', ['list', '--prod', '--depth', 'Infinity', '--json'], {
        cwd: ui, encoding: 'utf8', maxBuffer,
      });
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
if (isWindowsTarget) {
  add('NSIS (Windows installer)', 'https://nsis.sourceforge.io/', [extra('nsis')]);
  add('nsis-tauri-utils (Windows installer, MIT)', 'https://github.com/tauri-apps/nsis-tauri-utils',
    [extra('nsis-tauri-utils')]);
}
add('SQLite', 'https://sqlite.org/copyright.html', ['SQLite is in the public domain.']);
addRust();
addFrontend();
const header = 'StackDock — Open source notices / 开源许可\n' +
  `${targetLabel(target)}. Includes build and test dependencies. Numbers refer to the texts below.\n` +
  'Source archives for unmodified MPL-2.0 components are linked in the Cargo index.\n';
const body = [...texts].map(([text, id]) => '===== [' + id + '] =====\n' + text);
const output = [header, ...[...index.values()].sort(), ...body].join('\n\n') + '\n';
writeFileSync(join(ui, 'public/THIRD_PARTY_NOTICES.txt'), output);
console.log('Open source notices (%s): %d entries, %d distinct texts.', target, index.size, texts.size);
