// Offline interaction study. Each pane has its own cursor. Only Tracks keeps a query.
const samples = {
  Tracks: [['Sleepers','North Ferry'],['East Platform','Juniper'],['Night Train','Southbank'],['Window Seat','North Ferry'],['Signal Lights','Luna'],['Midnight Sun','Juniper']],
  Queue: [['Window Seat','Playing'],['Night Train','03:20'],['Signal Lights','02:55'],['Midnight Sun','04:05'],['Night Train','03:20']],
  Lyrics: [['City lights go by','00:14'],['On the last train home','00:20'],['Through the night','00:27'],['I can see the river','00:36'],['In the midnight glow','00:45']],
  Comments: [['Love the piano at the end','@reader'],['Perfect for a night ride','@alex'],['Saw this live last night','@jules']],
  Related: [['Northern Night','Luna'],['The Current','Juniper'],['Night Train','Southbank'],['Field Recording','Test Signal']],
  Browse: [['Home','Browse'],['Explore','Browse'],['Charts','Browse'],['Top Picks','Mixes'],['Radio','Mixes'],['Discovery','Mixes']]
}
const el = id => document.getElementById(id)
const query = el('query')
const cursor = Object.fromEntries(Object.keys(samples).map(key => [key,0]))
let pane = 'Tracks', applied = '', editing = true, selection = 0, visible = []
function isList() { return pane === 'Tracks' }

function render(restoreCursor = false) {
  const term = editing ? query.value : isList() ? applied : ''
  visible = samples[pane].map(([title,meta],id) => ({title,meta,id})).filter(row =>
    (isList() ? row.title+' '+row.meta : row.title).toLowerCase().includes(term.trim().toLowerCase()))
  if (restoreCursor) selection = Math.max(0,visible.findIndex(r=>r.id===cursor[pane]))
  el('heading').textContent = '› ' + pane.toUpperCase()
  el('matches').textContent = visible.length+' / '+samples[pane].length
  query.hidden = !editing
  query.placeholder = 'Filter '+pane
  query.setAttribute('aria-label',query.placeholder)
  el('open').hidden = editing
  el('open').textContent = isList() && applied ? applied+'  ·  Edit filter' : 'Filter '+pane
  el('rows').replaceChildren()
  visible.forEach(({title,meta,id},index) => {
    const row = document.createElement('button')
    row.className = 'row'
    if (index === selection) row.setAttribute('aria-current','true')
    row.innerHTML = '<i>'+String(id+1).padStart(2,'0')+'</i><strong>'+title+'</strong><span>'+meta+'</span>'
    row.onclick = () => {selection = index; commit()}
    el('rows').append(row)
  })
  if (!visible.length) el('rows').textContent = 'No matches'
  const action = isList() ? 'Apply filter' : 'Jump to match'
  el('hints').innerHTML = editing ?
    '<span><b>↑ ↓</b> Move</span>'+(visible.length ? '<span><b>Enter</b> '+action+'</span>' : '')+'<span><b>Esc</b> Cancel</span>' :
    '<span><b>/</b> Filter</span>'
  if (term && !editing) {
    const clear = document.createElement('button')
    clear.textContent = '× Clear filter'
    clear.onclick = () => {applied = ''; finish('Filter cleared. All tracks are visible.')}
    el('hints').append(clear)
  }
}
function begin(name) {
  pane = name
  editing = true
  query.value = isList() ? applied : ''
  for (const b of el('contexts').children) b.setAttribute('aria-pressed',b.textContent === pane)
  el('feedback').textContent = isList() ?
    'Enter keeps the matching tracks visible until you clear the filter.' :
    'Enter moves to the selected '+(pane === 'Lyrics' ? 'line' : 'row')+' and restores the full pane. Playback stays where it is.'
  render(true)
  query.focus({preventScroll:true})
  query.select()
}
function finish(message) {
  editing = false
  render(true)
  el('feedback').textContent = message
  el('open').focus({preventScroll:true})
}
function commit() {
  const row = visible[selection]
  if (!row) return
  cursor[pane] = row.id
  if (editing && isList()) applied = query.value.trim()
  finish(isList() && applied ? 'Tracks now shows '+visible.length+' matches. Press / to edit the filter.' :
    'Selected “'+row.title+'”. All rows are visible.')
}
for (const name of Object.keys(samples)) {
  const b = document.createElement('button')
  b.textContent = name
  b.onclick = () => begin(name)
  el('contexts').append(b)
}
el('open').onclick = () => begin(pane)
query.oninput = () => {selection = 0; render()}
document.addEventListener('keydown', e => {
  if (e.isComposing || e.ctrlKey || e.metaKey || e.altKey) return
  if (e.key === '/' && e.target !== query) {
    e.preventDefault()
    begin(pane)
    return
  }
  if (e.target !== query) return
  if (e.key === 'Escape') finish('Canceled. The previous selection and filter are unchanged.')
  if (e.key === 'Enter') commit()
  if (['ArrowDown','ArrowUp'].includes(e.key)) {
    e.preventDefault()
    selection = Math.max(0, Math.min(visible.length-1, selection+(e.key==='ArrowDown'?1:-1)))
    render()
  }
})
begin('Tracks')
