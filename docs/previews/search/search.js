const $ = selector => document.querySelector(selector);
const input = $('input');
const designs = {
  A: ['Grouped tabs', 'Scan a top match and short sections. Counts show loaded matches. Open a heading to see the full category.'],
  B: ['Category rail', 'Start on Albums. Switch categories on the left while keeping your place in each list.'],
  C: ['Ranked list', 'Scan all types together. Open the type menu to narrow the list, or move down to inspect a match.']
};
const escapeHTML = text => text.replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;');
const time = seconds => Math.floor(seconds/60) + ':' + String(seconds%60).padStart(2,'0');
const typeName = item => item.type.slice(0,-1);
const info = item => {
  if (item.type === 'Artists') return item.items.length+' albums';
  if (item.year) return item.by+' · '+item.year;
  if (item.type === 'Playlists') return item.by+' · '+item.items.length+' songs';
  return item.by;
};
let query, groups, active;

class Study {
  constructor(id) {
    this.id = id;
    const [label, caption] = designs[id];
    this.el = document.createElement('article');
    this.el.innerHTML = `
      <h2><b>${id}</b><a href="#${id}">${label}<small></small></a></h2>
      <section class="terminal" tabindex="0" aria-label="${label} search">
        <div class="head"><b>vibes</b><span class="cut">‹ Search</span><strong>YOUTUBE</strong><button data-action="search">Edit query</button></div>
        <div class="frame"></div>
        <div class="player"></div>
        <div class="keys"><span><b>↑↓</b> move</span><span class="key-type"><b>←→</b> type</span><span><b>↵</b> open</span><span><b>Esc</b> back</span></div>
      </section><p>${caption}</p>`;
    $('main').append(this.el);
    this.screen = this.el.querySelector('.terminal');
    this.frame = this.el.querySelector('.frame');
    this.player = this.el.querySelector('.player');
    this.screen.addEventListener('focusin', () => { active = this; });
    this.screen.onclick = e => {
      active = this;
      const button = e.target.closest('button');
      this.screen.focus({preventScroll:true});
      if (!button) {
        if (this.menu) this.back();
        return;
      }
      const {action, row, type} = button.dataset;
      if (this.menu && !button.closest('.menu') && action !== 'menu') this.back();
      else if (row !== undefined) this.open(Number(row));
      else if (type) this.filter(type);
      else if (action === 'search') { input.focus(); input.select(); }
      else if (action === 'back') this.back();
      else if (action === 'menu') this.toggleMenu();
      else if (action === 'prev') this.skip(-1);
      else if (action === 'next') this.skip(1);
      else if (action === 'play') this.pause();
    };
    this.resetPlayer();
  }

  resetPlayer() {
    this.queue = catalog.filter(i => i.type === 'Songs');
    this.song = this.queue[4];
    this.elapsed = 78;
    this.playing = false;
    this.drawPlayer();
  }

  reset() {
    this.stack = [];
    this.positions = {};
    this.menu = false;
    this.type = this.id === 'B' && groups.Albums.length ? 'Albums' : 'All';
    this.show();
  }

  get types() {
    return categories.filter(t => groups[t].length || t === 'All');
  }

  get list() {
    return this.frame.querySelector('.scroll');
  }

  position() {
    return {selected:this.selected, offset:this.list.scrollTop};
  }

  filter(type) {
    this.menu = false;
    this.positions[this.type] = this.position();
    this.type = type;
    this.show(this.positions[type]);
  }

  toggleMenu() {
    this.menu = !this.menu;
    this.menuIndex = this.types.indexOf(this.type);
    this.show(this.position());
  }

  back() {
    if (this.menu) return this.toggleMenu();
    if (this.stack.length) this.show(this.stack.pop());
    else if (this.type !== 'All') this.filter('All');
  }

  open(index) {
    this.select(index);
    const item = this.rows[index];
    if (!item) return;
    if (item.items) {
      this.menu = false;
      this.stack.push({...this.position(), item});
      this.show();
    } else {
      this.queue = this.rows.filter(row => row.type === 'Songs');
      this.play(item);
    }
  }

  row(item, style='') {
    const index = this.rows.push(item)-1;
    const ranked = style === 'ranked';
    const tall = style === 'tall';
    const end = item.time || (tall ? '›' : item.year || '›');
    const subtitle = this.type === 'All' && !this.stack.length && tall
      ? typeName(item)+(item.type === 'Artists' ? '' : ' · '+info(item)) : info(item);
    return `<button class="line ${tall?'lead':''}" data-row="${index}" title="${item.name} · ${info(item)}">
      ${ranked ? `<span class="order">${String(index+1).padStart(2,'0')}</span><span class="type ${item.type}">${typeName(item)}</span>` : ''}
      <span class="name cut">${item.name}${tall ? `<span class="sub cut">${subtitle}</span>` : ''}</span>
      ${!ranked && !tall && !this.stack.length && item.type !== 'Artists' ? `<span class="meta cut">${item.by}</span>` : ''}
      <span class="end">${end}</span></button>`;
  }

