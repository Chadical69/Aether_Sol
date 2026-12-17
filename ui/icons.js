const paths = {
  menu: '<path d="M3 6h18M3 12h18M3 18h18"/>',
  expand: '<path d="M9 4H4v5m11-5h5v5M4 15v5h5m11-5v5h-5"/>',
  collapse: '<path d="M4 9h5V4m6 0v5h5M4 15h5v5m6 0v-5h5"/>',
  home: '<path d="m3 11 9-8 9 8v9a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z"/>',
  history: '<path d="M3 12a9 9 0 1 1 2 6m-2-7V5m0 6h6m3-4v5l3 2"/>',
  music: '<path d="M9 18V5l12-2v13M9 18a3 2-20 1 1-6 1 3 2-20 1 1 6-1Zm12-2a3 2-20 1 1-6 1 3 2-20 1 1 6-1Z"/>',
  album: '<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="2.5"/><path d="M7 10a5 5 0 0 1 3-3m4 10a5 5 0 0 0 3-3"/>',
  artists: '<circle cx="10" cy="7" r="3"/><path d="M3 20v-2a5 5 0 0 1 5-5h4a5 5 0 0 1 5 5v2m2-7a4 4 0 0 1 3 4m-4-14a3 3 0 0 1 0 6"/>',
  genre: '<path d="M5 9v6m4-10v14m5-17v20m5-14v8"/>',
  folder: '<path d="M3 6a1 1 0 0 1 1-1h6l2 2h8a1 1 0 0 1 1 1v11H3z"/>',
  heart: '<path d="M20.8 5.8a5 5 0 0 0-7 0L12 7.5l-1.8-1.7a5 5 0 0 0-7 7L12 21l8.8-8.2a5 5 0 0 0 0-7Z"/>',
  queue: '<path d="M4 5h16M4 10h16M4 15h8m-8 5h8m4-6 5 3-5 3z"/>',
  playlist: '<path d="M4 5h16M4 10h11m-11 5h8m6 2v-6l4-1m-4 7a2 2 0 1 1-4 0 2 2 0 0 1 4 0Z"/>',
  settings: '<path d="M10 2h4l1 3 2 1 3-.5 2 3.5-2 2v2l2 2-2 3.5-3-.5-2 1-1 3h-4l-1-3-2-1-3 .5L2 15l2-2v-2L2 9l2-3.5 3 .5 2-1z"/><circle cx="12" cy="12" r="3"/>',
  plus: '<path d="M12 4v16M4 12h16"/>',
  left: '<path d="m14 6-6 6 6 6"/>', right: '<path d="m10 6 6 6-6 6"/>',
  search: '<circle cx="10.5" cy="10.5" r="6"/><path d="m15 15 5 5"/>',
  mini: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M12 12h9v8m-14-8 4-4m-4 0v4h4"/>',
  visual: '<path d="M3 12h4l2-7 4 14 2-9 2 2h4"/>',
  play: '<path d="m8 5 11 7-11 7z"/>', pause: '<path d="M9 5v14m6-14v14" stroke-width="3"/>',
  previous: '<path d="M5 5v14m14-14L8 12l11 7z" fill="currentColor"/>',
  next: '<path d="M19 5v14M5 5l11 7-11 7z" fill="currentColor"/>',
  shuffle: '<path d="M3 7h3c5 0 7 10 12 10h3m-4-4 4 4-4 4M3 17h3c2 0 4-3 5-4m2-4c1-1 3-2 5-2h3m-4-4 4 4-4 4"/>',
  repeat: '<path d="m17 2 4 4-4 4M3 11V9a3 3 0 0 1 3-3h15m-14 16-4-4 4-4m14-1v2a3 3 0 0 1-3 3H3"/>',
  repeatone: '<path d="m17 2 4 4-4 4M3 11V9a3 3 0 0 1 3-3h15m-14 16-4-4 4-4m14-1v2a3 3 0 0 1-3 3H3m8-7 1-1v5"/>',
  volume: '<path d="M3 9h4l5-4v14l-5-4H3zm13 0a4 4 0 0 1 0 6m2-9a8 8 0 0 1 0 12"/>',
  mute: '<path d="M3 9h4l5-4v14l-5-4H3zm13 0 5 6m0-6-5 6"/>',
  speaker: '<rect x="5" y="3" width="14" height="18" rx="2"/><circle cx="12" cy="14" r="3"/><path d="M12 7h.01"/>',
  close: '<path d="m6 6 12 12M6 18 18 6"/>',
  more: '<circle cx="5" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/>',
  arrow: '<path d="M3 12h17m-6-6 6 6-6 6"/>',
  download: '<path d="M12 3v12m-5-5 5 5 5-5M4 16v5h16v-5"/>'
};

export function icon(name) {
  return '<i aria-hidden="true"><svg viewBox="0 0 24 24">' + (paths[name] || paths.music) + '</svg></i>';
}

export function fillIcons(container) {
  for (const placeholder of container.querySelectorAll('[data-icon]')) placeholder.outerHTML = icon(placeholder.dataset.icon);
}

