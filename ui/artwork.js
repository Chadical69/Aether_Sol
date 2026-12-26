// Small queue and track rows use 33–40 CSS pixels. Keep PNG animation and transparency intact.
export async function listThumbnail(src) {
  if (!src?.startsWith('data:image/jpeg;')) return src;
  try {
    const image = new Image();
    image.src = src;
    await image.decode();
    const side = Math.min(image.naturalWidth,image.naturalHeight);
    const size = Math.max(160,Math.ceil(40 * window.devicePixelRatio));
    if (side <= size) return src;
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = size;
    const context = canvas.getContext('2d');
    if (!context) return src;
    context.imageSmoothingQuality = 'high';
    // Match the centered object-fit cover crop without another lossy JPEG pass.
    context.drawImage(image,(image.naturalWidth-side)/2,(image.naturalHeight-side)/2,side,side,0,0,size,size);
    const thumbnail = canvas.toDataURL('image/png');
    return thumbnail.startsWith('data:image/png;') ? thumbnail : src;
  } catch { return src; }
}

// Bound completed data URLs independently of the three concurrent native reads.
export function artworkLoader(read, display) {
  const cache = new Map(), pending = new Map(), waiting = new Set();
  let bytes = 0, active = 0;

  function forget(id) {
    bytes -= cache.get(id)?.length || 0;
    cache.delete(id);
    pending.delete(id);
    waiting.delete(id);
  }

  function pump() {
    while (active < 3 && waiting.size) {
      const id = waiting.values().next().value;
      waiting.delete(id);
      const targets = pending.get(id);
      if (![...targets].some(target => target.isConnected)) {
        pending.delete(id);
        continue;
      }
      active++;
      read(id).catch(() => null).then(src => {
        if (pending.get(id) !== targets) return;
        pending.delete(id);
        cache.set(id,src);
        bytes += src?.length || 0;
        while (cache.size > 48 || bytes > 16 * 1024 * 1024) forget(cache.keys().next().value);
        for (const target of targets) display(target,id,src);
      }).finally(() => {
        active--;
        pump();
      });
    }
  }

  return {
    load(id,target) {
      if (cache.has(id)) {
        const src = cache.get(id);
        cache.delete(id);
        cache.set(id,src);
        display(target,id,src);
        return;
      }
      if (!pending.has(id)) {
        pending.set(id,new Set());
        waiting.add(id);
      }
      pending.get(id).add(target);
      pump();
    },
    leave(id,target) {
      const targets = pending.get(id);
      if (targets && targets.delete(target) && !targets.size && waiting.has(id)) forget(id);
    },
    forget,
    clear() {
      pending.clear();
      waiting.clear();
      cache.clear();
      bytes = 0;
    }
  };
}
