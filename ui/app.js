import { icon, fillIcons } from './icons.js';
import { Queue } from './queue.js';
import { artworkLoader, listThumbnail } from './artwork.js';
import { coverColor, draw, glowLevel } from './visualizer.js';
import { activeLyric, lyricParts, lyricProgress, lyricScrollProgress, parseLyrics } from './lyrics.js';
import { bands, parseAutoEqIndex, parseEqualizer } from './equalizer.js';

const $ = (selector, node = document) => node.querySelector(selector);
const $$ = (selector, node = document) => [...node.querySelectorAll(selector)];
const android = /Android/i.test(navigator.userAgent);
async function invoke(command, data = {}) {
  if (android && command === 'file_dialog' && ['audio','folders'].includes(data.kind)) {
    const ok = await dialog('Import music','<p>Aether copies music and related files to private storage for offline playback. Use Refresh in Settings to import folder updates.</p>','Choose');
    if (!ok) return [];
  }
  return window.__TAURI__.core.invoke(command, data);
}
const listen = (event, callback) => window.__TAURI__.event.listen(event, callback);
const esc = input => String(input ?? '').replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'})[c]);
const time = seconds => {
  const s = Math.max(0, Math.floor(seconds || 0));
  return Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0');
};
const views = {
  home:['Home','home'], history:['Recently played','history'], songs:['All songs','music'],
  albums:['Albums','album'], artists:['Artists','artists'], genres:['Genres','genre'],
  folders:['Folders','folder'], favorites:['Favorites','heart'], queue:['Queue','queue'],
  playlists:['Playlists','playlist'], duplicates:['Possible Duplicates','album'], settings:['Settings','settings'], now:['Now Playing','visual'], search:['Search','search']
};
const eqPresets = {
  Flat:[0,0,0,0,0,0,0,0,0,0], Rock:[5,4,3,0,-1,-1,1,3,4,5], Pop:[-1,1,3,4,4,1,0,-1,-1,-1],
  Jazz:[4,3,1,2,-1,-1,0,1,3,4], Classical:[4,3,2,1,-1,-1,0,2,3,4],
  Electronic:[5,4,1,0,-2,1,1,2,4,5], 'Bass Boost':[7,5,4,2,0,0,0,0,0,0], Vocal:[-2,-1,0,2,4,4,3,1,-1,-2]
};
const defaultFx = { eq:[...eqPresets.Flat], filters:[], preamp:0, bass:0, width:1, balance:0, surround:0, replay_gain:false, fade_in:0, fade_out:0, speed:1 };
const defaults = { theme:'midnight', accent:'#e4ab68', volume:0.8, device:null, rate:null, crossfade:0, fx:defaultFx,
  top:false, notifications:false, visual:'bars', metadata:'off', presets:{}, eqName:'Flat' };
let prefs = {...defaults, fx:{...defaultFx}};
const themeAccent = () => prefs.theme === 'aurora' ? '#8fd8b8' : prefs.accent;
let roots = [], playlists = [], favorites = new Set(), devices;
let track = null, position = 0, playing = false, running = false, draggingSeek = false;
let queue = new Queue(), bufferedNext = -1, transition = 0, transportRevision = 0;
let version = '', scanStatus = '', lyricText = '', timed = [], nowPanel = 'lyrics', mini = false, sleepTimer;
let loadingLyrics = false, followLyrics = true, lyricRequest = 0;
let autoeqCatalog, autoeqLoading = false, autoeqDownloading = false;
const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)');
let current = { view:'home', filter:'', offset:0 }, nav = [current], navIndex = 0, revision = 0;
let recentRows = [], rowSource = { view:'songs',filter:'',text:'',sort:'recent' }, sort = 'recent';
let saveTimer, searchTimer, toastTimer, lastSaved = 0, lastError = '';
let mediaFingerprint = '';
const tracks = new Map();
const page = $('#main');
const pageSize = 150; // Matches browse and get_tracks in database.rs.
const pageOffset = index => Math.floor(Math.max(0,index)/pageSize)*pageSize;

function toast(message) {
  $('#toast').textContent = message;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { $('#toast').textContent = ''; }, 4600);
}
function report(error) { toast(typeof error === 'string' ? error : error.message || String(error)); }
const run = work => Promise.resolve().then(work).catch(report);
const button = (label, action, glyph = '', style = 'soft', extras = '') =>
  `<button class="${style}" data-action="${action}" ${extras}>${glyph ? icon(glyph) : ''}${esc(label)}</button>`;
const iconButton = (label, action, glyph, extras = '') =>
  `<button type="button" class="icon" data-action="${action}" title="${esc(label)}" aria-label="${esc(label)}" ${extras}>${icon(glyph)}</button>`;
const fallback = (text, replacement) => text || replacement;
const attr = (name, value) => ` data-${name}="${esc(value)}"`;
const setTrack = item => {
  if (!tracks.has(item.id) && tracks.size >= 1024) tracks.delete(tracks.keys().next().value);
  tracks.set(item.id, item);
  return item;
};
async function getTrack(id) { return tracks.get(id) || setTrack(await invoke('get_track', {id})); }
function art(id, glyph = 'music') {
  return `<span class="art"${id ? attr('art',id) : ''}>${icon(glyph)}</span>`;
}

const artCache = artworkLoader(async key => {
  const small = key.startsWith('row:');
  const src = await invoke('art',{id:Number(small ? key.slice(4) : key)});
  return small ? listThumbnail(src) : src;
},displayArt);
const artObserver = new IntersectionObserver(entries => {
  for (const {target, isIntersecting} of entries) {
    const id = target.dataset.art;
    const key = target.closest('.track-row, .queue-preview') ? 'row:'+id : id;
    if (isIntersecting && target.isConnected) artCache.load(key,target);
    else artCache.leave(key,target);
  }
}, { rootMargin:'80px' });
function displayArt(target,key,src) {
  artObserver.unobserve(target);
  if (!src || !target.isConnected || target.dataset.art !== key.replace(/^row:/,'') || target.querySelector('img')) return;
  const img = document.createElement('img');
  img.alt = '';
  img.decoding = 'async';
  const stage = target.closest('.listening');
  if (stage) img.onload = () => {
    if (!img.isConnected) return;
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 12;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.drawImage(img,0,0,12,12);
    stage.style.setProperty('--cover-color',coverColor(ctx.getImageData(0,0,12,12).data));
  };
  img.src = src;
  target.append(img);
}
function observeArt(node) { $$('[data-art]',node).forEach(el => artObserver.observe(el)); }

function sidebar() {
  const link = view => `<button class="nav" data-view="${view}">${icon(views[view][1])}${views[view][0]}</button>`;
  $('#navigation').innerHTML = '<div class="side-label">Discover</div>' + ['home','history'].map(link).join('') +
    '<div class="side-label">Library</div>' + ['songs','albums','artists','genres','folders','favorites','queue','playlists'].map(link).join('');
  $('#playlists').innerHTML = playlists.map(p => `<button class="nav" data-view="playlist" data-filter="${p.id}" ${p.rule ? '' : 'data-drop-playlist'} title="${esc(p.name)}">${icon(p.rule ? 'visual' : 'playlist')}<span>${esc(p.name)}</span></button>`).join('');
  for (const navButton of $$('.nav[data-view]')) {
    const active = navButton.dataset.view === current.view && (current.view !== 'playlist' || navButton.dataset.filter === current.filter);
    navButton.classList.toggle('active',active);
    if (active) navButton.setAttribute('aria-current','page');
    else navButton.removeAttribute('aria-current');
  }
}

function go(view, filter = '', offset = 0) {
  clearTimeout(searchTimer);
  if (view !== 'search') $('#search').value = '';
  current = { view, filter:String(filter), offset };
  nav = nav.slice(0, navIndex + 1);
  nav.push(current);
  navIndex++;
  page.scrollTop = 0;
  return render();
}
function stepNav(direction) {
  clearTimeout(searchTimer);
  const target = navIndex + direction;
  if (target < 0 || target >= nav.length) return;
  navIndex = target;
  current = nav[target];
  $('#search').value = current.view === 'search' ? current.filter : '';
  page.scrollTop = 0;
  return render();
}
async function lookup(view, filter = '', text = '', offset = 0, order = sort, preview = false) {
  const data = await invoke('browse',{view, filter, text, offset, sort:order, preview});
  data.tracks.forEach(setTrack);
  return data;
}

