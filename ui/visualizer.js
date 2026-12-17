export function coverColor(pixels) {
  let best = 0, color = '';
  for (let i = 0; i < pixels.length; i += 4) {
    const r = pixels[i], g = pixels[i+1], b = pixels[i+2];
    const high = Math.max(r,g,b);
    const score = (high - Math.min(r,g,b)) * high * pixels[i+3];
    if (score > best) {
      best = score;
      color = 'rgb(' + [r,g,b].join(',') + ')';
    }
  }
  return color;
}

export function glowLevel(wave) {
  let energy = 0;
  for (const sample of wave) energy += sample * sample;
  return .34 + .66 * Math.min(1,4 * Math.sqrt(energy / (wave.length || 1)));
}

let transform;

function plan(length) {
  const order = new Uint16Array(length);
  for (let i = 1, reversed = 0; i < length; i++) {
    let bit = length >> 1;
    while (reversed & bit) { reversed ^= bit; bit >>= 1; }
    reversed ^= bit;
    order[i] = reversed;
  }
  const angle = 2 * Math.PI / length;
  return {
    length, order,
    window: Float32Array.from(order,(_,i) => 0.5 - 0.5 * Math.cos(angle * i)),
    cos: Float32Array.from({length:length/2},(_,i) => Math.cos(angle * i)),
    sin: Float32Array.from({length:length/2},(_,i) => -Math.sin(angle * i)),
    real: new Float32Array(length), imaginary: new Float32Array(length)
  };
}

export function spectrum(wave, rate = 48000) {
  if (wave.length < 2 || (wave.length & (wave.length - 1))) return [];
  if (transform?.length !== wave.length) transform = plan(wave.length);
  const {length, order, window, cos, sin, real, imaginary} = transform;
  for (let i = 0; i < length; i++) {
    real[order[i]] = wave[i] * window[i];
    imaginary[i] = 0;
  }
  for (let size = 2; size <= length; size *= 2) {
    const half = size / 2;
    const step = length / size;
    for (let base = 0; base < length; base += size) {
      for (let j = 0; j < half; j++) {
        const lo = base + j;
        const hi = lo + half;
        const r = real[hi] * cos[j * step] - imaginary[hi] * sin[j * step];
        const im = real[hi] * sin[j * step] + imaginary[hi] * cos[j * step];
        real[hi] = real[lo] - r;
        imaginary[hi] = imaginary[lo] - im;
        real[lo] += r;
        imaginary[lo] += im;
      }
    }
  }
  const highest = Math.min(16000, rate / 2);
  const lowest = Math.min(highest, Math.max(40, rate / length));
  const bound = i => Math.round(lowest * Math.pow(highest / lowest, i / 42) * length / rate);
  return Array.from({length:42},(_,i) => {
    let peak = 0;
    const left = Math.max(1, bound(i));
    const right = Math.min(length / 2, Math.max(left, bound(i + 1) - 1));
    for (let bin = left; bin <= right; bin++) peak = Math.max(peak,Math.hypot(real[bin], imaginary[bin]));
    const magnitude = peak * 4 / length;
    return Math.max(0,Math.min(1,1 + 20 * Math.log10(magnitude) / 66));
  });
}

export function draw(canvas, wave, mode, color, rate) {
  if (!canvas || !wave.length) return;
  const ctx = canvas.getContext('2d');
  const width = canvas.clientWidth;
  const height = canvas.clientHeight;
  if (!ctx || width <= 0 || height <= 0) return;
  const scale = Math.min(2, window.devicePixelRatio || 1);
  if (canvas.width !== Math.round(width * scale) || canvas.height !== Math.round(height * scale)) {
    canvas.width = Math.round(width * scale);
    canvas.height = Math.round(height * scale);
  }
  ctx.setTransform(scale, 0, 0, scale, 0, 0);
  ctx.clearRect(0, 0, width, height);
  ctx.strokeStyle = color;
  ctx.fillStyle = color;
  ctx.lineWidth = 1.55;
  if (mode === 'wave' || mode === 'minimal') {
    const strength = mode === 'minimal' ? 0.19 : 0.46;
    ctx.beginPath();
    wave.forEach((sample, i) => ctx.lineTo(i / (wave.length - 1) * width, height * (0.5 - sample * strength)));
    ctx.stroke();
    return;
  }
  const bins = spectrum(wave, rate);
  if (mode === 'spectrum') {
    ctx.beginPath();
    bins.forEach((bin, i) => ctx.lineTo(i / (bins.length - 1) * width, height - 5 - bin * (height - 10)));
    ctx.stroke();
    return;
  }
  if (mode === 'circle') {
    const radius = Math.min(width, height) * 0.27;
    bins.forEach((bin, i) => {
      const angle = i / bins.length * Math.PI * 2;
      ctx.beginPath();
      ctx.moveTo(width / 2 + Math.cos(angle) * radius, height / 2 + Math.sin(angle) * radius);
      ctx.lineTo(width / 2 + Math.cos(angle) * (radius + 2 + 22 * bin), height / 2 + Math.sin(angle) * (radius + 2 + 22 * bin));
      ctx.stroke();
    });
    return;
  }
  const gradient = ctx.createLinearGradient(0, 0, 0, height);
  gradient.addColorStop(0, color);
  gradient.addColorStop(1, color + '36');
  ctx.fillStyle = gradient;
  const step = width / bins.length;
  bins.forEach((bin, i) => ctx.fillRect(i * step + 1, height - 3 - bin * (height - 8), Math.max(1, step - 3), 2 + bin * (height - 8)));
}

