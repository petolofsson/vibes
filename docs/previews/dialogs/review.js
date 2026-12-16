const review = document.querySelector('#review')
const size = document.querySelector('#size')
const walk = document.querySelector('#walk')
const pair = document.querySelector('#pair')
const panels = [{flow:flows[0], index:0}, {flow:flows[6], index:0}]
const states = flow => flow.steps.concat(flow.variants)
let filter = -1
let full = false
let overviewY = 0
let mode = 'all'

// Each cell in the Ratatui buffer occupies a fixed position, including spaces
// that continue a wide glyph. Keep the text available to screen readers.
function draw(canvas) {
  const id = canvas.dataset.frame
  const [crop, rows] = captures.frames[id + '-' + size.value]
  const [x,y,w,h] = id === 'tiny' ? [0,0,19,9] :
    full && mode !== 'all' ? [0,0,Number(size.value),rows.length] : crop
  const ctx = canvas.getContext('2d')
  canvas.width = w * 18
  canvas.height = h * 36
  canvas.style.width = w * 11 + 'px'
  ctx.textAlign = 'center'
  ctx.textBaseline = 'middle'
  const lines = []
  for (let r = 0; r < h; r++) {
    let c = -x
    let line = ''
    for (const [style,text] of captures.rows[rows[r+y]]) {
      const [fg,bg,bold] = captures.styles[style]
      const chars = Array.from(text)
      ctx.fillStyle = bg || '#231717'
      ctx.fillRect(c*18,r*36,chars.length*18,36)
      ctx.fillStyle = fg || '#d8c9be'
      ctx.font = (bold ? 'bold ' : '') + '30px Vibes, monospace'
      for (const ch of chars) {
        if (c >= 0 && c < w) {
          line += ch
          if (ch === '─') ctx.fillRect(c*18,r*36+17,18,2)
          else if (ch === '│') ctx.fillRect(c*18+8,r*36,2,36)
          else if (ch !== ' ') ctx.fillText(ch,c*18+9,r*36+19)
        }
        c++
      }
    }
    lines.push(line.trimEnd())
  }
  canvas.setAttribute('aria-label',lines.join('\n'))
}

const stage = id => `<div class="stage"><canvas role="img" data-frame="${id}"></canvas></div>`
const button = (key, value, active, text) =>
  `<button data-${key}="${value}" aria-pressed="${active}">${text}</button>`

function card(f) {
  return `<a class="card" href="#${f.num}">
    <div class="cardhead"><span class="num">${f.num}</span><strong>${f.name}</strong><kbd>${f.key}</kbd></div>
    ${stage(f.cover)}
    <div class="caption"><span>${f.path}</span><b aria-hidden="true">→</b></div>
  </a>`
}

function overview() {
  const count = new Set(flows.flatMap(states).map(s => s[0])).size
  return `<div class="title"><h1>Popups &amp; confirmations</h1>
    <span class="count">${flows.length} flows · ${count} screens</span></div>
    <p class="sub">Open a flow to see what happens on Enter, Esc or a click. Compare any two screens side by side. <a class="label" href="simplify.html">Try fewer popups →</a></p>
    <div class="filters">${['All',...sections].map((s,i) =>
      button('filter', i-1, i-1 === filter, s)).join('')}</div>
    ${sections.map((s,i) => {
      if (filter !== -1 && filter !== i) return ''
      const group = flows.filter(f => f.section === i)
      return `<section><div class="group"><h2>${s}</h2><span>${group.length}</span></div>
        <div class="grid">${group.map(card).join('')}</div></section>`
    }).join('')}`
}

function panel({flow:f,index}, side) {
  const [id,label,description] = states(f)[index]
  const [,rows] = captures.frames[id + '-' + size.value]
  const first = captures.rows[rows[0]].map(run => run[1]).join('').trim()
  const hint = first.startsWith('Resize') ? 'This prompt needs a larger terminal. The steps below describe the expanded view.' :
    first.includes('DRAFT') ? 'This draft is paused. Widen to at least 30 columns to resume editing or submit.' : ''
  const options = sections.map((section,i) => `<optgroup label="${section}">${flows
    .filter(x => x.section === i)
    .map(x => `<option value="${x.num}" ${x === f ? 'selected' : ''}>${x.num} · ${x.name}</option>`).join('')}</optgroup>`).join('')
  const steps = (list, offset) => list.map((s,i) => button('step', i+offset, i+offset === index, s[1])).join('')
  return `<article data-side="${side}">
    <div class="chooser"><select aria-label="Flow ${side+1}">${options}</select><kbd>${f.key}</kbd></div>
    <div class="steps"><span class="label">Flow</span>${steps(f.steps,0)}</div>
    ${stage(id)}
    <div class="explain" aria-live="polite">
      <span class="label">${index < f.steps.length ? 'Step '+(index+1)+' of '+f.steps.length : 'Other state'} · ${label}</span>
      ${hint ? '<p class="warning">'+hint+'</p>' : ''}
      <p>${description}</p>
    </div>
    ${f.variants.length ? `<div class="steps"><span class="label">Other states</span>${steps(f.variants,f.steps.length)}</div>` : ''}
    <div class="note">${f.note}</div>
  </article>`
}

