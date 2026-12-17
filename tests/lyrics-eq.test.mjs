import assert from 'node:assert/strict';
import test from 'node:test';
import { activeLyric, lyricParts, lyricProgress, lyricScrollProgress, parseLyrics } from '../ui/lyrics.js';
import { parseAutoEqIndex, parseEqualizer } from '../ui/equalizer.js';

test('lyric scrolling eases to a stop without overshooting on delayed frames', () => {
  assert.equal(lyricScrollProgress(-1),0);
  assert.ok(lyricScrollProgress(270) > .5);
  assert.ok(lyricScrollProgress(270) < 1);
  assert.equal(lyricScrollProgress(540),1);
  assert.equal(lyricScrollProgress(1200),1);
});

test('LRC follows repeated timestamps, offsets, and seeks backward', () => {
  const lines = parseLyrics('[offset:-50]\n[00:05.05][00:09.05]Refrain\n[00:02.05]<00:02.05>First [3:50] line');
  assert.deepEqual(lines.map(({at,text}) => ({at,text})), [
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

test('enhanced lyrics reuse word timings on a repeated cue and honor a closing timestamp', () => {
  const lines = parseLyrics('[offset:-50]\n[00:04.05][00:12.05]<00:04.05>Into <00:04.55>the light<00:05.55>\n[00:20.05]Next line');
  const first = lyricParts(lines[0],lines[1],30);
  const repeated = lyricParts(lines[1],lines[2],30);
  assert.deepEqual(first, [
    {text:'Into ',at:4,end:4.5},
    {text:'the light',at:4.5,end:5.5}
  ]);
  assert.deepEqual(repeated, [
    {text:'Into ',at:12,end:12.5},
    {text:'the light',at:12.5,end:13.5}
  ]);
  assert.equal(lyricProgress(repeated[1],12.49),0);
  assert.equal(lyricProgress(repeated[1],13),50);
  assert.equal(lyricProgress(repeated[1],13.5),100);
  assert.equal(lyricProgress(repeated[1],12),0);
});

test('standard lyrics sweep between line cues and end by the track duration', () => {
  const lines = parseLyrics('[00:04.00]Day light\n[00:08.50]Fade out');
  const first = lyricParts(lines[0],lines[1],10.5);
  assert.deepEqual(first, [
    {text:'Day ',at:4,end:6},
    {text:'light',at:6,end:8.5}
  ]);
  assert.equal(lyricProgress(first[0],5),50);
  assert.equal(lyricParts(lines[1],undefined,10.5).at(-1).end,10.5);
  assert.deepEqual(lyricParts({at:8,text:''},lines[1],10.5),[]);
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
