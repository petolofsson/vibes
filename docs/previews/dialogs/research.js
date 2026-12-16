const groups = ['All','Status','Inline','Picker','Decision','Full view','Removed from UI']
const treatments = {
  '01':[1,'Insert immediately after the current song. Show the result and Undo while valid.'],
  '02':[1,'Append immediately. Show the number added and Undo while valid.'],
  '03':[2,'Name songs outside the filter. Default to all marked songs and offer just the matches.'],
  '04':[3,'Choose a playlist and add one visible track directly.'],
  '05':[3,'Show the marked count inside the picker. Enter adds to the highlighted playlist.'],
  '06':[3,'Use the same picker and identify the session-only copy before adding.'],
  '07':[4,'Share the quit question. Esc restores the player and any interrupted draft.'],
  '08':[2,'Preview themes in place as the selection moves. Enter keeps the theme. Esc restores the old palette.'],
  '09':[5,'Keep the scrollable shortcuts reference in the content area.'],
  '10':[2,'Focus the shared search field in Browse or the header. Enter sends a provider query only after permission.'],
  '11':[2,'Filter the loaded list locally. Enter keeps the matches and releases typing focus.'],
  '12':[2,'Use the same field. Enter jumps to the match and restores all rows.'],
  '13':[6,'Hide local file import in the player and permission prompt. Keep the optional CLI flag and online lyrics.'],
  '14':[2,'Use the Comments editor with a private session label and Save privately.'],
  '15':[2,'Show the channel and song. Require selection of Post publicly.'],
  '16':[2,'Reuse the public editor with the parent excerpt and Reply publicly.'],
  '17':[5,'Keep the agreement and detailed disclosures readable in one dedicated view.'],
  '18':[1,'Update the sign-in view with browser progress, retry or a manual link.'],
  '19':[1,'Show validation in place. Return to the agreement if consent has expired.'],
  '20':[4,'Keep the signed-in Browse risk choice explicit. Preserve the public alternative.'],
  '21':[4,'Explain the requested catalog operation before sending data. Offer Back.'],
  '22':[4,'After a Revoke request, show the account and consequences. Enter confirms revocation. Esc cancels.'],
  '23':[4,'Use the player quit layout. Resume the account prompt on cancellation.'],
  '24':[5,'Use a read-only details view with the available playback action.'],
  '25':[1,'Keep controls, launch status and recovery together in the external player view.'],
  '26':[1,'Show progress or retry in the affected list and retain the last good rows.']
}
const get = id => document.getElementById(id)
function controls(id, labels, change) {
  const parent = get(id)
  labels.forEach((label,i) => {
    const button = document.createElement('button')
    button.textContent = label
    button.onclick = () => {
      for (const b of parent.children) b.setAttribute('aria-pressed', b === button)
      change(i)
    }
    parent.append(button)
  })
  parent.firstElementChild.click()
}
const commands = [
  {key:'Ctrl+A', title:'Add to playlist', rows:['Rainy days','Bus rides','Late nights'],
    done:(row,n) => 'Added '+n+' songs to '+row+' (session copy).'},
  {key:'Ctrl+N', title:'Add to queue', immediate:true,
    done:(_,n) => 'Added '+n+' songs to the end of the queue.'},
  {key:'Ctrl+Q', title:'Play next', immediate:true,
    done:(_,n) => 'Queued '+n+' songs after Window Seat.'},
  {key:'Shift+T', title:'Theme', rows:['Ember','Dusk','Paper'],
    context:'Choose a theme', reason:'The current theme starts selected. Choose another row to try a different selection. Esc keeps the original theme.',
    done:row => 'Kept '+row+' for this session.'},
  {key:'Ctrl+C', title:'Quit', rows:['Quit vibes'],
    context:'Quit vibes?', reason:'Enter confirms the highlighted action. Esc returns to the player. This example leaves your browser open.',
    done:() => 'Quit confirmed.'}
]
const panel = get('example')
const scope = get('scope')
let count = 3
let pickerOpen = false
scope.onclick = () => {
  count = count === 3 ? 2 : 3
  scope.textContent = (count === 3 ? 'All 3 marked' : 'Only 2 matching')+' ⇄'
  if (pickerOpen) {
    panel.querySelector('.detail').textContent = count+' songs'
    panel.querySelector('[data-selected]').focus({preventScroll:true})
  }
}
function button(text, action) {
  const b = document.createElement('button')
  b.textContent = text
  b.onclick = action
  return b
}
function openCommand(index) {
  const command = commands[index]
  const opener = get('cases').children[index]
  pickerOpen = index === 0
  panel.onkeydown = null
  get('route').textContent = command.context || '3 marked · 1 outside the filter'
  get('reason').textContent = command.reason || 'You marked Night Train, Midnight Sun and Signal Lights. Then you filtered for “night”. Signal Lights stopped matching, but it stayed marked. Scrolling never changes the count.'
  const heading = document.createElement('strong')
  heading.textContent = command.title + (index === 0 ? ' · session copy' : '')
  panel.replaceChildren(heading)
  const finish = message => {
    pickerOpen = false
    panel.textContent = message
    panel.onkeydown = null
    opener.setAttribute('aria-pressed', false)
    opener.focus({preventScroll:true})
  }
  if (command.immediate) {
    get('route').textContent = 'Queue updated · no popup'
    get('reason').textContent = 'The shortcut applies to the selection shown above. The footer reports the result. Undo is available while the previous queue can still be restored.'
    const undo = button('u Undo', () => finish('Queue restored.'))
    undo.id = 'undo'
    panel.replaceChildren(command.done(null,count),document.createElement('br'),undo)
    opener.focus({preventScroll:true})
    return
  }
  if (pickerOpen) {
    const detail = document.createElement('div')
    detail.className = 'detail'
    detail.textContent = count+' songs'
    panel.append(detail)
  }
  const cancel = () => finish('Cancelled. Nothing changed.')
  const rows = command.rows.map(label => button(label, () =>
    finish(command.done(label,count)+(index === 0 && count === 2 ? ' Signal Lights stays marked.' : ''))))
  function select(row) {
    for (const other of rows) other.toggleAttribute('data-selected', row === other)
  }
  for (const row of rows) row.onfocus = () => select(row)
  select(rows[0])
  const footer = document.createElement('div')
  footer.className = 'hint'
  footer.append('Enter '+(index === 0 ? 'Add' : 'Confirm'),button('Esc Cancel',cancel))
  rows.forEach(row => row.className = 'choice')
  panel.append(...rows,footer)
  panel.onkeydown = e => {
    const i = rows.indexOf(e.target)
    if (e.key === 'Escape') cancel()
    else if (i >= 0 && ['ArrowDown','ArrowUp'].includes(e.key)) {
      rows[(i+(e.key === 'ArrowDown' ? 1 : rows.length-1)) % rows.length].focus()
    } else if (pickerOpen && ['ArrowLeft','ArrowRight'].includes(e.key)) {
      scope.click()
    } else return
    e.preventDefault()
  }
  rows[0].focus({preventScroll:true})
}
get('try').addEventListener('keydown', e => {
  if (e.repeat && ['Enter',' '].includes(e.key)) e.preventDefault()
  if (e.altKey || e.metaKey || window.getSelection().toString()) return
  if (!e.ctrlKey && e.key === 'u' && get('undo')) {
    get('undo').click()
    return
  }
  const key = (e.ctrlKey ? 'Ctrl+' : '')+(e.shiftKey ? 'Shift+' : '')+e.key.toUpperCase()
  const i = commands.findIndex(c => c.key === key)
  if (i < 0) return
  e.preventDefault()
  if (!e.repeat) get('cases').children[i].click()
})
controls('cases',commands.map(c => c.title+' · '+c.key),openCommand)
controls('groups',groups,i => {
  get('flows').replaceChildren()
  for (const f of flows) {
    const [group,description] = treatments[f.num]
    if (i && i !== group) continue
    const a = document.createElement('a')
    a.href = 'index.html#'+f.num
    const name = f.num === '03' ? 'Outside the filter' : f.name
    a.innerHTML = '<strong>'+f.num+' · '+name+'</strong><span class="label">'+groups[group]+'</span><span>'+description+'</span>'
    get('flows').append(a)
  }
})
