// Steps show one typical path. Variants are alternate prompts or outcomes.
const sections = ['Queue & playlists','Player & search','Comments','Sign-in & access','Playback & loading']
const flows = []
function flow(section, name, key, path, note, steps, variants = [], cover = steps[0][0]) {
  const num = String(flows.length + 1).padStart(2, '0')
  flows.push({section,name,key,path,note,steps,variants,cover,num})
}

flow(0,'Play next','Ctrl+Q','Review → Confirm → Next in queue',
  'From a song list, Cancel starts selected. In Queue, the same shortcut moves the highlighted entry immediately.',[
  ['next','Review','Enter on Cancel or Esc closes without changing the queue.'],
  ['next-yes','↓ Confirm','Enter inserts Signal Lights after the current song. Clicking the confirmation row also commits.'],
  ['next-done','Enter · z','Opening Queue shows Signal Lights in position 2, directly after Window Seat.']
],[
  ['stale','Song changed','If the current entry changes during review, the player rejects the edit. Start again from the list.']
])
flow(0,'Add to queue','Ctrl+N','Review → Confirm → End of queue',
  'From a song list, Cancel starts selected. In Related, Ctrl+N adds immediately or jumps to an existing queue entry.',[
  ['append','Review','Enter on Cancel or Esc leaves the queue alone.'],
  ['append-yes','↓ Confirm','Enter or a click on Confirm adds the selection at the end.'],
  ['append-done','Enter · z','Queue shows Signal Lights last. Use u to undo a safe edit.']
])
flow(0,'Hidden selections','Ctrl+N','All tracks or visible only',
  'The filter hides one of two marked tracks. The same choice appears in Play Next and multi-song playlist reviews.',[
  ['hidden','Review','Cancel starts selected. The header includes the hidden count.'],
  ['all','↓ All','Enter would include both tracks, even the one outside the filter.'],
  ['visible','↓ Visible only','A second Down selects just the visible track. Esc still cancels.'],
  ['added','Enter','Only Signal Lights was added. The hidden song stays marked.']
],[], 'visible')
flow(0,'One song to playlist','Ctrl+A','Pick a destination → Add immediately',
  'A single visible song skips the second confirmation. Clicking a destination works like pressing Enter. Esc leaves the picker.',[
  ['one','Pick','Enter accepts the highlighted destination immediately.'],
  ['one-other','↓ Choose','Select Rainy days to see an addition. Bus rides already contains this song.'],
  ['one-done','Enter','The footer reports the addition. Demo changes disappear on exit.']
],[
  ['duplicate','Already added','Choosing Bus rides leaves its existing entry in place and shows a notice.']
])
flow(0,'Multiple songs to playlist','Ctrl+A','Pick → Review → Confirm',
  'Mark a range with Shift+V at each end. Esc or × dismisses the whole flow, including from the review screen.',[
  ['picker','Pick','Choose a playlist with the arrows or filter the list with /.'],
  ['picker-filter','/ Filter','Type rain. Enter or a click on Rainy days opens the review.'],
  ['add','Enter','Review the destination and tracks. Enter on the initial Cancel row discards the operation.'],
  ['add-yes','↓ Confirm','Enter or a click on Confirm adds both songs. A footer notice reports the result.']
],[
  ['picker-empty','No matches','Enter stays here until a destination matches. Edit the filter or use Esc.'],
  ['partial','Hidden tracks','A third row offers to add just the visible selection.']
], 'add')
flow(0,'Signed-in playlist copy','Ctrl+A','Pick → Review → Session copy',
  'Only the session copy changes. A single visible song skips review here too. The destination may load first.',[
  ['copy','Pick','The picker states that the copy clears on exit. Press Esc to cancel.'],
  ['copy-filter','/ Filter','Type late and press Enter to choose the matching playlist.'],
  ['copy-check','Enter','Move down from Cancel and press Enter to copy the two tracks. The footer reports the count.']
],[], 'copy-check')

