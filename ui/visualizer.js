export function spectrum(wave) {
  const bins = [];
  for (let bin = 1; bin <= 42; bin++) {
    let real = 0;
    let imaginary = 0;
    const frequency = (Math.PI * 2 * bin) / wave.length;
    for (let n = 0; n < wave.length; n++) {
      const window = 0.5 - 0.5 * Math.cos(Math.PI * 2 * n / (wave.length - 1));
      real += Math.cos(frequency * n) * wave[n] * window;
      imaginary += Math.sin(frequency * n) * wave[n] * window;
    }
    bins.push(Math.min(1, Math.sqrt(Math.hypot(real, imaginary) / wave.length) * 3));
  }
  return bins;
}

export function draw(canvas, wave, mode, color) {
  if (!canvas || !wave.length) return;
  const ctx = canvas.getContext('2d');
  const width = canvas.clientWidth;
  const height = canvas.clientHeight;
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
  const bins = spectrum(wave);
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
  const step = width / bins.length;
  bins.forEach((bin, i) => ctx.fillRect(i * step + 1, height - 3 - bin * (height - 8), Math.max(1, step - 3), 2 + bin * (height - 8)));
}

