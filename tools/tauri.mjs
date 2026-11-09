import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { resolve, delimiter } from 'node:path';
const root = resolve(import.meta.dirname, '..');
const env = { ...process.env };
const pathKey = Object.keys(env).find(key => key.toLowerCase() === 'path') ?? 'PATH';
if (existsSync(resolve(root, '.tools/cargo/bin/cargo.exe'))) {
  env.CARGO_HOME = resolve(root, '.tools/cargo');
  env.RUSTUP_HOME = resolve(root, '.tools/rustup');
  env[pathKey] = resolve(env.CARGO_HOME, 'bin') + delimiter + env[pathKey];
}
const child = spawn(process.execPath, [resolve(root, 'node_modules/@tauri-apps/cli/tauri.js'), ...process.argv.slice(2)], { cwd: root, stdio: 'inherit', env });
child.on('exit', code => process.exit(code ?? 1));
child.on('error', error => { console.error(error.message); process.exit(1); });
