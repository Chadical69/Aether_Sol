import assert from 'node:assert/strict';
import test from 'node:test';
import { setImmediate as settle } from 'node:timers/promises';

test('library navigation with a simulated Tauri session',async t => {
  const handlers = new Map(), nodes = new Map();
  function element(selector) {
    if (['.listening','#lyrics','#lyrics-tab','#lyrics[data-timed]','.segment [aria-pressed=true]','[data-pref=accent]'].includes(selector)) return null;
    if (!nodes.has(selector)) nodes.set(selector,{
      dataset:{}, style:{setProperty(){},removeProperty(){}}, classList:{toggle(){},add(){},remove(){}},
      setAttribute(key,value){this[key]=value;}, getAttribute(key){return this[key];},
      querySelector:element, querySelectorAll:()=>[], focus(){}, blur(){}, scrollIntoView(){},
      addEventListener(type,fn){handlers.set(selector+':'+type,fn);}
    });
    return nodes.get(selector);
  }
  globalThis.document = element('document');
  document.documentElement = element('html');
  document.body = element('body');
  document.createRange = () => ({createContextualFragment:html=>html});
  element('#bar-art').replaceWith = () => {};
  globalThis.matchMedia = () => ({matches:true});
  globalThis.IntersectionObserver = class { observe(){} unobserve(){} };
  t.mock.timers.enable({apis:['setTimeout']});

  const track = {id:5,title:'Test <5> & "a"',artist:'Artist',album:'Album',duration:88};
  let groups = 150, total = 1, delay, lastBrowse, deviceScan;
  async function invoke(name,args) {
    if (name === 'init') return {prefs:{},roots:[],session:{},playlists:[],favorites:[],files:[]};
    if (name === 'devices') return deviceScan;
    if (name === 'track_ids') return Array(151).fill(track.id);
    if (name === 'groups') return Array.from({length:Math.min(args.limit,groups-args.offset)},
      (_,i) => ({id:i+1,name:'Album '+(args.offset+i),key:'a',subtitle:'Unknown',count:5}));
    if (name === 'browse') {
      lastBrowse = args;
      if (args.view === 'songs') await delay;
      return {total,tracks:total ? [track] : []};
    }
  }
  globalThis.window = {addEventListener(){},__TAURI__:{event:{listen:async()=>{}},core:{invoke}}};
  const main = element('#main'), search = element('#search');
  async function click(dataset) {
    const target = {dataset,matches:()=>false,closest:()=>target};
    handlers.get('document:click')({target});
    await settle();
    assert.ok(!element('#toast').textContent,element('#toast').textContent);
  }
  await import('../ui/app.js');
  await settle();
  assert.equal(main.dataset.view,'home');

  await t.test('only offers another album page when it contains albums',async () => {
    await click({view:'albums'});
    assert.doesNotMatch(main.innerHTML,/Next page/);
    groups = 151;
    await click({view:'albums'});
    assert.match(main.innerHTML,/Next page/);
    await click({action:'page-next'});
    assert.match(main.innerHTML,/Album 150/);
    assert.match(main.innerHTML,/Previous page/);
  });

  await t.test('album sorting stays local and titles are escaped',async () => {
    await click({action:'open-group',view:'albums',group:'a',groupTitle:'Record'});
    assert.equal(lastBrowse.sort,'album');
    await handlers.get('#main:change')({target:{id:'sort',value:'title',dataset:{}}});
    assert.equal(lastBrowse.sort,'title');
    assert.match(main.innerHTML,/value="title" selected/);
    assert.match(main.innerHTML,/Test &lt;5&gt;/);
    assert.doesNotMatch(main.innerHTML,/Test <5>/);
    await click({view:'songs'});
    assert.equal(lastBrowse.sort,'recent');
  });

  await t.test('navigation cancels pending searches and clear restores the previous view',async () => {
    search.value = 'late';
    handlers.get('#search:input')({target:search});
    await click({view:'queue'});
    t.mock.timers.tick(200);
    await settle();
    assert.match(main.innerHTML,/Your queue is empty/);
    total = 0;
    search.value = 'missing';
    handlers.get('#search:input')({target:search});
    t.mock.timers.tick(200);
    await settle();
    assert.match(main.innerHTML,/No matching tracks/);
    await click({action:'clear-search'});
    assert.equal(main.dataset.view,'queue');
  });

  await t.test('a late response cannot replace a newer page',async () => {
    let release;
    delay = new Promise(resolve => { release = resolve; });
    await click({view:'songs'});
    await click({view:'history'});
    release();
    await settle();
    assert.equal(main.dataset.view,'history');
    assert.match(main.innerHTML,/No listening history/);
  });

  await t.test('device discovery does not block settings or navigate back after leaving',async () => {
    let finish;
    deviceScan = new Promise(resolve => { finish = resolve; });
    await click({view:'settings'});
    assert.match(main.innerHTML,/Equalizer/);
    assert.match(main.innerHTML,/Checking audio devices/);
    await click({view:'favorites'});
    finish([]);
    await settle();
    assert.match(main.innerHTML,/No favorites yet/);
    await click({view:'settings'});
    assert.match(main.innerHTML,/System default/);
  });

  await t.test('current track jumps to the right occurrence and deleting it restores the prior page',async () => {
    total = 151;
    await click({view:'songs'});
    await click({action:'page-next'});
    await click({action:'play-row',id:track.id,index:150});
    await click({view:'queue'});
    assert.match(main.innerHTML,/Current track/);
    assert.doesNotMatch(main.innerHTML,/data-index="150"/);
    await click({action:'show-current'});
    assert.match(main.innerHTML,/data-index="150"/);
    await click({action:'queue-remove',index:150});
    assert.match(main.innerHTML,/data-index="149"/);
    assert.doesNotMatch(main.innerHTML,/Next page/);
  });
});
