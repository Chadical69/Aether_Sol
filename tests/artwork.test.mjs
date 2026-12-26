import test from 'node:test';
import assert from 'node:assert/strict';
import { setImmediate as flush } from 'node:timers/promises';
import { artworkLoader, listThumbnail } from '../ui/artwork.js';

test('row thumbnails preserve the centered cover crop and keep original PNGs', async t => {
  const jpeg = 'data:image/jpeg;base64,example';
  const png = 'data:image/png;base64,example';
  let crop;
  const canvas = {
    getContext: () => ({drawImage: (_, ...args) => { crop = args; }}),
    toDataURL: () => png
  };
  globalThis.Image = class { naturalWidth = 2400; naturalHeight = 1800; async decode() {} };
  globalThis.window = {devicePixelRatio:2};
  globalThis.document = {createElement:()=>canvas};
  t.after(() => { delete globalThis.Image; delete globalThis.window; delete globalThis.document; });
  assert.equal(await listThumbnail(png),png);
  assert.equal(crop,undefined);
  assert.equal(await listThumbnail(jpeg),png);
  assert.deepEqual(crop,[300,0,1800,1800,0,0,160,160]);
  canvas.getContext = () => null;
  assert.equal(await listThumbnail(jpeg),jpeg);
});

test('artwork skips detached rows but retains shared requests for visible consumers', async () => {
  const calls = [], visible = [];
  const loader = artworkLoader(async id => { calls.push(id); return 'cover'; },
    (target,id) => { if (target.isConnected) visible.push(id); });
  const rows = Array.from({length:150}, () => ({isConnected:true}));
  rows.forEach((row,id) => loader.load(id,row));
  assert.deepEqual(calls,[0,1,2]);
  loader.load(10,{isConnected:true});
  loader.load(10,{isConnected:true});
  loader.leave(9,rows[9]);
  rows.forEach((row,id) => { if (id !== 9) row.isConnected = false; });
  await flush();
  assert.deepEqual(calls,[0,1,2,10]);
  assert.deepEqual(visible,[10,10]);
});

test('invalidation drops queued jobs and ignores late native results', async () => {
  const calls = [], visible = [];
  const loader = artworkLoader(async id => { calls.push(id); return calls.length; },
    (_,id,src) => visible.push([id,src]));
  const target = {isConnected:true};
  for (let id=0;id<150;id++) loader.load(id,target);
  loader.clear();
  loader.load(0,target);
  await flush();
  assert.deepEqual(calls,[0,1,2,0]);
  assert.deepEqual(visible,[[0,4]]);
});

test('completed artwork is evicted by encoded size and recent use', async () => {
  const calls = [];
  const loader = artworkLoader(async id => { calls.push(id); return 'x'.repeat(6*1024*1024); },()=>{});
  for (const id of [1,2,1,3,1,2]) {
    loader.load(id,{isConnected:true});
    await flush();
  }
  assert.deepEqual(calls,[1,2,3,2]);
});
