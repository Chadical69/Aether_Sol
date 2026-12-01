import { readFileSync } from 'node:fs';
const cargo = readFileSync('Cargo.toml','utf8').match(/^version = "([^"]+)"$/m)?.[1];
const tauri = JSON.parse(readFileSync('tauri.conf.json','utf8')).version;
const tag = process.env.GITHUB_REF_TYPE === 'tag' ? process.env.GITHUB_REF_NAME : null;
if (!cargo || !/^\d+\.\d+\.\d+$/.test(cargo) || cargo !== tauri || (tag && tag !== 'v' + cargo)) {
  throw new Error('Cargo.toml, tauri.conf.json and the version tag must agree.');
}
const suffix = tag ? cargo : cargo + '-' + (process.env.GITHUB_SHA || 'source').slice(0,7);
console.log(suffix);