  sectioned() {
    const top = groups.All[0];
    let html = '<div class="section">TOP RESULT</div>'+this.row(top,'tall');
    for (const type of this.types.slice(1)) {
      const items = groups[type].filter(i => i !== top);
      if (!items.length) continue;
      html += `<button class="section" data-type="${type}">${type.toUpperCase()}<span>${groups[type].length} ›</span></button>`;
      html += items.slice(0,type === 'Songs'?3:2).map(i => this.row(i)).join('');
    }
    return html;
  }

  show({selected=0,offset=0}={}) {
    const folder = this.stack.at(-1)?.item;
    const items = folder ? folder.items : groups[this.type];
    const choices = this.types.map(t => `<button data-type="${t}" aria-pressed="${t===this.type}">${t}${this.id==='B' ? '<small>'+groups[t].length+'</small>' : this.id==='A' && t!=='All' ? '<span class="count"> '+groups[t].length+'</span>' : ''}</button>`).join('');
    const list = html => `<div class="scroll">${html}</div>`;
    const rows = style => items.map(i => this.row(i,style)).join('');
    const title = folder ? typeName(folder).toUpperCase() : 'SEARCH';
    let body;
    this.rows = [];
    if (!items.length) {
      body = '<div class="scroll empty">No sample matches.<br>Try Oasis, Wonderwall or Discovery.</div>';
    } else if (folder) {
      body = `<div class="bar"><button data-action="back">‹ Back</button><span class="cut">${info(folder)}</span></div>`+list(rows('tall'));
    } else if (this.id === 'A') {
      body = `<div class="tabs">${choices}</div>`+list(this.type==='All' ? this.sectioned() : rows('tall'));
    } else if (this.id === 'B') {
      body = `<div class="split"><div class="rail"><b>TYPE</b>${choices}</div>${list(rows('tall'))}</div>`;
    } else {
      body = `<div class="bar"><button data-action="menu" aria-expanded="${this.menu}">${this.type==='All'?'All types':this.type} ▾</button><span>By relevance</span></div>
        ${list(rows('ranked'))}<div class="detail"></div>`;
      if (this.menu) body += '<div class="menu">'+this.types.map((t,i) =>
        `<button data-type="${t}" class="line ${i===this.menuIndex?'pick':''}">${t}<span class="end">${groups[t].length}</span></button>`
      ).join('')+'</div>';
    }
    this.frame.innerHTML = `<div class="title"><button data-action="${folder?'back':'search'}">${folder?'‹':'›'} ${title}</button><b class="cut">${folder?.name || escapeHTML(query)}</b><span>${items.length}</span></div>${body}`;
    this.select(selected,false);
    this.list.scrollTop = offset;
  }

  select(index,reveal=true) {
    this.selected = Math.max(0,Math.min(index,this.rows.length-1));
    this.list.querySelector('.pick')?.classList.remove('pick');
    const row = this.list.querySelector(`[data-row="${this.selected}"]`);
    const item = this.rows[this.selected];
    if (!item) return;
    row.classList.add('pick');
    if (reveal) {
      const box = row.getBoundingClientRect(), viewport = this.list.getBoundingClientRect();
      if (box.top < viewport.top) this.list.scrollTop += box.top-viewport.top;
      if (box.bottom > viewport.bottom) this.list.scrollTop += box.bottom-viewport.bottom;
    }
    const detail = this.frame.querySelector('.detail');
    if (detail) detail.innerHTML = `<span class="cut gold">${item.name}</span><span class="cut sub">${info(item)}${item.album ? ' · '+item.album : ''}</span>`;
    this.markTrack();
  }

  markTrack() {
    this.list.querySelectorAll('[data-row] .end').forEach((end,i) => {
      const item = this.rows[i];
      if (!item.time) return;
      end.classList.toggle('gold',item===this.song);
      end.textContent = item===this.song ? (this.playing?'▶ ':'Ⅱ ')+item.time : item.time;
    });
  }

  play(song) {
    this.song = song;
    this.elapsed = 0;
    this.playing = true;
    this.drawPlayer();
    this.markTrack();
  }

  skip(step) {
    const index = this.queue.indexOf(this.song);
    this.play(this.queue[(index+step+this.queue.length)%this.queue.length]);
  }