function empty(title, detail, glyph='album', action='') {
  return `<div class="empty">${icon(glyph)}<div><strong>${esc(title)}</strong>${esc(detail)}</div>${action}</div>`;
}
function section(title, action, content) {
  return `<section class="section"><div class="section-head"><h2>${esc(title)}</h2>${action || ''}</div>${content}</section>`;
}
function link(label, view) { return `<button class="quiet" data-view="${view}">${esc(label)}${icon('arrow')}</button>`; }
function head(title, summary, tools = '') {
  return `<div class="page-head"><div><h1>${esc(title)}</h1>${summary ? '<p>' + esc(summary) + '</p>' : ''}</div><div class="toolbar">${tools}</div></div>`;
}
function card(label, description, id, type, extra, glyph) {
  return `<button class="card" ${type} ${extra || ''}>${art(id,glyph)}<span class="card-action">${icon(type.includes('play-row') ? 'play' : 'arrow')}</span><strong>${esc(label)}</strong><small>${esc(description)}</small></button>`;
}
function cards(items, compact = false) { return `<div class="cards${compact ? ' tight' : ''}">${items.join('')}</div>`; }
function rows(items, scope = '', offset = 0) {
  if (!items.length) {
    if (current.view === 'search') return empty('No matching tracks','Try a different title, artist or album.','search',button('Clear search','clear-search','close'));
    if (current.view === 'playlist') return empty('No tracks in this playlist',scope ? 'Use Track actions to add songs.' : 'No songs match this smart playlist.','playlist');
    const message = {
      history:['No listening history yet','Tracks you play will appear here.','history'],
      favorites:['No favorites yet','Select the heart beside a track to save it here.','heart'],
      duplicates:['No possible duplicates','No tracks share the same title, artist and file size.','music']
    }[current.view];
    if (message) return empty(...message,button('Browse songs','browse-songs','music'));
    return empty('No tracks to display','Add a music folder or open audio files.','music',button('Add folder','folders','folder'));
  }
  return `<div class="track-list"><div class="track-row list-head" aria-hidden="true"><span></span><span>Title</span><span>Album</span><span>Time</span><span></span><span></span></div>${items.map((item,index) =>
    `<div class="track-row" ${scope ? `data-draggable="${scope}" data-index="${offset+index}"` : ''}>
    <button class="row-cover" data-action="${scope === 'queue' ? 'queue-play' : 'play-row'}" data-id="${item.id}" data-index="${offset+index}" aria-label="Play ${esc(item.title)}">${art(item.id)}<span class="cover-play">${icon('play')}</span></button>
    <button class="primary" draggable="true" data-action="${scope === 'queue' ? 'queue-play' : 'play-row'}" data-id="${item.id}" data-index="${offset+index}" title="${esc([item.title,item.artist].filter(Boolean).join(' · '))}"><strong>${esc(item.title)}</strong><small>${esc(fallback(item.artist,'Unknown artist'))}</small></button>
    <span class="album" title="${esc(item.album)}">${esc(fallback(item.album,'—'))}</span><time>${time(item.duration)}</time>
    ${iconButton('Favorite '+item.title,'favorite','heart',`data-id="${item.id}" aria-pressed="${favorites.has(item.id)}"`)}
    ${iconButton(scope === 'queue' ? 'Remove '+item.title+' from queue' : 'Track actions for '+item.title,scope === 'queue' ? 'queue-remove' : 'track-actions',scope === 'queue' ? 'close' : 'more',`data-id="${item.id}" data-index="${offset+index}"`)}
    </div>`).join('')}</div>`;
}
function pager(offset, total, more = false) {
  if (total <= pageSize && !offset) return '';
  const range = `${offset+1}–${Math.min(offset+pageSize,total)}`;
  return `<div class="toolbar pager">${button('Previous page','page-back','left','soft',offset <= 0 ? 'disabled' : '')}<small>${range}${more ? '' : ' of '+total}</small>${button('Next page','page-next','right','soft',offset+pageSize >= total ? 'disabled' : '')}</div>`;
}

async function home(pass) {
  const [newest, history, albums, liked] = await Promise.all([
    lookup('songs','','',0,'recent',true), lookup('history','','',0,sort,true),
    invoke('groups',{view:'recent_albums',limit:4,offset:0}), lookup('favorites','','',0,sort,true)
  ]);
  if (pass !== revision) return;
  recentRows = newest.tracks;
  rowSource = { view:'songs',filter:'',text:'',sort:'recent' };
  const featured = albums.filter(group => group.name).map(group => card(group.name, fallback(group.subtitle,`${group.count} tracks`),group.id,'data-action="open-group"',attr('view','albums') + attr('group',group.key ?? group.name) + attr('group-title',group.name),'album'));
  const choose = button('Add a folder','folders','folder','solid');
  const open = button('Open files','files','music');
  const hero = `<section class="hero"><h1>Your music library</h1><p>${newest.total ? `${newest.total.toLocaleString()} ${newest.total === 1 ? 'track' : 'tracks'} in your collection` : 'Add your music to listen offline'}</p><div class="toolbar">${newest.total ? button('Play library','play-library','play','solid') : choose}${open}</div></section>`;
  const recent = newest.tracks.slice(0,4).map(item => card(item.title,fallback(item.artist,'Unknown artist'),item.id,'data-action="play-row"',attr('id',item.id),'music'));
  const previous = history.tracks.slice(0,4).map(item => card(item.title,fallback(item.artist,'Unknown artist'),item.id,'data-action="play-row"',attr('id',item.id),'history'));
  const artistCards = liked.tracks.map(item => card(item.artist,fallback(item.album,'Favorite artist'),item.id,'data-action="open-group"',attr('view','artists')+attr('group',item.artist),'artists'));
  const playlistCards = playlists.slice(0,4).map(item => card(item.name,item.rule ? 'Smart playlist' : `${item.count} tracks`,0,'data-view="playlist"',attr('filter',item.id),'playlist'));
  const shortcuts = [
    ['songs','All songs','Browse your tracks'],
    ['albums','Albums','Explore by release'],
    ['playlists','Playlists','Open or create a mix']
  ].map(([view,label,description]) => `<button class="library-link" data-view="${view}"><span class="library-icon">${icon(views[view][1])}</span><span><strong>${label}</strong><small>${description}</small></span>${icon('arrow')}</button>`).join('');
  return hero +
    (previous.length ? section('Recently played',link('Listening history','history'),cards(previous,true)) : '') +
    (featured.length ? section('Recently added albums',link('Browse albums','albums'),cards(featured,true)) : '') +
    (recent.length ? section('Recently added tracks',link('All songs','songs'),cards(recent,true)) : section('Browse library','',`<div class="library-links">${shortcuts}</div>`)) +
    (artistCards.length ? section('Favorite artists',link('Favorites','favorites'),cards(artistCards,true)) : '') +
    (playlistCards.length ? section('Your playlists',link('All playlists','playlists'),cards(playlistCards,true)) : '');
}

async function browsePage(pass) {
  const {view, filter, offset} = current;
  if (['albums','artists','genres','folders'].includes(view) && !Object.hasOwn(current,'group')) {
    const items = await invoke('groups',{view,limit:pageSize+1,offset});
    if (pass !== revision) return;
    if (!items.length && offset) return paginate(-pageSize);
    const more = items.length > pageSize;
    if (more) items.pop();
    const names = items.map(group => {
      const name = view === 'folders' ? group.name.split(/[\\/]/).filter(Boolean).at(-1) : group.name;
      return card(fallback(name,'Unknown'),view === 'albums' && group.subtitle ? group.subtitle : `${group.count} tracks`,group.id,'data-action="open-group"',attr('view',view)+attr('group',group.key ?? group.name)+attr('group-title',name),views[view][1]);
    });
    return head(views[view][0],view === 'folders' ? `${roots.length} watched folders` : '',view === 'folders' ? button('Add folder','folders','folder') : '') +
      (names.length ? cards(names) : empty('Nothing here yet','Add music to populate your library.',views[view][1])) + pager(offset,offset + names.length + Number(more),more);
  }
  const group = current.group ?? filter;
  const queryView = view === 'search' ? 'songs' : view;
  const text = view === 'search' ? filter : '';
  const order = current.order ?? sort;
  const data = await lookup(queryView,group,text,offset,order);
  if (pass !== revision) return;
  if (offset && offset >= data.total) return paginate(pageOffset(data.total-1)-offset);
  recentRows = data.tracks;
  rowSource = {view:queryView,filter:group,text,sort:order};
  const count = `${data.total.toLocaleString()} ${data.total === 1 ? 'track' : 'tracks'}`;
  let title = Object.hasOwn(current,'group') ? fallback(current.groupTitle,'Unknown') : (views[view]?.[0] || 'Playlist');
  let tools = button('Play','play-library','play','solid',data.tracks.length ? '' : 'disabled');
  let scope = '';
  if (view === 'playlist') {
    const item = playlists.find(p => p.id === Number(filter));
    title = item?.name || title;
    scope = !item?.rule ? 'playlist' : '';
    tools += button('Export','export-playlist','download') + button('Edit','edit-playlist','more');
  } else if (!['history'].includes(view)) {
    tools += '<select id="sort" aria-label="Sort tracks">' + [['recent','Recently added'],['title','Title'],['artist','Artist'],['album','Album'],['duration','Duration']]
      .map(([v,label]) => `<option value="${v}"${order === v ? ' selected' : ''}>${label}</option>`).join('') + '</select>';
  }
  return head(view === 'search' ? `Results for “${filter}”` : title,count,tools) + rows(data.tracks,scope,offset) + pager(offset,data.total);
}

function openGroup(view, group, groupTitle = group) {
  clearTimeout(searchTimer);
  $('#search').value = '';
  current = {view,filter:'',group,groupTitle,offset:0};
  if (view === 'albums') current.order = 'album';
  nav = nav.slice(0,navIndex+1);
  nav.push(current);
  navIndex++;
  page.scrollTop = 0;
  return render();
}
function playlistPage() {
  return head('Playlists',`${playlists.length} saved`,button('Import M3U','import-playlist','download')+button('New playlist','new-playlist','plus','solid')) +
    (playlists.length ? cards(playlists.map(item => card(item.name,item.rule ? 'Smart playlist' : `${item.count} tracks`,0,'data-view="playlist"',attr('filter',item.id),'playlist'))) :
    empty('No playlists yet','Create a playlist or import an M3U file.','playlist'));
}
async function queueTracks(ids) {
  const page = new Map(ids.map(id => [id,tracks.get(id)]));
  const missing = [...page.keys()].filter(id => !page.get(id));
  if (missing.length) {
    const found = await invoke('get_tracks',{ids:missing});
    for (const item of found) page.set(item.id,setTrack(item));
  }
  return ids.map(id => page.get(id));
}
async function queueRows() {
  const ids = queue.items.slice(current.offset,current.offset+pageSize);
  const items = await queueTracks(ids);
  return items.map((item,i) => item || {id:ids[i],title:'Unavailable track',artist:'',album:'',duration:0});
}
async function queuePage() {
  const count = queue.items.length;
  if (current.offset && current.offset >= count) return paginate(pageOffset(count-1)-current.offset);
  if (!count) return head('Queue','') + empty('Your queue is empty','Play a track or add songs using Track actions.','queue',button('Browse songs','browse-songs','music'));
  const summary = count === 1 ? '1 track' : `${count.toLocaleString()} tracks · Drag an album name to reorder`;
  const jump = track && queue.current === track.id ? button('Current track','show-current','visual') : '';
  return head('Queue',summary,jump + button('Clear queue','clear-queue','close')) +
    rows(await queueRows(),'queue',current.offset) + pager(current.offset,queue.items.length);
}
let pendingLyrics;
function lyricDisplay() {
  if (loadingLyrics) {
    if (pendingLyrics !== lyricRequest) {
      const id = track.id, request = lyricRequest;
      pendingLyrics = request;
      run(() => fetchLyrics(id,request));
    }
    return '<p class="muted">Loading lyrics...</p>';
  }
  if (!timed) {
    timed = parseLyrics(lyricText).map((line,i,lines) => ({...line,parts:lyricParts(line,lines[i+1],track?.duration)}));
  }
  let content = '<p class="muted">No lyrics for this track.</p>';
  if (timed.length) {
    content = timed.map((line,i) => {
      const words = line.parts.map(({text},index) => {
        const word = text.trim();
        if (!word) return esc(text);
        const leading = text.length - text.trimStart().length;
        return esc(text.slice(0,leading)) + `<span class="lyric-word" dir="auto" data-part="${index}">${esc(word)}<span class="lyric-fill" aria-hidden="true">${esc(word)}</span></span>` +
          esc(text.slice(leading + word.length));
      }).join('');
      return `<button type="button" class="lyric-line" data-action="seek-lyric" data-index="${i}"${line.text ? '' : ` aria-label="Seek to ${time(line.at)}"`}>${words || '&nbsp;'}</button>`;
    }).join('');
  } else if (lyricText.trim()) {
    content = `<p>${esc(lyricText)}</p>`;
  }
  const download = lyricText.trim() ? '' : button('Download lyrics','download-lyrics','download');
  const follow = timed.length ? button('Follow playback','follow-lyrics','visual','soft',`aria-pressed="${followLyrics}"`) : '';
  return `<div class="lyrics" id="lyrics" tabindex="0" role="region" aria-label="Lyrics"${timed.length ? ' data-timed' : ''}>${content}</div>
    <div class="toolbar">${download}${follow}${button('Edit lyrics','edit-lyrics','more')}</div>`;
}
function loadLyrics(text) {
  lyricText = text;
  timed = null;
}

