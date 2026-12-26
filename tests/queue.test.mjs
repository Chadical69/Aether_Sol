import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Queue } from '../ui/queue.js';

test('position and mode checkpoints omit IDs until the queue changes', () => {
  const queue = new Queue({items:[1,1,2],index:0});
  let saved = queue.revision;
  queue.select(1);
  queue.repeat = 'one';
  queue.shuffle = true;
  assert.deepEqual(queue.state(saved),{index:1,repeat:'one',shuffle:true});
  for (const edit of [()=>queue.add(4),()=>queue.move(0,2),()=>queue.remove(1),()=>queue.set([],-1)]) {
    edit();
    assert.deepEqual(queue.state(saved).items,queue.items);
    saved = queue.revision;
    assert.ok(!('items' in queue.state(saved)));
  }
});

test('play next and append preserve the current selection', () => {
  const queue = new Queue();
  queue.set([1, 2, 3], 1);
  queue.add(4, true);
  queue.add(5);
  assert.equal(queue.current, 2);
  assert.deepEqual(queue.items, [1,2,4,3,5]);
  assert.equal(queue.ahead(true), 2);
});

test('repeat modes handle boundaries and survive restoration', () => {
  const queue = new Queue({items:[10,20],index:1,repeat:'one'});
  assert.equal(queue.ahead(true), 1);
  assert.equal(queue.ahead(false), -1);
  queue.repeat = 'all';
  assert.equal(new Queue(queue.state()).ahead(), 0);
});

test('moving the current or preceding entry maintains its identity', () => {
  const queue = new Queue({items:[10,20,30,40],index:1});
  queue.move(1,3);
  assert.equal(queue.current,20);
  queue.remove(1);
  assert.equal(queue.current,20);
  queue.move(1,2);
  assert.equal(queue.current,20);
});

test('shuffle exhausts a cycle with repeat off', () => {
  const queue = new Queue({items:[10,20,30,40],index:0,shuffle:true});
  const seen = new Set([queue.current]);
  for (let i = 0; i < 3; i++) {
    const next = queue.ahead(true);
    assert.ok(next >= 0);
    assert.equal(queue.ahead(true),next);
    queue.select(next);
    seen.add(queue.current);
  }
  assert.equal(seen.size,4);
  assert.equal(queue.ahead(true),-1);
});