flow(1,'Quit player','Ctrl+C','Enter quits · Esc resumes',
  'Enter confirms immediately. Esc or × restores the previous screen, including an open editor and its draft.',[
  ['quit','Quit?','The in-player dialog keeps the rest of the player visible. The labels shorten on narrow terminals.'],
  ['filter','Esc','Here Ctrl+C interrupted a filter. Esc returns to the unfinished query.']
],[
  ['tiny','Below minimum','At 19×9 the player uses a one-line quit question. This sample always shows 19×9.'],
  ['leave','During sign-in','The account prompt uses a separate keyboard-only screen with its actions at the bottom.']
])
flow(1,'Theme picker','Shift+T','Preview → Keep or revert',
  'Navigation changes the whole palette before committing. Esc or × reverts to the previous theme.',[
  ['themes','Open','The active theme starts selected.'],
  ['preview','↓ Preview','Enter keeps the highlighted theme for the running player. Clicking a theme also commits.']
])
flow(1,'Help','?','Scroll → Close',
  'Help replaces the content area. A row is a shortcut reference. Selecting it never runs the command.',[
  ['help','Shortcuts','Scroll with Up and Down. Enter, ?, Esc or × closes Help.']
],[
  ['signed-help','Signed in','The available commands depend on the session. This example uses in-app playback.']
])
flow(1,'Music search','Ctrl+Space','Type → Enter → Grouped results',
  'Search in the header and Ctrl+Space use a popup. Browse has an inline field. Esc or × discards the draft.',[
  ['search','Query','Enter submits a nonempty query. If catalog access needs permission, its prompt appears first.']
],[
  ['sidebar','Inside Browse','The same query appears in the sidebar. Narrowing the player can move it to a popup.'],
  ['catalog','Permission','Enter accepts if authorized. Esc returns without sending the query.']
])
flow(1,'List filter','/','Type → Enter → Filtered list',
  'The filter stays local. Enter applies it, clearing the text and pressing Enter resets it, and Esc leaves the old filter intact.',[
  ['filter','Type','Type signal in the loaded track list.'],
  ['filtered','Enter','The list now shows just Signal Lights.']
],[
  ['channels','Playlist','The heading mentions titles and channels on a signed-in playlist.'],
  ['artists','Catalog','The heading mentions titles and artists on a catalog page.']
])
flow(1,'Pane filter','/','Find → Select a match → Jump',
  'In Browse or Info, a filter moves the cursor to a match. Esc dismisses it without jumping.',[
  ['pane','Matches','Move with Up or Down and press Enter, or click a match. Here the focused pane is Queue.']
],[
  ['pane-empty','No matches','Enter keeps the editor open while the result list is empty.']
])
flow(1,'Local lyrics','Lyrics','Enter a path → Load lyrics',
  'The file stays local. A changed song rejects the old request. If the file cannot be read, the player shows a notice.',[
  ['file','File path','Enter submits the .lrc or .txt path. Esc cancels. An empty path closes without loading.']
],[
  ['lyrics','Online option','When offered, Shift+L in this permission prompt opens the local path editor without granting catalog access.']
])

flow(2,'Private note','+ Comment','Type → Enter → Session only',
  'In the demo and read-only sessions, the editor saves a private note. Esc discards it. Closing vibes clears it.',[
  ['note','Write','Enter saves a nonempty note immediately. An empty note closes without saving.'],
  ['saved','Enter','The note appears in Comments and the footer confirms its scope.']
])
flow(2,'Public comment','+ Comment','Check channel → Write → Submit',
  'In the real player, clicking Submit publishes immediately. With the keyboard, Down selects Submit and Enter posts. Esc cancels before submission.',[
  ['channel','Check','The player checks the channel when needed. Esc cancels the check.'],
  ['empty','Draft','The editor identifies the channel. Submit is disabled until there is text.'],
  ['comment','Type','Enter while editing does not post. The counter shows the 500-character limit.'],
  ['submit','↓ Submit','Enter publishes now. Up returns to editing. There is no additional confirmation.'],
  ['sending','Enter','The request is sent once. A notice reports success, denial or uncertainty. Check YouTube before retrying.']
],[], 'submit')
flow(2,'Public reply','Reply','Review parent → Write → Submit',
  'The inline editor names the parent and channel. Esc discards the reply. A changed song prevents submission.',[
  ['reply','Reply','A reply uses the same channel check as a comment. The parent excerpt appears when space permits.'],
  ['reply-send','↓ Submit','Press Enter here or click Submit to publish the reply immediately. Up resumes editing.'],
  ['sending','Enter','The posting screen is shared with public comments. No second confirmation follows.']
])