let scrollFrame;
function centerLyric(panel, top, animate) {
  cancelAnimationFrame(scrollFrame);
  const start = panel.scrollTop;
  const distance = top - start;
  if (!animate || reducedMotion.matches || Math.abs(distance) < 2) {
    panel.scrollTop = top;
    return;
  }
  const began = performance.now();
  function step(now) {
    if (!panel.isConnected || !followLyrics) return;
    const progress = lyricScrollProgress(now - began);
    panel.scrollTop = start + distance * progress;
    if (progress < 1) scrollFrame = requestAnimationFrame(step);
  }
  scrollFrame = requestAnimationFrame(step);
}
window.addEventListener('resize',() => syncLyrics(false,true));

function syncLyrics(animate = false, recenter = false) {
  const panel = $('#lyrics[data-timed]');
  if (!panel || !timed) return;
  const index = activeLyric(timed,position);
  const line = panel.children[index] ?? null;
  const previous = panel.querySelector('[aria-current="true"]');
  const changed = line !== previous;
  if (changed) {
    previous?.removeAttribute('aria-current');
    line?.setAttribute('aria-current','true');
  }
  if (line && !reducedMotion.matches) {
    line.toggleAttribute('data-sweeping',animate && !changed);
    for (const word of line.children) {
      const part = timed[index].parts[Number(word.dataset.part)];
      const progress = lyricProgress(part,position) + '%';
      if (word.style.getPropertyValue('--lyric-fill') !== progress) word.style.setProperty('--lyric-fill',progress);
    }
  }
  if (followLyrics && (changed || recenter)) {
    const top = line ? line.offsetTop - (panel.clientHeight - line.offsetHeight) / 2 : 0;
    centerLyric(panel,top,animate);
  }
}

function setLyricFollow(value) {
  if (followLyrics === value) return;
  followLyrics = value;
  $('[data-action=follow-lyrics]')?.setAttribute('aria-pressed',String(value));
  if (value) syncLyrics(true,true);
}
function codecDetails(item) {
  return [item.codec?.toUpperCase(),item.sample_rate ? item.sample_rate/1000 + ' kHz' : '',item.bit_depth ? item.bit_depth + ' bit' : '',
    item.bitrate ? Math.round(item.bitrate/1000) + ' kbps' : ''].filter(Boolean).map(value => `<span>${esc(value)}</span>`).join('');
}
async function nowPage() {
  if (!track) return head('Now Playing','') + empty('Nothing playing','Play a track to see artwork, lyrics and audio information.','visual',button('Browse songs','browse-songs','music'));
  const item = track;
  const controls = [['lyrics','Lyrics'],['queue','Queue'],['info','Track information']].map(([id,label]) =>
    `<button data-action="now-panel" data-panel="${id}" aria-pressed="${nowPanel === id}">${label}</button>`).join('');
  let details = nowPanel === 'lyrics' ? `<div id="lyrics-tab">${lyricDisplay()}</div>` : '';
  if (nowPanel === 'queue') {
    const ids = queue.items.slice(queue.index+1,queue.index+8);
    const next = await queueTracks(ids);
    details = '<div class="up-next">' + (next.map((entry,i) => entry ? `<button class="queue-preview" data-action="queue-play" data-index="${queue.index+i+1}">${art(entry.id)}<span><strong>${esc(entry.title)}</strong><small>${esc(fallback(entry.artist,'Unknown artist'))}</small></span><time>${time(entry.duration)}</time></button>` : '').join('') || '<p class="muted">No upcoming tracks.</p>') + '</div>' + link('Open queue','queue');
  }
  if (nowPanel === 'info') details = `<dl class="track-info"><dt>Album</dt><dd>${esc(fallback(item.album,'Unknown album'))}</dd>${[['Album artist',item.album_artist],['Year',item.year],['Genre',item.genre],['File',item.path]].filter(([,value]) => value).map(([label,value]) => `<dt>${label}</dt><dd>${esc(value)}</dd>`).join('')}</dl><div class="toolbar">${button('Edit tags','edit-tags','more','soft',attr('id',item.id))}${button('Replace artwork','change-art','album','soft',attr('id',item.id))}</div>`;
  const visual = prefs.visual === 'off' ? '' : '<div class="visual-frame"><canvas id="visual" aria-hidden="true"></canvas></div>';
  return `<section class="now" aria-label="Now playing"><div class="now-cover">${art(item.id,'album')}</div><div class="now-content"><h1>${esc(item.title)}</h1><p class="artist">${esc(fallback(item.artist,'Unknown artist'))}</p><div class="details">${codecDetails(item)}</div>${visual}<div class="segment" role="group" aria-label="Now playing panels">${controls}</div><div class="now-panel">${details}</div></div></section>`;
}