function details() {
  const dual = mode === 'compare'
  const i = flows.indexOf(panels[0].flow)
  const link = (f, label) => f ? `<a href="#${f.num}">${label} · ${f.name}</a>` : '<span></span>'
  return `<div class="title"><h1>${dual ? 'Compare screens' : sections[panels[0].flow.section]}</h1>
    <div class="tools">${button('full',0,!full,'Focus')}${button('full',1,full,'Full terminal')}</div></div>
    <p class="sub">${dual ? 'Choose a flow and a step on each side.' : 'Choose a step or use ← and → to move through the flow.'} Esc returns to the overview. All actions are simulated.</p>
    <div class="panel ${dual ? 'dual' : ''}">${panels.slice(0,dual ? 2 : 1).map(panel).join('')}</div>
    ${dual ? '' : `<div class="bottom">${link(flows[i-1],'← Previous')}<a href="#all">All flows</a>${link(flows[i+1],'Next →')}</div>`}`
}

function render() {
  const focused = document.activeElement
  const focusKey = focused.closest('article')?.dataset.side
  const nav = document.querySelectorAll('nav a')
  nav.forEach(a => a.removeAttribute('aria-current'))
  nav[mode === 'all' ? 0 : mode === 'compare' ? 2 : 1].setAttribute('aria-current','page')
  const code = p => p.flow.num + (p.index ? '.'+p.index : '')
  walk.href = '#' + code(panels[0])
  pair.href = '#compare/' + panels.map(code).join('/')
  review.innerHTML = mode === 'all' ? overview() : details()
  if (+size.value < 80) {
    review.querySelector('.sub').insertAdjacentHTML('afterend',
      '<p class="warning">Some prompts require more space. Choose 80 × 24 for the full sign-in flow.</p>')
  }
  review.querySelectorAll('canvas').forEach(draw)
  if (focusKey !== undefined) {
    const target = focused.matches('select') ? 'select' : '[data-step][aria-pressed=true]'
    review.querySelector(`article[data-side="${focusKey}"] ${target}`)?.focus({preventScroll:true})
  } else if (focused.matches('[data-full],[data-filter]')) {
    review.querySelector('button[aria-pressed=true]')?.focus({preventScroll:true})
  }
}

function route() {
  const parts = location.hash.slice(1).split('/')
  mode = parts[0] === 'compare' ? 'compare' : flows.some(f=>f.num === parts[0].split('.')[0]) ? 'walk' : 'all'
  if (mode === 'compare') parts.shift()
  if (mode !== 'all') panels.forEach((p,i) => {
    const [num,index] = (parts[i] || '').split('.')
    const f = flows.find(x => x.num === num)
    if (f) {
      p.flow = f
      p.index = states(f)[Number(index)] ? Number(index) : 0
    }
  })
  render()
  window.scrollTo(0,mode === 'all' ? overviewY : 0)
}

function choose(side, flow, index) {
  panels[side] = {flow,index}
  render()
  history.replaceState(null,'',mode === 'compare' ? pair.hash : walk.hash)
}

review.addEventListener('click', e => {
  if (mode === 'all') overviewY = window.scrollY
  const b = e.target.closest('button')
  if (!b) return
  if (b.hasAttribute('data-step')) {
    const side = +b.closest('article').dataset.side
    choose(side,panels[side].flow,+b.dataset.step)
    return
  }
  if (b.hasAttribute('data-filter')) filter = +b.dataset.filter
  if (b.hasAttribute('data-full')) full = b.dataset.full === '1'
  render()
})
review.addEventListener('change', e => {
  const side = +e.target.closest('article').dataset.side
  choose(side,flows.find(f => f.num === e.target.value),0)
})
document.addEventListener('keydown', e => {
  if (e.altKey || e.ctrlKey || e.metaKey) return
  if (e.key === 'Escape') location.hash = 'all'
  if (e.target.matches('select') || mode !== 'walk' || !['ArrowLeft','ArrowRight'].includes(e.key)) return
  e.preventDefault()
  const {flow,index} = panels[0]
  const next = index + (e.key === 'ArrowLeft' ? -1 : 1)
  if (states(flow)[next]) choose(0,flow,next)
})
size.addEventListener('change', render)
window.addEventListener('hashchange', route)
Promise.all([document.fonts.load('30px Vibes'),document.fonts.load('bold 30px Vibes')]).finally(route)
