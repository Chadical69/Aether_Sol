const timestamp = (minutes,seconds) => Number(minutes) * 60000 + Math.round(Number(seconds.replace(':','.')) * 1000);

export function parseLyrics(text) {
  const lines = [];
  const offset = Number(text.match(/\[offset:([+-]?\d+)\]/i)?.[1] || 0);
  for (const line of text.split(/\r?\n/)) {
    const start = line.match(/^\s*((?:\[\d+:\d+(?:[.:]\d+)?\])+)/);
    if (!start) continue;
    const body = line.slice(start[0].length).trim();
    const stamps = [...start[1].matchAll(/\[(\d+):(\d+(?:[.:]\d+)?)\]/g)];
    const origin = timestamp(stamps[0][1],stamps[0][2]);
    const markers = [...body.matchAll(/<(\d+):(\d+(?:[.:]\d+)?)>/g)];
    const words = body.replace(/<\d+:\d+(?:[.:]\d+)?>/g,'').trim();
    for (const stamp of stamps) {
      const milliseconds = timestamp(stamp[1],stamp[2]) + offset;
      const at = Math.max(0,milliseconds) / 1000;
      if (!Number.isFinite(at)) continue;
      const cue = {at,text:words};
      if (markers.length) {
        const parts = [];
        let startAt = at;
        let textStart = 0;
        for (const marker of markers) {
          const value = (timestamp(marker[1],marker[2]) - origin + milliseconds) / 1000;
          const end = Number.isFinite(value) ? Math.max(startAt,value) : startAt;
          const part = body.slice(textStart,marker.index);
          if (part) parts.push({text:part,at:startAt,end});
          startAt = end;
          textStart = marker.index + marker[0].length;
        }
        const tail = body.slice(textStart);
        if (tail) parts.push({text:tail,at:startAt});
        cue.parts = parts;
      }
      lines.push(cue);
    }
  }
  return lines.sort((a,b) => a.at - b.at);
}

export function lyricParts(line, next, duration) {
  const lastStart = line.parts?.at(-1)?.at ?? line.at;
  // shortcut: an open-ended final cue uses an estimated duration until a closing timestamp is available.
  const end = next && next.at > line.at ? next.at :
    Math.min(duration > lastStart ? duration : Infinity,Math.max(line.at + 4,lastStart + 0.8));
  if (line.parts?.length) {
    return line.parts.map(part => ({...part,end:Math.max(part.at,Math.min(part.end ?? end,end))}));
  }
  const words = line.text.match(/\S+\s*/g) || [];
  const total = words.reduce((length,word) => length + word.length,0);
  let length = 0;
  return words.map(text => {
    const at = line.at + (end - line.at) * length / total;
    length += text.length;
    return {text,at,end:line.at + (end - line.at) * length / total};
  });
}

export function lyricScrollProgress(elapsedMs) {
  const t = Math.min(1,Math.max(0,elapsedMs / 540));
  return 1 - (1 - t) ** 4;
}

export function lyricProgress(part, position) {
  if (position < part.at) return 0;
  if (position >= part.end) return 100;
  return Math.round(100 * (position - part.at) / (part.end - part.at));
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