const opt = (id,label,selected) => `<option value="${esc(id)}"${String(selected) === String(id) ? ' selected' : ''}>${esc(label)}</option>`;
function field(label, control) { return '<label class="field"><span>' + esc(label) + '</span>' + control + '</label>'; }
function prefSelect(key, values, selected) {
  return `<select data-pref="${key}">${values.map(([value,label]) => opt(value,label,selected)).join('')}</select>`;
}
function effectRange(key, min, max, step) {
  return `<input type="range" data-fx="${key}" aria-label="${esc(key)}" min="${min}" max="${max}" step="${step}" value="${prefs.fx[key]}"><output>${prefs.fx[key]}</output>`;
}
function togglePref(key, value, type = 'pref') { return `<input type="checkbox" role="switch" data-${type}="${key}" ${value ? 'checked' : ''}>`; }
function setting(title, content, id = '') { return `<section class="setting" ${id ? attr('setting',id) : ''}><h2>${title}</h2>${content}</section>`; }
function equalizerControls() {
  const selected = prefs.eqName;
  const names = [...Object.keys(eqPresets),...Object.keys(prefs.presets),'Custom'];
  const preset = field('Preset',prefSelect('eqName',names.map(name => [name,name]),selected));
  const kinds = {peak:'Peak',low_shelf:'Low shelf',high_shelf:'High shelf'};
  const filters = prefs.fx.filters.length
    ? `<div class="eq-filter-list" tabindex="0" role="region" aria-label="Parametric filters"><table>
       <thead><tr><th scope="col">Filter</th><th scope="col">Hz</th><th scope="col">dB</th><th scope="col">Q</th></tr></thead>
       <tbody>${prefs.fx.filters.map(filter => `<tr><td>${esc(kinds[filter.kind])}</td><td>${esc(filter.frequency)}</td><td>${esc(filter.gain)}</td><td>${esc(Number(filter.q).toFixed(2))}</td></tr>`).join('')}</tbody></table></div>`
    : '<div class="bands">' + bands.map((freq,i) => `<label class="band"><output>${prefs.fx.eq[i]}</output><input type="range" min="-12" max="12" step=".1" data-band="${i}" value="${prefs.fx.eq[i]}" aria-label="${freq} Hz"><span>${freq >= 1000 ? freq/1000 + 'k' : Math.round(freq)}</span></label>`).join('') + '</div>';
  const tools = '<div class="toolbar eq-tools">' + button('Save preset','save-preset','plus') +
    button('Import EQ file','import-eq','download') +
    button('Browse AutoEq','browse-autoeq','search','soft','aria-expanded="false" aria-controls="autoeq-browser"') + '</div>';
  const browser = `<div id="autoeq-browser" hidden>
    <label class="dialog-field"><span>Headphone model</span><input id="autoeq-query" type="search" autocomplete="off" placeholder="Search AutoEq"></label>
    <p id="autoeq-status" class="muted" role="status"></p>
    <label class="dialog-field"><span>Matching profiles</span><select id="autoeq-results" size="5" disabled></select></label>
    ${button('Download and apply','download-eq','download','solid','disabled')}
    </div>`;
  return setting('Equalizer',preset + filters + field('Preamp (dB)',effectRange('preamp',-24,12,.1)) +
    tools + '<input type="file" id="eq-file" accept=".txt,.eq,text/plain" hidden aria-label="Equalizer preset file">' + browser);
}
function outputControls() {
  if (!devices) return '<p class="muted" role="status">Checking audio devices…</p>';
  const selected = devices.find(d => d.index === prefs.device);
  const options = devices.map(d => [d.index ?? '',(d.index === null ? 'System default - ' : '') + d.name + (d.hi_res ? ' (Hi-Res)' : '')]);
  if (!devices.some(d => d.index === null)) options.unshift(['','System default']);
  if (!selected && prefs.device != null) options.push([prefs.device,'Unavailable device']);
  const rates = selected?.rates || [];
  const choices = rates.map(rate => [rate,rate/1000 + ' kHz']);
  if (prefs.rate && !rates.includes(prefs.rate)) choices.push([prefs.rate,'Unavailable - using default']);
  return field('Device',prefSelect('device',options,prefs.device ?? '')) +
    field('Requested sample rate',prefSelect('rate',[['','Device default'],...choices],prefs.rate ?? '')) +
    (selected ? '<p class="muted">Driver default ' + selected.rate/1000 + ' kHz / ' + selected.depth + ' bit</p>' : '') +
    (selected?.hi_res ? '<p class="muted">Hi-Res output available up to ' + selected.hi_res/1000 + ' kHz (driver reported)</p>' : '');
}
function settingsPage() {
  const appearance = setting('Appearance',field('Theme',prefSelect('theme',[['midnight','Midnight'],['aurora','Aurora'],['amoled','AMOLED black'],['light','Light']],prefs.theme)) +
    field('Accent',`<input type="color" data-pref="accent" value="${esc(themeAccent())}" title="Aurora uses its mint theme accent"${prefs.theme === 'aurora' ? ' disabled' : ''}>`) +
    field('Visualizer',prefSelect('visual',[['off','Off'],['bars','Frequency bars'],['spectrum','Spectrum'],['wave','Waveform'],['circle','Circular spectrum'],['minimal','Minimal waveform']],prefs.visual)) +
    (android ? '' : field('Always on top',togglePref('top',prefs.top))));
  const audio = setting('Audio output','<div id="devices">' + outputControls() + '</div>' +
    button('Refresh devices','refresh-devices') +
    '<div id="output-detail" class="muted"></div>', 'audio');
  const equalizer = equalizerControls();
  const effects = setting('Playback and effects',field('Playback speed',effectRange('speed',.5,2,.05)) +
    field('Crossfade (seconds)',`<input type="range" data-pref="crossfade" min="0" max="8" step=".5" value="${prefs.crossfade}"><output>${prefs.crossfade}</output>`) +
    field('Fade in (seconds)',effectRange('fade_in',0,8,.5)) + field('Fade out (seconds)',effectRange('fade_out',0,8,.5)) +
    field('Bass boost (dB)',effectRange('bass',0,12,.5)) + field('Stereo width',effectRange('width',0,2,.05)) + field('Stereo ambience',effectRange('surround',0,1,.05)) +
    field('Balance',effectRange('balance',-1,1,.05)) + field('ReplayGain',togglePref('replay_gain',prefs.fx.replay_gain,'fx')));
  const folders = setting('Library folders',(roots.map(path => `<div class="field"><span title="${esc(path)}">${esc(path)}</span>${iconButton('Remove folder','remove-root','close',attr('path',path))}</div>`).join('') || '<p class="muted">No folders are being watched.</p>') +
    '<div class="toolbar">' + button('Add folder','folders','folder') + button('Refresh','refresh','history') + '</div>');
  const metadata = setting('Metadata', field('Online provider',prefSelect('metadata',[['off','Off'],['musicbrainz','MusicBrainz']],prefs.metadata)) +
    '<p class="muted">Lookups send the selected track’s title and artist to MusicBrainz. Cover Art Archive supplies optional artwork. Tag and lyric edits are stored in your library.</p>' +
    '<button class="quiet" data-view="duplicates">View possible duplicates →</button>');
  const keyboard = setting('Keyboard shortcuts','<div class="field"><span>Search</span><kbd>Ctrl / ⌘ + K</kbd></div><div class="field"><span>Play or pause</span><kbd>Space</kbd></div><div class="field"><span>Global transport</span><kbd>Ctrl / ⌘ + Shift + Space / ← / →</kbd></div>');
  const advanced = setting('Notifications and advanced',field('Track change alerts',togglePref('notifications',prefs.notifications)) +
    '<div class="toolbar">' + button('Sleep timer','sleep','history') + button(mini ? 'Exit mini-player' : 'Mini-player','mini','mini') + '</div>' +
    `<p class="muted">Aether ${esc(version)} · Uses FFmpeg under LGPL 2.1 or later.</p>`);
  return head('Settings','') + '<div class="settings-grid">' + appearance + audio + equalizer + effects + folders + metadata + (android ? '' : keyboard) + advanced + '</div>';
}

let immersive = false, switching = false, idleTimer, savedScroll;
function showControls() {
  document.body.classList.remove('idle');
  clearTimeout(idleTimer);
  if (immersive) idleTimer = setTimeout(() => document.body.classList.add('idle'),3500);
}
for (const event of ['pointermove','pointerdown','keydown','focusin']) {
  document.addEventListener(event,() => { if (immersive) showControls(); });
}
async function toggleFullscreen() {
  if (mini || !track || switching) return;
  switching = true;
  try {
    if (!immersive) savedScroll = page.scrollTop;
    await invoke('fullscreen',{enabled:!immersive});
    immersive = !immersive;
    document.body.classList.toggle('immersive',immersive);
    showControls();
    await render();
    page.scrollTop = immersive ? 0 : savedScroll;
    if (immersive) page.focus({preventScroll:true});
    else $('.topbar [data-action=fullscreen]').focus({preventScroll:true});
  } finally {
    switching = false;
  }
}

function listeningView() {
  return '<section class="listening">' + iconButton('Exit fullscreen (Esc)','fullscreen','collapse') +
    '<div class="sleeve">' + art(track.id,'album') + '<h1>' + esc(track.title) + '</h1><p>' +
    esc(fallback(track.artist,'Unknown artist')) + '</p></div><div id="lyrics-tab">' + lyricDisplay() + '</div></section>';
}

async function render() {
  const pass = ++revision;
  const view = immersive ? 'listening' : current.view;
  sidebar();
  $('[data-action=back]').disabled = navIndex === 0;
  $('[data-action=forward]').disabled = navIndex >= nav.length-1;
  let html;
  if (immersive) html = listeningView();
  else if (mini) {
    html = track ? '<div id="lyrics-tab">' + lyricDisplay() + '</div>' : head('Mini-player','Select a track in your library.');
  } else if (view === 'home') html = await home(pass);
  else if (view === 'settings') html = settingsPage();
  else if (view === 'playlists') html = playlistPage();
  else if (view === 'now') html = await nowPage();
  else if (view === 'queue') html = await queuePage();
  else html = await browsePage(pass);
  if (pass !== revision) return;
  const lyricScroll = followLyrics ? 0 : $('#lyrics')?.scrollTop || 0;
  const previousView = page.dataset.view;
  const previousPanel = $('.segment [aria-pressed=true]',page)?.dataset.panel;
  page.innerHTML = html;
  if (lyricScroll && $('#lyrics')) $('#lyrics').scrollTop = lyricScroll;
  page.dataset.view = mini ? 'mini' : view;
  if (!reducedMotion.matches) {
    const entering = previousView !== page.dataset.view ? page :
      previousPanel && previousPanel !== nowPanel && $('.now-panel',page);
    if (entering) entering.animate(
      [{ opacity: 0, transform: 'translateY(4px)' }, { opacity: 1, transform: 'none' }],
      { duration: 200, easing: 'cubic-bezier(.2,.7,.3,1)' }
    );
  }
  observeArt(page);
  updateTransport();
}

function applyTheme() {
  document.documentElement.dataset.theme = prefs.theme;
  const accent = themeAccent();
  document.documentElement.style.setProperty('--accent',accent);
  const [r,g,b] = accent.match(/[a-f\d]{2}/gi).map(part => {
    const value = parseInt(part,16)/255;
    return value <= .04045 ? value/12.92 : ((value+.055)/1.055)**2.4;
  });
  const light = .2126*r + .7152*g + .0722*b;
  const style = document.documentElement.style;
  style.setProperty('--ink',light > .179 ? '#000' : '#fff');
  style.setProperty('--progress',(prefs.theme === 'light' ? light > .18 : light < .22) ? 'var(--accent-text)' : accent);
  document.documentElement.classList.toggle('dark-accent',light < .30);
  const picker = $('[data-pref=accent]');
  if (picker) {
    picker.value = accent;
    picker.disabled = prefs.theme === 'aurora';
  }
}

function paintRange(input) {
  const ratio = (input.valueAsNumber - Number(input.min)) / (Number(input.max) - Number(input.min));
  input.style.setProperty('--fill', `${Math.max(0,Math.min(1,ratio || 0)) * 100}%`);
}

function paintPosition(value) {
  const seek = $('#seek');
  const length = track?.duration || 0;
  if (seek.max !== String(length || 1)) seek.max = length || 1;
  seek.value = Math.min(value,length || 1);
  const elapsed = time(value), left = time(Math.max(0,length - value));
  const remaining = length ? '−' + left : '0:00';
  const label = elapsed + ' elapsed, ' + left + ' remaining';
  if ($('#elapsed').textContent !== elapsed) $('#elapsed').textContent = elapsed;
  if ($('#duration').textContent !== remaining) $('#duration').textContent = remaining;
  if (seek.getAttribute('aria-valuetext') !== label) seek.setAttribute('aria-valuetext',label);
  paintRange(seek);
}

