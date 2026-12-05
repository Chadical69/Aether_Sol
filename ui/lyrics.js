export function parseLyrics(text) {
  const lines = [];
  const offset = Number(text.match(/\[offset:([+-]?\d+)\]/i)?.[1] || 0);
  for (const line of text.split(/\r?\n/)) {
    const start = line.match(/^\s*((?:\[\d+:\d+(?:[.:]\d+)?\])+)/);
    if (!start) continue;
    const words = line.slice(start[0].length).replace(/<\d+:\d+(?:[.:]\d+)?>/g,'').trim();
    for (const stamp of start[1].matchAll(/\[(\d+):(\d+(?:[.:]\d+)?)\]/g)) {
      const milliseconds = Number(stamp[1]) * 60000 + Math.round(Number(stamp[2].replace(':','.')) * 1000) + offset;
      const at = Math.max(0,milliseconds) / 1000;
      if (Number.isFinite(at)) lines.push({ at, text:words });
    }
  }
  return lines.sort((a,b) => a.at - b.at);
}

export function activeLyric(lines, position) {
  let start = 0;
  let end = lines.length;
  while (start < end) {
    const index = Math.floor((start + end) / 2);
    if (lines[index].at <= position) start = index + 1;
    else end = index;
  }
  return start - 1;
}