flow(3,'Sign-in agreement','vibes login','Review access → Agree or decline',
  'The primary action is Agree & sign in. Tab changes focus, Enter activates the focused control, and Esc declines. This example includes private playback, public comments and remembered access.',[
  ['consent','Agreement','Press ? or select a permission to read details before deciding.'],
  ['privacy','? Library','Up and Down cycle through three sections. Esc or ? returns to the agreement.'],
  ['audio','↓ Playback','The playback details depend on the launch options.'],
  ['posting','↓ Comments','Return with Esc. Accepting the summary starts the browser handoff.']
],[
  ['basic','Read-only','This example uses browser playback, private notes and no remembered sign-in.'],
  ['external-info','Browser playback','Permission details for external playback.'],
  ['private-info','Private notes','The read-only permission page describes session notes.'],
  ['expired','Expired','Expired or revoked access returns to the agreement.']
])
flow(3,'Browser handoff','Agree & sign in','Open browser → Connect → Playlists',
  'These stages advance automatically. The browser handles the Google decision. All sample links here are inert.',[
  ['launch','Launch','The desktop is asked to open the browser.'],
  ['browser','Browser','Continue in the browser. The one-time link disappears after redirection.'],
  ['connect','Connect','vibes completes sign-in.'],
  ['opening','Open','The player checks the channel and opens playlists when applicable.']
],[
  ['manual','Manual link','A one-time link appears if the browser does not open or the handoff takes time.'],
  ['denied','Denied','Enter on Retry starts a new attempt. Exit or Esc ends this attempt.'],
  ['timeout','Timeout','A timed-out request offers Retry and Exit.']
])
flow(3,'Remembered sign-in','--remember','Validate → Open or sign in again',
  'A valid saved grant skips browser consent. Ctrl+C opens the account quit prompt.',[
  ['remember','Validate','vibes checks the saved sign-in.'],
  ['opening-saved','Open','With a valid grant, the session can open playlists directly.']
],[
  ['expired','Expired','If access expires, the agreement appears again.']
])
flow(3,'Signed-in Browse','--music-home','Accept risk or use public Browse',
  'This is a separate choice for signed-in Browse. It lasts until sign-out. Esc chooses public Browse.',[
  ['personal','Permission','Enter accepts the risk and starts checking the session file. Ctrl+C asks to close.']
],[
  ['missing','Unavailable','If the file is unavailable, Enter selects public Browse. Ctrl+C asks to close.']
])
flow(3,'Catalog permission','First use','Grant access or go back',
  'This keyboard prompt appears when catalog permission is still needed. It can precede Search, Browse, Related or online lyrics.',[
  ['catalog','Permission','Enter grants permission until sign-out. Esc backs out of the request.']
],[
  ['lyrics','From Lyrics','The prompt includes a local file alternative.'],
  ['file','Shift+L','Choose the local file alternative to enter a path.']
])
flow(3,'Revoke access','Custom key','Back → Select revocation → Confirm',
  'The revoke action has no default shortcut. Its footer changes when selected. The warning above it stays the same.',[
  ['revoke','Back selected','Enter initially goes back. Esc cancels. Down selects revocation.'],
  ['armed','↓ Select','Enter confirms clearing the playlist cache, requesting revocation and closing vibes. Up reselects Back.'],
  ['revoking','Enter','The request is in progress. Interrupting can leave the result uncertain.']
])
flow(3,'Quit account prompt','Ctrl+C','Enter quits · Esc goes back',
  'Account prompts use a keyboard-only confirmation. A clipped prompt cannot accept Enter.',[
  ['leave','Quit?','Enter closes the session. Esc restores the prompt that was interrupted.']
])
flow(4,'Entry details','i','Read → Play or go back',
  'On a signed-in song, Space starts the available playback action. Esc returns to the list. Ctrl+C asks to close.',[
  ['details','In-app audio','Space plays the entry using in-app audio.']
],[
  ['out','Browser','Space opens the external player.'],
  ['unavailable','Unavailable','The playback action is omitted when the entry cannot play.']
])
flow(4,'External player','Enter / Space','Open → Control → Return',
  'Esc returns to vibes and leaves browser playback open. The browser manages its own account and queue.',[
  ['open','Opening','The player requests the selected track.'],
  ['opened','Controls','Space toggles pause. Shift+Q and Shift+E request the previous or next song.'],
  ['checking','Check','Before sending a control, vibes checks for a matching player.'],
  ['sent','Sent','The browser confirms playback separately. Esc returns to the song list.']
],[
  ['link','Manual link','A manual link replaces the controls.'],
  ['unconfirmed','Open uncertain','An unconfirmed launch offers the link.'],
  ['nomatch','No match','Use YouTube Music directly when a unique match is unavailable.'],
  ['unsupported','Unsupported','The browser player does not support the requested command.'],
  ['unknown','Control uncertain','Check the browser before repeating the command.']
], 'opened')
flow(4,'Playlist loading','Playlists','Load → Retry or go back',
  'A failed page can offer Retry. Esc leaves the request without keeping a partial list. Ctrl+C asks to close.',[
  ['loading','Load','This prompt shows how many playlist rows arrived. A successful read opens the list.'],
  ['network','If offline','Enter retries the failed request. Esc goes back.']
],[
  ['entries','Entries','The same progress screen can appear while reading a destination playlist.'],
  ['data','Unreadable','Unreadable data offers Retry.'],
  ['forbidden','Access','Access failures offer Back and Close.'],
  ['busy','Busy','Rate limits offer Back and Close.'],
  ['limit','Too large','Oversized results are discarded.'],
  ['loop','Incomplete','A repeated or excessive page sequence aborts the read.']
], 'network')