function updateTransport() {
  document.body.classList.toggle('playing',playing);
  if (!playing) $('.listening')?.style.removeProperty('--signal');
  $('#bar-title').textContent = track?.title || 'Nothing playing';
  $('#bar-artist').textContent = track?.artist || (track ? 'Unknown artist' : 'Choose music from your library');
  const target = $('#bar-art');
  const id = track?.id || 0;
  const favorite = $('#bar-favorite');
  favorite.dataset.id = id;
  favorite.disabled = !id;
  favorite.setAttribute('aria-pressed',String(favorites.has(id)));
  if (Number(target.dataset.art || 0) !== id) {
    target.replaceWith(document.createRange().createContextualFragment(art(id)));
    const currentArt = $('.track-btn .art');
    currentArt.id = 'bar-art';
    if (id) artObserver.observe(currentArt);
  }
  const control = $('#play');
  const action = playing ? 'Pause' : 'Play';
  if (control.getAttribute('aria-label') !== action) {
    control.setAttribute('aria-label',action);
    control.title = action;
    control.innerHTML = icon(playing ? 'pause' : 'play');
  }
  const shuffle = $('[data-action=shuffle]');
  shuffle.setAttribute('aria-pressed',String(queue.shuffle));
  const repeat = $('[data-action=repeat]');
  const mode = 'Repeat ' + queue.repeat;
  if (repeat.title !== mode) {
    repeat.title = mode;
    repeat.setAttribute('aria-label',mode);
    repeat.setAttribute('aria-pressed',String(queue.repeat !== 'off'));
    repeat.innerHTML = icon(queue.repeat === 'one' ? 'repeatone' : 'repeat');
  }
  const mute = $('[data-action=mute]');
  const muted = prefs.volume === 0;
  if (mute.getAttribute('aria-pressed') !== String(muted)) {
    mute.setAttribute('aria-pressed',String(muted));
    mute.innerHTML = icon(muted ? 'mute' : 'volume');
  }
  $('.topbar [data-action=fullscreen]').disabled = !track;
  $('#seek').disabled = !track?.duration;
  if (!draggingSeek) paintPosition(position);
  syncLyrics();
  paintRange($('#volume'));
  const index = page.dataset.view === 'queue' ? `[data-index="${queue.index}"]` : '';
  const active = track ? $$(`.track-row .primary[data-id="${track.id}"]${index}`,page) : [];
  for (const row of $$('.track-row[data-current=true]',page)) {
    const primary = $('.primary',row);
    if (active.includes(primary)) continue;
    row.removeAttribute('data-current');
    primary.removeAttribute('aria-current');
    $('.signal',row)?.remove();
  }
  for (const primary of active) {
    if (primary.hasAttribute('aria-current')) continue;
    primary.closest('.track-row').dataset.current = 'true';
    primary.setAttribute('aria-current','true');
    primary.insertAdjacentHTML('afterbegin','<span class="signal" aria-hidden="true"><span></span><span></span><span></span></span>');
  }
  syncMedia();
}

function syncMedia(force = false) {
  const key = [track?.id,track?.title,playing,running].join('|');
  if (!force && key === mediaFingerprint) return;
  const refreshTags = key !== mediaFingerprint;
  mediaFingerprint = key;
  invoke('media_state',{info:refreshTags ? track : null,playing,running,position}).catch(() => {});
}

let savedRevision, saving = Promise.resolve();
function saveSession() {
  lastSaved = Date.now();
  // Serialize edits and checkpoints so a delayed write cannot replace a newer queue.
  saving = saving.catch(() => {}).then(async () => {
    const revision = queue.revision;
    await invoke('settings',{key:'session',value:{...queue.state(savedRevision),position,id:track?.id || null}});
    savedRevision = revision;
  });
  return saving;
}
function scheduleSave() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => run(saveSession),180);
}
function savePrefs() { return invoke('settings',{key:'preferences',value:prefs}); }
async function audioPrefs() {
  await invoke('effects',{value:prefs.fx,crossfade:prefs.crossfade});
}
async function stageNext() {
  bufferedNext = queue.ahead(true);
  if (running) {
    try { await invoke('successor',{id:queue.items[bufferedNext] ?? null}); }
    catch { await invoke('successor',{id:null}); }
  }
}
async function refreshQueue() {
  await stageNext();
  scheduleSave();
  if (current.view === 'queue' || (current.view === 'now' && nowPanel === 'queue')) await render();
  else updateTransport();
}

async function trackChanged(item, record = true) {
  lyricRequest++;
  track = item;
  followLyrics = true;
  loadingLyrics = true;
  loadLyrics('');
  updateTransport();
  if (record) {
    invoke('record',{id:item.id}).catch(report);
    if (prefs.notifications) toast('Now playing · ' + item.title + (item.artist ? ' — ' + item.artist : ''));
  }
  if ('mediaSession' in navigator && typeof MediaMetadata !== 'undefined') {
    navigator.mediaSession.metadata = new MediaMetadata({title:item.title,artist:item.artist,album:item.album});
  }
  if (immersive || mini || current.view === 'now' || current.view === 'queue') await render();
}

async function fetchLyrics(id,request) {
  if (track?.id !== id || request !== lyricRequest) return;
  const value = await invoke('get_lyrics',{id}).catch(() => '');
  if (track?.id !== id || request !== lyricRequest) return;
  loadingLyrics = false;
  loadLyrics(value);
  const tab = $('#lyrics-tab');
  if (tab) {
    tab.innerHTML = lyricDisplay();
    syncLyrics(false,true);
  }
}

async function openIndex(index, at = 0, startPaused = false, record = true) {
  const sequence = ++transportRevision;
  const id = queue.items[index];
  if (!id) { running = false; playing = false; updateTransport(); return; }
  const item = await getTrack(id);
  if (sequence !== transportRevision) return;
  queue.select(index);
  bufferedNext = queue.ahead(true);
  opening = sequence;
  try {
    await invoke('play',{id,offset:at,device:prefs.device,rate:prefs.rate,paused:startPaused,nextId:queue.items[bufferedNext] ?? null});
  } finally {
    if (opening === sequence) opening = 0;
  }
  if (sequence !== transportRevision) return;
  position = at;
  playing = !startPaused;
  running = true;
  transition = 0;
  lastError = '';
  if (track?.id === item.id && !record) { updateTransport(); syncMedia(true); }
  else await trackChanged(item,record);
  scheduleSave();
}

async function toggle() {
  if (!running) {
    if (queue.current) { await openIndex(queue.index,position); return; }
    if (queue.items.length) { await openIndex(0); return; }
    if (recentRows.length) { await playRows(recentRows[0].id); return; }
    toast('Add or select a track to play.');
    return;
  }
  await invoke('pause',{paused:playing});
  playing = !playing;
  updateTransport();
  scheduleSave();
}
async function next(automatic = false) {
  const index = queue.ahead(automatic);
  if (index >= 0) await openIndex(index);
  else if (automatic) { running = false; playing = false; position = 0; await invoke('stop'); updateTransport(); scheduleSave(); }
}
async function previous() {
  if (position > 3 || queue.index === 0) { if (queue.current) await openIndex(queue.index,0,false,false); }
  else if (queue.index > 0) await openIndex(queue.index-1);
}
async function seekTo(value) {
  if (!track || !queue.current || !Number.isFinite(value)) return;
  await openIndex(queue.index,Math.max(0,Math.min(track.duration || Number.MAX_VALUE,value)),!playing,false);
}
async function playRows(id, rowIndex) {
  const items = await invoke('track_ids',rowSource);
  const index = Number.isFinite(rowIndex) && items[rowIndex] === id ? rowIndex : items.indexOf(id);
  queue.set(index < 0 ? [id] : items,index < 0 ? 0 : index);
  await openIndex(queue.index);
}
async function loudness(value) {
  prefs.volume = Math.max(0,Math.min(1,value));
  $('#volume').value = prefs.volume;
  await invoke('volume',{value:prefs.volume});
  updateTransport();
}
let unmuted = .8;

let busy = false, opening = 0;
async function poll() {
  if (!running || busy || opening) return;
  busy = true;
  const sequence = transportRevision;
  try {
    const glow = immersive && !reducedMotion.matches && $('.listening');
    const visualize = Boolean(glow || $('#visual')) && playing && !document.hidden;
    const status = await invoke('playback',{visualize,glow:Boolean(glow)});
    if (sequence !== transportRevision) return;
    const device = $('#output-detail');
    if (device && status.output) device.textContent = `Playing through ${status.output.name} · ${status.output.rate/1000} kHz · ${status.output.depth} bit · ${status.output.channels} channels`;
    if (status.error) {
      if (status.error !== lastError) report(status.error);
      lastError = status.error;
    }
    if (status.id && (status.transition !== transition || (track && status.id !== track.id))) {
      transition = status.transition;
      const index = queue.items[bufferedNext] === status.id ? bufferedNext : queue.items.indexOf(status.id);
      if (index >= 0) queue.select(index);
      position = status.position;
      await trackChanged(await getTrack(status.id));
      await stageNext();
      scheduleSave();
    }
    if (status.ended) {
      if (status.error) {
        running = false;
        playing = false;
        position = 0;
        await invoke('stop');
        updateTransport();
        scheduleSave();
      } else await next(true);
      return;
    }
    position = status.position;
    if (!draggingSeek) paintPosition(position);
    if (glow) glow.style.setProperty('--signal',glowLevel(visualize ? status.wave : []));
    else if (visualize) draw($('#visual'),status.wave,prefs.visual,themeAccent(),status.output?.rate);
    syncLyrics(playing && !status.paused);
    if (playing && Date.now()-lastSaved > 4000) await saveSession();
  } finally { busy = false; }
}

