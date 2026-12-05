export const bands = [31.25, 62.5, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
const kinds = new Map([['PK','peak'],['LS','low_shelf'],['LSC','low_shelf'],['HS','high_shelf'],['HSC','high_shelf']]);

function decimal(value, min, max, label) {
  const number = Number(value);
  if (!/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)$/u.test(value) || number < min || number > max) {
    throw new Error(label + ' must be between ' + min + ' and ' + max + '.');
  }
  return number;
}

function graphicBands(graph) {
  const points = graph.trim().replace(/;$/,'').split(';').map(point => {
    const [frequency, gain, extra] = point.trim().split(/\s+/);
    if (!gain || extra) throw new Error('GraphicEQ expects frequency and gain pairs separated by semicolons.');
    return [decimal(frequency,1,96000,'Frequency'), decimal(gain,-60,30,'Gain')];
  }).sort((a,b) => a[0] - b[0]);
  if (points.length < 2 || points.some(([frequency],i) => i && frequency === points[i-1][0])) {
    throw new Error('GraphicEQ needs at least two distinct frequencies.');
  }
  const last = points.at(-1);
  return bands.map(band => {
    let gain = band <= points[0][0] ? points[0][1] : last[1];
    const right = points.findIndex(([frequency]) => frequency > band);
    if (right > 0) {
      const [low,a] = points[right-1], [high,b] = points[right];
      gain = a + (b - a) * Math.log(band / low) / Math.log(high / low);
    }
    return Math.round(Math.max(-12,Math.min(12,gain)) * 10) / 10;
  });
}

export function parseEqualizer(text) {
  let preamp;
  let graphic;
  let hasFilters = false;
  const filters = [];
  for (const original of text.split(/\r\n?|\n/)) {
    const line = original.replace(/^\uFEFF/,'').split('#',1)[0].trim();
    if (!line) continue;
    const amp = line.match(/^Preamp:\s*(\S+)\s+dB$/i);
    if (amp) {
      if (preamp !== undefined) throw new Error('The EQ file contains more than one preamp.');
      preamp = decimal(amp[1],-24,12,'Preamp');
      continue;
    }
    const curve = line.match(/^GraphicEQ:\s*(.+)$/i);
    if (curve && !graphic) { graphic = graphicBands(curve[1]); continue; }
    if (/^Filter(?:\s+\d+)?:\s*OFF(?:\s|$)/i.test(line)) { hasFilters = true; continue; }
    const filter = line.match(/^Filter(?:\s+\d+)?:\s*ON\s+([a-z]+)\s+Fc\s+(\S+)\s+Hz\s+Gain\s+(\S+)\s+dB(?:\s+Q\s+(\S+))?$/i);
    const kind = filter && kinds.get(filter[1].toUpperCase());
    if (!kind || (kind === 'peak' && !filter[4])) {
      throw new Error('Use an AutoEq or Equalizer APO text preset with peak, shelf, or GraphicEQ settings.');
    }
    hasFilters = true;
    if (filters.length === 32) throw new Error('A preset can contain up to 32 active filters.');
    filters.push({kind, frequency:decimal(filter[2],10,24000,'Frequency'),
      gain:decimal(filter[3],-30,30,'Gain'), q:filter[4] ? decimal(filter[4],0.1,20,'Q') : Math.SQRT1_2});
  }
  if (hasFilters && graphic) throw new Error('Use either parametric filters or a GraphicEQ curve in one file.');
  if (!filters.length && !graphic) throw new Error('The preset contains no active filters or GraphicEQ curve.');
  // shortcut: GraphicEQ is sampled at Aether's ten bands, retain dense curves if the engine adds convolution.
  return { eq:graphic || bands.map(() => 0), filters, preamp:preamp ?? (graphic ? -Math.max(0,...graphic) : 0) };
}

export function parseAutoEqIndex(text) {
  const entries = [];
  for (const line of text.split(/\r?\n/)) {
    const result = line.match(/^- \[(.+)\]\(\.\/(.+)\) by (.+)$/);
    if (!result) continue;
    const [,name,url,source] = result;
    try {
      const path = url.split('/').map(part => decodeURIComponent(part));
      if (path.length === 3 && path.every(part => part && part !== '.' && part !== '..' && !/[\/\\\x00-\x1f]/.test(part))) {
        entries.push({name, source, path, search:(name + ' ' + source).toLowerCase()});
      }
    } catch {
      // An invalid catalog entry cannot be downloaded.
    }
  }
  if (!entries.length) throw new Error('The AutoEq catalog did not contain any profiles.');
  return entries;
}