  pause() {
    this.playing = !this.playing;
    this.drawPlayer();
    this.markTrack();
  }

  drawPlayer() {
    const [m,s] = this.song.time.split(':').map(Number);
    const total = m*60+s;
    if (this.elapsed >= total) return this.skip(1);
    if (!this.player.children.length) this.player.innerHTML = `<div class="timeline"><span></span><div class="track"><div></div></div><span></span></div>
      <div class="controls"><button data-action="prev" aria-label="Previous track">‹</button>
      <button data-action="play"></button>
      <button data-action="next" aria-label="Next track">›</button>
      <span class="now cut"></span><span class="volume"><span>▮▮▮▮<i>▮</i> </span>80%</span></div>`;
    this.player.querySelector('.timeline span').textContent = time(this.elapsed);
    this.player.querySelector('.track div').style.width = (100*this.elapsed/total)+'%';
    this.player.querySelector('.timeline span:last-child').textContent = '−'+time(total-this.elapsed);
    const play = this.player.querySelector('[data-action="play"]');
    play.className = this.playing?'rose':'volume';
    play.setAttribute('aria-label', this.playing?'Pause':'Play');
    play.textContent = this.playing?'Ⅱ':'▶';
    this.player.querySelector('.now').textContent = this.song.name;
  }

  key(key) {
    const step = ['ArrowUp','ArrowLeft','w','a'].includes(key) ? -1 : 1;
    if (key === 'Escape') this.back();
    else if (key === ' ') this.pause();
    else if (this.menu) {
      if (key === 'Enter') this.filter(this.types[this.menuIndex]);
      else {
        this.menuIndex = (this.menuIndex+step+this.types.length)%this.types.length;
        this.show(this.position());
      }
    } else if (key === 'Enter') this.open(this.selected);
    else if (['w','s','ArrowDown','ArrowUp'].includes(key)) this.select(this.selected+step);
    else if (this.stack.length) { if (step < 0) this.back(); }
    else this.filter(this.types[(this.types.indexOf(this.type)+step+this.types.length)%this.types.length]);
  }
}

const studies = Object.keys(designs).map(id => new Study(id));
function submit(text) {
  input.value = query = text.trim() || 'Oasis';
  groups = search(query);
  document.querySelectorAll('.examples button').forEach(b => b.setAttribute('aria-pressed', b.textContent.toLowerCase()===query.toLowerCase()));
  studies.forEach(s => s.reset());
}
function layout() {
  const solo = studies.find(s => '#'+s.id === location.hash);
  active = solo || studies[0];
  document.body.classList.toggle('solo',!!solo);
  document.querySelector('label').hidden = !solo;
  $('main').style.setProperty('--width',$('select').value+'ch');
  document.querySelectorAll('nav a').forEach(a => a.toggleAttribute('aria-current',a.hash===(solo?location.hash:'#compare')));
  for (const study of studies) {
    study.el.hidden = !!solo && solo!==study;
    const link = study.el.querySelector('h2 a');
    if (!study.el.hidden) study.select(study.selected);
    link.href = solo?'#compare':'#'+study.id;
    link.querySelector('small').textContent = solo?'Compare ↙':'Expand ↗';
  }
}
$('select').onchange = layout;
window.onhashchange = layout;
$('form').onsubmit = e => { e.preventDefault(); submit(input.value); active.screen.focus(); };
$('.examples').onclick = e => { if (e.target.matches('button')) submit(e.target.textContent); };
$('#reset').onclick = () => {
  studies.forEach(s => s.resetPlayer());
  $('select').value = '64';
  submit('Oasis');
  layout();
};
document.addEventListener('keydown', e => {
  active = studies.find(s => !s.el.hidden && s.screen.contains(e.target)) || active;
  if (e.ctrlKey && e.code==='Space') { e.preventDefault(); input.focus(); input.select(); return; }
  if (e.target === input && e.key==='Escape') { input.value=query; active.screen.focus(); return; }
  if (e.target.matches('input,select') || e.metaKey || e.ctrlKey || e.altKey) return;
  if (['Enter',' '].includes(e.key) && e.target.matches('button,a')) return;
  if (['w','a','s','d','ArrowUp','ArrowDown','ArrowLeft','ArrowRight','Escape','Enter',' '].includes(e.key)) {
    e.preventDefault();
    active.screen.focus({preventScroll:true});
    active.key(e.key);
  }
});
setInterval(() => {
  for (const s of studies) if (s.playing) { s.elapsed++; s.drawPlayer(); }
},1000);
submit('Oasis');
layout();