function dialog(title, html, verb = 'Save') {
  const box = $('#dialog');
  $('#dialog-title').textContent = title;
  $('#dialog-body').innerHTML = html;
  $('#dialog-ok').textContent = verb;
  box.returnValue = '';
  box.showModal();
  return new Promise(resolve => box.addEventListener('close',() => {
    const result = new FormData($('#dialog-form'));
    resolve(box.returnValue === 'ok' ? result : null);
  },{once:true}));
}
function textField(label,name,value = '', required = false,type='text') {
  return `<label class="dialog-field"><span>${esc(label)}</span><input type="${type}" name="${esc(name)}" value="${esc(value)}" ${required ? 'required' : ''} ${type === 'number' ? 'min="0" max="9999"' : ''}></label>`;
}
async function importFiles(paths, autoPlay = false) {
  if (!paths.length) return;
  const results = await invoke('import_files',{paths});
  if (results.failures.length) toast(results.failures.length === 1 ? results.failures[0] : `${results.failures.length} files could not be opened. ${results.failures[0]}`);
  else toast(`${results.ids.length} ${results.ids.length === 1 ? 'track' : 'tracks'} added`);
  if (autoPlay && results.ids.length) {
    queue.set(results.ids,0);
    await openIndex(0);
  }
  await render();
}
async function playlistAction(action, extra = {}) {
  const id = await invoke('playlist_action',{action,id:null,name:null,rule:null,tracks:null,...extra});
  playlists = await invoke('playlists');
  return id;
}
async function createPlaylist() {
  const form = await dialog('Create playlist',textField('Name','name','',true) + textField('Smart playlist search (optional)','rule'),'Create');
  if (form) await go('playlist',await playlistAction('create',{name:form.get('name'),rule:form.get('rule') || null}));
}
async function editPlaylist() {
  const id = Number(current.filter);
  const item = playlists.find(p => p.id === id);
  if (!item) return;
  const form = await dialog('Edit playlist',textField('Name','name',item.name,true) +
    '<label class="field"><span>Delete this playlist</span><input type="checkbox" name="delete"></label>');
  if (!form) return;
  if (form.has('delete')) { await playlistAction('delete',{id}); await go('playlists'); }
  else { await playlistAction('rename',{id,name:form.get('name')}); await render(); }
}
async function editTags(id) {
  const item = await getTrack(id);
  const fields = [['Title','title'],['Artist','artist'],['Album','album'],['Album artist','album_artist'],['Genre','genre'],['Year','year'],['Track','track'],['Disc','disc']];
  const form = await dialog('Edit library tags',fields.map(([label,key])=>textField(label,key,item[key],key==='title', ['track','disc'].includes(key) ? 'number' : 'text')).join(''));
  if (!form) return;
  const tags = Object.fromEntries(fields.map(([,key])=>[key,['track','disc'].includes(key) ? Number(form.get(key)) : form.get(key)]));
  const saved = setTrack(await invoke('update_tags',{id,tags}));
  if (track?.id === id) track = saved;
  await render();
}
async function trackActions(id,index) {
  const item = await getTrack(id);
  const choices = [['next','Play next'],['queue','Add to queue'],['tags','Edit library tags'],['art','Replace artwork']];
  if (prefs.metadata === 'musicbrainz') choices.push(['metadata','Look up metadata']);
  const manual = playlists.filter(p => !p.rule);
  choices.push(...manual.map(p => ['list-'+p.id,'Add to '+p.name]));
  if (current.view === 'playlist' && !playlists.find(p => p.id === Number(current.filter))?.rule) choices.push(['remove','Remove from this playlist']);
  const form = await dialog(item.title,'<label class="dialog-field"><span>Action</span><select name="action">' + choices.map(([id,label])=>opt(id,label,'')).join('') + '</select></label>','Apply');
  const action = form?.get('action');
  if (action === 'next' || action === 'queue') { queue.add(id,action === 'next'); await refreshQueue(); toast(action === 'next' ? 'Up next' : 'Added to queue'); }
  if (action === 'tags') await editTags(id);
  if (action === 'art') await changeArtwork(id);
  if (action === 'metadata') await lookupMetadata(item);
  if (action?.startsWith('list-')) { await playlistAction('append',{id:Number(action.slice(5)),tracks:[id]}); await render(); toast('Added to playlist'); }
  if (action === 'remove') {
    await invoke('playlist_order',{id:Number(current.filter),from:index,to:null});
    playlists = await invoke('playlists');
    await render();
  }
}
function refreshArtwork(id) {
  artCache.forget('row:'+id);
  artCache.forget(String(id));
  const barArt = $('#bar-art');
  if (Number(barArt.dataset.art) === id) {
    barArt.querySelector('img')?.remove();
    artObserver.unobserve(barArt);
    artObserver.observe(barArt);
  }
}

async function lookupMetadata(item) {
  toast('Searching MusicBrainz…');
  const matches = await invoke('find_metadata',{id:item.id});
  if (!matches.length) { toast('No matching releases found.'); return; }
  const options = matches.map((match,index) => opt(index,[match.title,match.artist,match.album,match.year].filter(Boolean).join(' · '),'')).join('');
  const form = await dialog('Choose a MusicBrainz release',
    `<label class="dialog-field"><span>Matching release</span><select name="match">${options}</select></label><label class="field"><span>Also download front cover</span><input name="cover" type="checkbox"></label>`,'Apply');
  if (!form) return;
  const choice = matches[Number(form.get('match'))];
  const tags = {
    title:choice.title, artist:choice.artist || item.artist, album:choice.album || item.album,
    year:choice.year || item.year, album_artist:item.album_artist, genre:item.genre, track:item.track, disc:item.disc
  };
  const saved = setTrack(await invoke('apply_metadata',{id:item.id,tags,release:form.has('cover') ? choice.release : null}));
  if (track?.id === item.id) track = saved;
  if (form.has('cover')) refreshArtwork(item.id);
  await render();
  toast('Library metadata updated');
}

async function changeArtwork(id) {
  const form = await dialog('Album artwork',`<label class="dialog-field"><span>Artwork source</span><select name="source"><option value="file">Choose a JPG or PNG</option><option value="default">Use original artwork</option></select></label>`,'Continue');
  if (!form) return;
  const useFile = form.get('source') === 'file';
  const [path] = useFile ? await invoke('file_dialog',{kind:'artwork'}) : [];
  if (useFile && !path) return;
  await invoke('set_artwork',{id,path:path ?? null});
  refreshArtwork(id);
  await render();
  toast(useFile ? 'Artwork updated' : 'Original artwork restored');
}
async function saveLyrics(id,text) {
  await invoke('save_lyrics',{id,text});
  if (track?.id !== id) return;
  lyricRequest++;
  loadingLyrics = false;
  followLyrics = true;
  loadLyrics(text);
  await render();
}

async function downloadLyrics(node) {
  const {id,title,artist} = track;
  const request = lyricRequest;
  const consent = await dialog('Download lyrics', '<p>Search LRCLIB using the title and artist?</p><strong>' +
    esc(title) + '</strong><span>' + esc(artist) + '</span>', 'Search');
  if (!consent || request !== lyricRequest) return;
  node.disabled = true;
  node.textContent = 'Searching...';
  try {
    const matches = await invoke('find_lyrics',{id});
    if (request !== lyricRequest || $('#dialog').open) return;
    if (!matches.length) return toast('No lyrics found on LRCLIB');
    const options = matches.map((m,i) => opt(i,[parseLyrics(m.lyrics).length ? 'Synced' : 'Plain',time(m.duration),m.title,m.artist,m.album].filter(Boolean).join(' - '),0));
    const pending = dialog('Choose lyrics for ' + title,
      '<label class="dialog-field">LRCLIB matches<select name="match">' + options.join('') +
      '</select></label><textarea aria-label="Lyrics preview" readonly></textarea>', 'Save to library');
    const select = $('#dialog select');
    const preview = $('#dialog textarea');
    select.onchange = () => { preview.value = matches[select.selectedIndex].lyrics; preview.scrollTop = 0; };
    select.onchange();
    if (!await pending) return;
    if (request !== lyricRequest) return toast('Track changed. Lyrics were not saved.');
    await saveLyrics(id,preview.value);
  } finally {
    node.disabled = false;
    node.textContent = 'Download lyrics';
  }
}

async function openSettings(focus = '') {
  await go('settings');
  if (focus) $('[data-setting="' + focus + '"]')?.scrollIntoView({block:'center'});
  await actions['refresh-devices']();
}

function selectEqualizer(preset) {
  prefs.fx.eq = [...(preset.eq || preset)];
  prefs.fx.filters = preset.filters || [];
  prefs.fx.preamp = preset.preamp || 0;
}

async function importEqualizer(name,text) {
  const preset = parseEqualizer(text);
  const base = name.trim().slice(0,150) || 'Imported EQ';
  let label = base;
  for (let suffix = 2; label === 'Custom' || Object.hasOwn(eqPresets,label) || Object.hasOwn(prefs.presets,label); suffix++) {
    label = `${base} (${suffix})`;
  }
  prefs.presets = {...prefs.presets,[label]:preset};
  prefs.eqName = label;
  selectEqualizer(preset);
  await audioPrefs();
  await savePrefs();
  await render();
  const select = $('[data-pref=eqName]');
  select?.focus({preventScroll:true});
  toast(preset.filters.length ? 'Equalizer preset applied' : 'GraphicEQ applied to 10 bands');
}

function showAutoEqResults() {
  const browser = $('#autoeq-browser');
  if (!browser || browser.hidden) return;
  const search = $('#autoeq-query').value.trim().toLowerCase();
  const results = $('#autoeq-results');
  const selected = results.value;
  const status = $('#autoeq-status');
  const options = [];
  if (autoeqCatalog && search.length >= 2) {
    const words = search.split(/\s+/);
    for (let index = 0; index < autoeqCatalog.length && options.length < 30; index++) {
      const entry = autoeqCatalog[index];
      if (words.every(word => entry.search.includes(word))) options.push(opt(index,`${entry.name} · ${entry.source}`,''));
    }
  }
  results.innerHTML = options.join('');
  results.disabled = !options.length;
  if (options.length) {
    results.value = selected;
    if (results.selectedIndex < 0) results.selectedIndex = 0;
  }
  $('[data-action=download-eq]').disabled = autoeqDownloading || !options.length;
  status.textContent = autoeqDownloading ? 'Downloading the selected profile…' :
    autoeqLoading ? 'Loading the AutoEq catalog…' : !autoeqCatalog ? 'Close and reopen the browser to retry.' :
    search.length < 2 ? 'Enter at least two characters to search.' :
    options.length === 0 ? 'No matching headphones.' : options.length === 30 ? 'Showing the first 30 matches.' :
    `${options.length} matching ${options.length === 1 ? 'profile' : 'profiles'}`;
}

