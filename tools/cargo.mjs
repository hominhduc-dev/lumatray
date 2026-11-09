import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { resolve, delimiter } from 'node:path';
const root = resolve(import.meta.dirname, '..');
const env = { ...process.env };
const pathKey = Object.keys(env).find(key => key.toLowerCase() === 'path') ?? 'PATH';
let cargo = 'cargo';
if (existsSync(resolve(root, '.tools/cargo/bin/cargo.exe'))) {
  env.CARGO_HOME = resolve(root, '.tools/cargo');
  env.RUSTUP_HOME = resolve(root, '.tools/rustup');
  env[pathKey] = resolve(env.CARGO_HOME, 'bin') + delimiter + env[pathKey];
  cargo = resolve(env.CARGO_HOME, 'bin/cargo.exe');
}
spawn(cargo, process.argv.slice(2), { cwd: resolve(root, 'src-tauri'), stdio: 'inherit', env }).on('exit', code => process.exit(code ?? 1));
