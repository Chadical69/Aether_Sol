import assert from 'node:assert/strict';
import test from 'node:test';
import { activeLyric, parseLyrics } from '../ui/lyrics.js';
import { parseAutoEqIndex, parseEqualizer } from '../ui/equalizer.js';

test('LRC follows repeated timestamps, offsets, and seeks backward', () => {
  const lines = parseLyrics('[offset:-50]\n[00:05.05][00:09.05]Refrain\n[00:02.05]<00:02.05>First [3:50] line');
  assert.deepEqual(lines, [
    { at:2, text:'First [3:50] line' },
    { at:5, text:'Refrain' },
    { at:9, text:'Refrain' }
  ]);
  assert.equal(activeLyric(lines,1.999),-1);
  assert.equal(activeLyric(lines,9),2);
  assert.equal(activeLyric(lines,5),1);
  assert.equal(activeLyric(lines,2),0);
  assert.deepEqual(parseLyrics('Untimed words'),[]);
});

test('AutoEq filters retain preamp, frequencies, shelves, and Q', () => {
  const preset = parseEqualizer([
    'Preamp: -4.5 dB',
    'Filter 1: ON LSC Fc 91 Hz Gain 4.5 dB Q 0.67',
    'Filter 2: ON PK Fc 390 Hz Gain -2 dB Q 2.21',
    'Filter 3: ON HSC Fc 7700 Hz Gain -2.4 dB Q 0.73',
    'Filter 4: OFF PK Fc 500 Hz Gain 3 dB Q 1.2',
  ].join('\r\n'));
  assert.equal(preset.preamp,-4.5);
  assert.ok(preset.eq.every(gain => gain === 0));
  assert.deepEqual(preset.filters, [
    {kind:'low_shelf',frequency:91,gain:4.5,q:0.67},
    {kind:'peak',frequency:390,gain:-2,q:2.21},
    {kind:'high_shelf',frequency:7700,gain:-2.4,q:0.73},
  ]);
});

test('GraphicEQ is projected onto the fixed bands with preamp headroom', () => {
  const preset = parseEqualizer('GraphicEQ: 31.25 3; 125 -3; 16000 -3;');
  assert.equal(preset.eq.length,10);
  assert.deepEqual(preset.eq.slice(0,3),[3,0,-3]);
  assert.equal(preset.preamp,-3);
  assert.deepEqual(preset.filters,[]);
});

test('invalid filters and mixed curve formats cannot change a preset', () => {
  assert.throws(() => parseEqualizer('Filter 1: ON PK Fc 900 Hz Gain 2 dB Q NaN'),/Q must be/);
  assert.throws(() => parseEqualizer('GraphicEQ: 125 -2; 125 -1'),/distinct/);
  assert.throws(() => parseEqualizer('Include: unset.txt'),/AutoEq or Equalizer APO/);
  assert.throws(() => parseEqualizer('GraphicEQ: 20 0; 2000 1\nFilter 1: ON PK Fc 900 Hz Gain 2 dB Q 1'),/either/);
});

test('catalog retains measurement identity and percent-encoded headphone variants', () => {
  const text = [
    '- [Reference (pad B)](./Lab/Over%20Ear/Reference%20(pad%20B)) by Lab',
    '- [Reference (pad B)](./Other/Over%20Ear/Reference%20(pad%20B)) by Other · target B',
    '- [Invalid](./Lab/Over%20Ear/%2E%2E) by Lab',
  ].join('\n');
  const results = parseAutoEqIndex(text);
  assert.equal(results.length,2);
  assert.deepEqual(results[0].path,['Lab','Over Ear','Reference (pad B)']);
  assert.equal(results[1].source,'Other · target B');
});