async function browseAutoEq(node) {
  const browser = $('#autoeq-browser');
  browser.hidden = !browser.hidden;
  node.setAttribute('aria-expanded',String(!browser.hidden));
  if (browser.hidden) return;
  $('#autoeq-query').focus();
  if (autoeqCatalog || autoeqLoading) { showAutoEqResults(); return; }
  autoeqLoading = true;
  showAutoEqResults();
  try {
    autoeqCatalog = parseAutoEqIndex(await invoke('autoeq_file',{path:null}));
  } finally {
    autoeqLoading = false;
    showAutoEqResults();
  }
}

const actions = {
  fullscreen: toggleFullscreen,
  'refresh-devices': async () => {
    try {
      devices = await invoke('devices');
    } finally {
      devices ??= [];
      const controls = $('#devices');
      if (controls) controls.innerHTML = outputControls();
    }
  },
  back: () => stepNav(-1), forward: () => stepNav(1), 'browse-songs': () => go('songs'),
  toggle, next: () => next(), previous,
  shuffle: async () => { queue.shuffle = !queue.shuffle; queue.order = null; await refreshQueue(); },
  repeat: async () => { queue.repeat = ({off:'all',all:'one',one:'off'})[queue.repeat]; await refreshQueue(); },
  'play-library': () => recentRows.length && playRows(recentRows[0].id,0),
  'play-row': node => playRows(Number(node.dataset.id),Number(node.dataset.index)),
  'queue-play': node => openIndex(Number(node.dataset.index)),
  'show-current': async () => {
    const offset = pageOffset(queue.index);
    if (current.offset !== offset) await paginate(offset-current.offset);
    const button = $('.track-row[data-current=true] .primary',page);
    button?.focus({preventScroll:true});
    button?.scrollIntoView({block:'center'});
  },
  'clear-search': () => stepNav(-1),
  'queue-remove': async node => { const index = Number(node.dataset.index); if (index === queue.index) { await invoke('stop'); running = false; playing = false; track = null; position = 0; } queue.remove(index); await refreshQueue(); },
  'clear-queue': async () => { queue.set([],-1); track = null; playing = false; running = false; position = 0; ++transportRevision; await invoke('stop'); await refreshQueue(); },
  favorite: async node => {
    const id = Number(node.dataset.id);
    const value = !favorites.has(id);
    await invoke('favorite',{id,value});
    if (value) favorites.add(id); else favorites.delete(id);
    if (['home','favorites'].includes(current.view)) await render();
    else {
      $$('[data-action=favorite]').filter(button => Number(button.dataset.id) === id)
        .forEach(button => button.setAttribute('aria-pressed',String(value)));
      updateTransport();
    }
  },
  'open-group': node => openGroup(node.dataset.view,node.dataset.group,node.dataset.groupTitle),
  'page-back': () => paginate(-pageSize), 'page-next': () => paginate(pageSize),
  folders: async () => { for (const path of await invoke('file_dialog',{kind:'folders'})) { roots = await invoke('add_root',{path}); } await render(); },
  files: async () => importFiles(await invoke('file_dialog',{kind:'audio'}),true),
  refresh: async () => { await invoke('refresh'); toast('Library refresh requested'); },
  'remove-root': async node => { if (!await dialog('Remove music folder','<p class="muted">Remove this folder and its tracks from the Aether library?</p>','Remove')) return; roots = await invoke('remove_root',{path:node.dataset.path}); await render(); },
  'new-playlist': createPlaylist, 'edit-playlist': editPlaylist,
  'import-playlist': async () => { const [path] = await invoke('file_dialog',{kind:'playlist'}); if (!path) return; const id = await invoke('import_playlist',{path}); playlists = await invoke('playlists'); await go('playlist',id); },
  'export-playlist': async () => { if (await invoke('export_playlist',{id:Number(current.filter)})) toast('Playlist exported'); },
  'track-actions': node => trackActions(Number(node.dataset.id),Number(node.dataset.index)),
  'edit-tags': node => editTags(Number(node.dataset.id)),
  'change-art': node => changeArtwork(Number(node.dataset.id)),
  'now-panel': async node => {
    nowPanel = node.dataset.panel;
    await render();
    $('.segment [aria-pressed=true]')?.focus({preventScroll:true});
  },
  'download-lyrics': downloadLyrics,
  'edit-lyrics': async () => {
    const id = track.id;
    const form = await dialog('Edit lyrics',`<label class="dialog-field"><span>Plain text or LRC timestamps</span><textarea name="text">${esc(lyricText)}</textarea></label>`);
    if (form) await saveLyrics(id,form.get('text'));
  },
  'follow-lyrics': () => setLyricFollow(!followLyrics),
  'seek-lyric': node => seekTo(timed?.[Number(node.dataset.index)]?.at),
  'import-eq': () => $('#eq-file').click(),
  'browse-autoeq': browseAutoEq,
  'download-eq': async () => {
    const results = $('#autoeq-results');
    if (autoeqDownloading || results.selectedIndex < 0) return;
    const entry = autoeqCatalog[Number(results.value)];
    autoeqDownloading = true;
    showAutoEqResults();
    try {
      const text = await invoke('autoeq_file',{path:entry.path});
      await importEqualizer(`${entry.name} · ${entry.source} (AutoEq)`,text);
    } finally {
      autoeqDownloading = false;
      showAutoEqResults();
    }
  },
  'audio-settings': () => openSettings('audio'),
  mini: async () => { const value = !mini; await invoke('window_mode',{mini:value,top:value || prefs.top}); mini = value; document.body.classList.toggle('mini',mini); await render(); },
  mute: async () => { if (prefs.volume) { unmuted = prefs.volume; await loudness(0); } else await loudness(unmuted); await savePrefs(); },
  sleep: async () => {
    const form = await dialog('Sleep timer','<label class="dialog-field">Minutes (0 to cancel)<input type="number" min="0" max="360" value="30" name="minutes" required></label>','Set timer');
    if (!form) return;
    clearTimeout(sleepTimer);
    const minutes = Number(form.get('minutes'));
    if (minutes) sleepTimer = setTimeout(() => { if (playing) run(toggle); },minutes * 60000);
    toast(minutes ? `Playback will pause in ${minutes} min` : 'Sleep timer cleared');
  },
  'save-preset': async () => {
    const form = await dialog('Save equalizer preset',textField('Preset name','name','',true));
    const name = form?.get('name')?.trim();
    if (!name) return;
    if (Object.hasOwn(eqPresets,name) || name === 'Custom') throw new Error('Choose a different preset name');
    prefs.presets = {...prefs.presets,[name]:{eq:[...prefs.fx.eq],filters:[...prefs.fx.filters],preamp:prefs.fx.preamp}};
    prefs.eqName = name;
    await savePrefs(); await render();
  }
};

function paginate(delta) {
  current = {...current,offset:Math.max(0,current.offset+delta)};
  nav[navIndex] = current;
  page.scrollTop = 0;
  return render();
}

document.addEventListener('click', event => {
  const node = event.target.closest('button');
  if (!node || node.disabled) return;
  if (node.matches('.icon,.play') && !reducedMotion.matches) {
    node.animate([{scale:'.92 .86'},{scale:'1'}],{duration:180,easing:'ease-out'});
  }
  if (node.dataset.action) { const action = actions[node.dataset.action]; if (action) run(() => action(node)); return; }
  if (node.dataset.view) {
    run(() => node.dataset.view === 'settings' ? openSettings() : go(node.dataset.view,node.dataset.filter));
  }
});
const trackDragType = 'application/x-aether-track';
page.addEventListener('dragstart', event => {
  const source = event.target.closest('.track-row .primary');
  if (!source || !event.dataTransfer) return;
  event.dataTransfer.effectAllowed = 'copy';
  event.dataTransfer.setData(trackDragType,source.dataset.id);
});
const playlistNav = $('#playlists');
playlistNav.addEventListener('dragover', event => {
  const target = event.target.closest('[data-drop-playlist]');
  if (!target || !event.dataTransfer?.types.includes(trackDragType)) return;
  event.preventDefault();
  event.dataTransfer.dropEffect = 'copy';
  target.classList.add('drop-target');
});
playlistNav.addEventListener('dragleave', event => {
  const target = event.target.closest('[data-drop-playlist]');
  if (target && !target.contains(event.relatedTarget)) target.classList.remove('drop-target');
});
playlistNav.addEventListener('drop', event => {
  const target = event.target.closest('[data-drop-playlist]');
  if (!target || !event.dataTransfer?.types.includes(trackDragType)) return;
  event.preventDefault();
  target.classList.remove('drop-target');
  const id = Number(event.dataTransfer.getData(trackDragType));
  if (!Number.isSafeInteger(id) || id <= 0) return;
  run(async () => {
    await playlistAction('append',{id:Number(target.dataset.filter),tracks:[id]});
    await render();
    toast('Added to playlist');
  });
});
$('#search').addEventListener('input', event => {
  clearTimeout(searchTimer);
  const value = event.target.value.trim();
  searchTimer = setTimeout(() => run(() => {
    if (current.view === 'search') {
      if (!value) return stepNav(-1);
      current = {view:'search',filter:value,offset:0};
      nav[navIndex] = current;
      return render();
    }
    if (value) return go('search',value);
  }),180);
});
document.addEventListener('keydown', event => {
  if (!$('#dialog').open && (event.key === 'F11' || (immersive && event.key === 'Escape'))) {
    event.preventDefault();
    if (!event.repeat) run(toggleFullscreen);
    return;
  }
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k' && !$('#dialog').open && !mini && !immersive) {
    event.preventDefault();
    $('#search').focus();
    $('#search').select();
    return;
  }
  if (event.key === 'Escape' && document.activeElement === $('#search')) {
    event.preventDefault();
    clearTimeout(searchTimer);
    $('#search').value = '';
    $('#search').blur();
    if (current.view === 'search') run(() => stepNav(-1));
    return;
  }
  if (event.repeat || $('#dialog').open || event.target.closest('button,input,select,textarea,[contenteditable]')) return;
  if (event.code === 'Space') { event.preventDefault(); run(toggle); }
  if (event.key === 'ArrowLeft' && event.altKey) run(previous);
  if (event.key === 'ArrowRight' && event.altKey) run(() => next());
  if (event.key === 'MediaPlayPause') run(toggle);
  if (event.key === 'MediaTrackPrevious') run(previous);
  if (event.key === 'MediaTrackNext') run(() => next());
});
$('#seek').addEventListener('input',event => { draggingSeek = true; paintPosition(event.target.valueAsNumber); });
$('#seek').addEventListener('change',event => { draggingSeek = false; run(() => seekTo(Number(event.target.value))); });
$('#seek').addEventListener('pointercancel',() => { draggingSeek = false; });
$('#volume').addEventListener('input',event => run(() => loudness(Number(event.target.value))));
$('#volume').addEventListener('change',() => run(savePrefs));

