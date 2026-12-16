import { readFileSync } from 'node:fs';

const [portableFile, installedFile] = process.argv.slice(2);
const portable = readFileSync(portableFile);
const installed = readFileSync(installedFile);

// Tauri 在生成 NSIS 包时临时替换安装类型，打包完成后恢复便携版。
const marker = Buffer.from('__TAURI_BUNDLE_TYPE_VAR_UNK');
const nsis = Buffer.from('__TAURI_BUNDLE_TYPE_VAR_NSS');
if (!portable.equals(installed)) {
  const offset = portable.indexOf(marker);
  if (offset < 0 || offset !== portable.lastIndexOf(marker)) {
    throw new Error('Cannot identify a unique Tauri bundle marker');
  }
  nsis.copy(portable, offset);
  if (!portable.equals(installed)) throw new Error('Unexpected changes to the installed executable');
}
console.log('Verified the installed executable against the portable build.');
