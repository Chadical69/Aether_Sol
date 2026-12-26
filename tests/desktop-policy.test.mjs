import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import test from 'node:test';

test('desktop window keeps the reviewed Tauri permissions and content policy', () => {
  const config = JSON.parse(readFileSync(new URL('../tauri.conf.json',import.meta.url),'utf8'));
  const capabilities = new URL('../capabilities/',import.meta.url);
  assert.deepEqual(readdirSync(capabilities).filter(name => /\.(json5?|toml)$/.test(name)),['default.json']);
  const main = JSON.parse(readFileSync(new URL('default.json',capabilities),'utf8'));
  assert.deepEqual(main.windows,['main']);
  assert.deepEqual(main.permissions,['core:default']);
  assert.equal(main.remote,undefined);
  assert.deepEqual(config.app.security,{
    csp: "default-src 'self'; connect-src ipc: http://ipc.localhost; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; object-src 'none'; base-uri 'none'"
  });
});