page.addEventListener('wheel',event => {
  if (event.target.closest('#lyrics[data-timed]')) setLyricFollow(false);
}, {passive:true});
page.addEventListener('touchmove',event => {
  if (event.target.closest('#lyrics[data-timed]')) setLyricFollow(false);
}, {passive:true});
page.addEventListener('keydown',event => {
  if (['ArrowUp','ArrowDown','PageUp','PageDown','Home','End'].includes(event.key) &&
      event.target.closest('#lyrics[data-timed]')) setLyricFollow(false);
});
page.addEventListener('pointerdown',event => {
  const panel = event.target.closest('#lyrics[data-timed]');
  if (panel && event.clientX >= panel.getBoundingClientRect().left + panel.clientWidth) setLyricFollow(false);
});

let audioTimer;
page.addEventListener('input',event => {
  const node = event.target;
  if (node.id === 'autoeq-query') { showAutoEqResults(); return; }
  if (node.type !== 'range') return;
  const value = Number(node.value);
  const out = node.parentElement.querySelector('output');
  if (out) out.textContent = value;
  if (node.dataset.band !== undefined) { prefs.fx.eq[Number(node.dataset.band)] = value; prefs.eqName='Custom'; }
  if (node.dataset.fx) prefs.fx[node.dataset.fx] = value;
  if (node.dataset.fx === 'preamp') prefs.eqName = 'Custom';
  if (node.dataset.pref === 'crossfade') prefs.crossfade = value;
  clearTimeout(audioTimer);
  audioTimer = setTimeout(() => run(audioPrefs),65);
});
page.addEventListener('change',event => run(async () => {
  const node = event.target;
  if (node.id === 'eq-file') {
    const [file] = node.files;
    node.value = '';
    if (!file) return;
    if (file.size > 64_000) throw new Error('Choose an EQ text file under 64 KB.');
    await importEqualizer(file.name.replace(/\.(txt|eq)$/i,''),await file.text());
    return;
  }
  const key = node.dataset.pref;
  const fx = node.dataset.fx;
  if (node.id === 'sort') {
    if (current.order) current.order = node.value;
    else sort = node.value;
    await paginate(-current.offset);
    $('#sort')?.focus();
    return;
  }
  if (!key && !fx && node.dataset.band === undefined) return;
  if (key) prefs[key] = node.type === 'checkbox' ? node.checked : ['device','rate','crossfade'].includes(key) ?
    (node.value === '' ? null : Number(node.value)) : node.value;
  if (fx) prefs.fx[fx] = node.type === 'checkbox' ? node.checked : Number(node.value);
  if (key === 'device') {
    if (!devices.find(d => d.index === prefs.device)?.rates.includes(prefs.rate)) prefs.rate = null;
    $('#devices').innerHTML = outputControls();
    $('[data-pref=device]').focus();
  }
  if (key === 'eqName') {
    const preset = Object.hasOwn(prefs.presets,node.value) ? prefs.presets[node.value] : eqPresets[node.value];
    if (preset) selectEqualizer(preset);
    await render();
  }
  if (node.dataset.band !== undefined || fx === 'preamp') { const preset = $('[data-pref=eqName]'); if (preset) preset.value = 'Custom'; }
  if (key === 'theme' || key === 'accent') applyTheme();
  if (key === 'top') await invoke('top',{value:prefs.top});
  await audioPrefs();
  if (running && (['device','rate'].includes(key) || fx === 'speed')) await seekTo(position);
  await savePrefs();
}));

let dragging;
function reorder(kind,from,to) {
  return run(async () => {
    if (kind === 'queue') { queue.move(from,to); await refreshQueue(); return; }
    await invoke('playlist_order',{id:Number(current.filter),from,to});
    await render();
  });
}
page.addEventListener('pointerdown',event => {
  if (event.button !== 0) return;
  const grip = event.target.closest('[data-draggable] .album');
  const row = grip?.closest('[data-draggable]');
  if (!row) return;
  grip.setPointerCapture(event.pointerId);
  dragging = row;
  row.classList.add('dragging');
  event.preventDefault();
});
page.addEventListener('pointerup',event => {
  if (!dragging) return;
  const start = dragging;
  dragging = null;
  start.classList.remove('dragging');
  const row = document.elementFromPoint(event.clientX,event.clientY)?.closest('[data-draggable]');
  if (row && row !== start && row.dataset.draggable === start.dataset.draggable) {
    reorder(start.dataset.draggable,Number(start.dataset.index),Number(row.dataset.index));
  }
});
page.addEventListener('pointercancel',() => { dragging?.classList.remove('dragging'); dragging = null; });
page.addEventListener('keydown',event => {
  if (!event.shiftKey || !['ArrowUp','ArrowDown'].includes(event.key)) return;
  const row = event.target.closest('[data-draggable]');
  const target = event.key === 'ArrowUp' ? row?.previousElementSibling : row?.nextElementSibling;
  if (!target?.dataset.draggable) return;
  event.preventDefault();
  const index = Number(target.dataset.index);
  const kind = row.dataset.draggable;
  reorder(kind,Number(row.dataset.index),index).then(() => {
    $(`[data-draggable="${kind}"][data-index="${index}"] .primary`,page)?.focus();
  });
});

async function start() {
  if (android) {
    document.documentElement.classList.add('android');
    const menu = document.createElement('button');
    menu.className = 'icon menu';
    menu.innerHTML = icon('menu');
    menu.setAttribute('aria-label','Library navigation');
    $('.topbar').prepend(menu);
    const drawer = $('.sidebar');
    function showDrawer(open) {
      drawer.hidden = !open;
      menu.setAttribute('aria-expanded',String(open));
      if (open) $('.brand').focus();
    }
    showDrawer(false);
    menu.onclick = () => showDrawer(drawer.hidden);
    document.addEventListener('click',event => {
      if (!drawer.hidden && !menu.contains(event.target) &&
          (!drawer.contains(event.target) || event.target.closest('button'))) showDrawer(false);
    });
    window.aetherBack = () => {
      if ($('#dialog').open) $('#dialog').close('cancel');
      else if (!drawer.hidden) showDrawer(false);
      else if (immersive) run(toggleFullscreen);
      else if (mini) run(actions.mini);
      else if (navIndex) run(() => stepNav(-1));
      else return false;
      return true;
    };
  }
  fillIcons(document);
  if (/Mac/.test(navigator.platform)) $('#search-key').textContent = '⌘ K';
  const initial = await invoke('init');
  prefs = {...defaults,...initial.prefs,fx:{...defaultFx,...initial.prefs?.fx}};
  if (!/^#[a-f\d]{6}$/i.test(prefs.accent)) prefs.accent = defaults.accent;
  roots = initial.roots; playlists = initial.playlists; favorites = new Set(initial.favorites); version = initial.version;
  queue = new Queue(initial.session ?? {});
  applyTheme();
  await Promise.all([audioPrefs(),loudness(prefs.volume),invoke('top',{value:prefs.top})]);
  if (queue.current) {
    position = initial.session?.position || 0;
    const restored = await getTrack(queue.current).catch(() => null);
    if (restored) await trackChanged(restored,false);
  }
  let scanRefresh;
  await listen('scan-status',({payload}) => {
    scanStatus = payload;
    toast(scanStatus);
    if (!payload.startsWith('Scanning ') && !scanRefresh) {
      scanRefresh = setTimeout(() => {
        scanRefresh = null;
        artCache.clear();
        if (track && !$('#bar-art img')) refreshArtwork(track.id);
        run(render);
      },150);
    }
  });
  await listen('files-arrived',() => run(async () => importFiles(await invoke('pending_files'),true)));
  await listen('transport-shortcut',({payload}) => { if (actions[payload]) run(actions[payload]); });
  const mediaAction = (name,value) => run(async () => {
    switch (name) {
      case 'play': if (!playing) await toggle(); break;
      case 'pause': if (playing) await toggle(); break;
      case 'toggle': await toggle(); break;
      case 'next': await next(); break;
      case 'previous': await previous(); break;
      case 'position': await seekTo(value); break;
      case 'relative': await seekTo(position + value); break;
      case 'volume': await loudness(value); await savePrefs(); break;
      case 'stop': running = false; playing = false; position = 0; ++transportRevision; await invoke('stop'); updateTransport(); scheduleSave(); break;
    }
  });
  await listen('media-action',({payload}) => mediaAction(...payload));
  if (android) window.aetherMedia = mediaAction;
  if (!android && 'mediaSession' in navigator) for (const [name,fn] of [['play',()=>!playing && toggle()],['pause',()=>playing && toggle()],['nexttrack',next],['previoustrack',previous]]) {
    try { navigator.mediaSession.setActionHandler(name,() => run(fn)); } catch { /* Optional WebView capability. */ }
  }
  if (initial.files.length) await importFiles(initial.files,true);
  else await render();
  await invoke('frontend_ready');
  const tick = async () => {
    await run(poll);
    const animate = playing && (Boolean($('#visual, #lyrics[data-timed]')) || (immersive && !reducedMotion.matches)) && !document.hidden;
    setTimeout(tick,animate ? 45 : running && playing ? 150 : 400);
  };
  tick();
}
run(start);

