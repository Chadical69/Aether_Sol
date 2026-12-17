import assert from 'node:assert/strict';
import test from 'node:test';
import { coverColor, glowLevel, spectrum } from '../ui/visualizer.js';

test('glow follows signal energy and picks visible cover color', () => {
  assert.equal(coverColor([0,0,0,255,20,120,224,255,255,0,0,0]),'rgb(20,120,224)');
  assert.equal(coverColor([12,12,12,255]),'');
  assert.equal(glowLevel([]),glowLevel([0]));
  assert.ok(glowLevel([-.1,.1]) > glowLevel([0]));
  assert.equal(glowLevel([1]),1);
});

const rate = 48000;
const length = 1024;
const tone = cycles => Float32Array.from({length}, (_, i) => Math.sin(2 * Math.PI * i * cycles / length));
const peak = bands => bands.indexOf(Math.max(...bands));

test('spectrum places higher-frequency tones in higher bands', () => {
  const low = spectrum(tone(9), rate);
  const high = spectrum(tone(170), rate);
  assert.equal(low.length, 42);
  assert.ok(peak(high) > peak(low));
  assert.ok(Math.max(...low) > 0.95);
  assert.ok(Math.max(...high) > 0.95);
});

test('FFT scratch buffers are cleared for silence after a tone', () => {
  spectrum(tone(32), rate);
  assert.deepEqual(spectrum(new Float32Array(length), rate), Array(42).fill(0));
  assert.deepEqual(spectrum([1, 1, 1], rate), []);
});
