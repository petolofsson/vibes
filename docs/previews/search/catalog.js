// Small, illustrative search results. Collections contain excerpts only.
const categories = ['All', 'Songs', 'Albums', 'Artists', 'Playlists'];
const catalog = [];

function addArtist(name, albums, playlists) {
  const artist = {name, type:'Artists', by:'Artist', items:[]};
  catalog.push(artist);
  const tracks = [];
  for (const [title, year, ...songs] of albums) {
    const album = {name:title, type:'Albums', by:name, year, items:[]};
    artist.items.push(album);
    catalog.push(album);
    for (const [song, time] of songs) {
      const track = {name:song, type:'Songs', by:name, album:title, time};
      tracks.push(track);
      album.items.push(track);
      catalog.push(track);
    }
  }
  playlists.forEach(([title, by, indices]) => {
    catalog.push({name:title, type:'Playlists', by, items:indices.map(i => tracks[i])});
  });
}

addArtist('Oasis', [
  ["(What's the Story) Morning Glory?", 1995, ['Wonderwall','4:18'], ["Don’t Look Back in Anger",'4:48'], ['Champagne Supernova','7:27'], ['Some Might Say','5:29']],
  ['Definitely Maybe', 1994, ['Live Forever','4:36'], ['Supersonic','4:43'], ['Slide Away','6:32']],
  ['Be Here Now', 1997, ['Stand by Me','5:55'], ["D’You Know What I Mean?",'7:42']],
  ['The Masterplan', 1998, ['Acquiesce','4:24'], ['Half the World Away','4:21']],
  ['Knebworth 1996', 2021, ['Wonderwall (Live)','4:05'], ['Live Forever (Live)','4:55'], ['The Masterplan (Live)','4:40']],
  ['Heathen Chemistry', 2002, ['Stop Crying Your Heart Out','5:03'], ['Little by Little','4:52']]
], [
  ['Oasis Essentials','Featured',[0,4,2,1,7,5,14,9]],
  ['Britpop Rewind','Community',[5,3,6,9,10,8]],
  ['Oasis Live','Community',[11,12,13]]
]);

addArtist('Radiohead', [
  ['OK Computer', 1997, ['Karma Police','4:21'], ['No Surprises','3:48'], ['Paranoid Android','6:23']],
  ['In Rainbows', 2007, ['Weird Fishes/Arpeggi','5:18'], ['Nude','4:15'], ['Reckoner','4:50']],
  ['The Bends', 1995, ['High and Dry','4:17'], ['Fake Plastic Trees','4:50']],
  ['Kid A', 2000, ['Everything in Its Right Place','4:11'], ['Idioteque','5:09']],
  ['Pablo Honey', 1993, ['Creep','3:58'], ['Anyone Can Play Guitar','3:37']],
  ['A Moon Shaped Pool', 2016, ['Daydreaming','6:24'], ['Burn the Witch','3:40']]
], [
  ['Radiohead Essentials','Featured',[0,1,10,3,5,6,9]],
  ['Late Night Radiohead','Community',[12,4,7,8]],
  ['The Oxford Sound','Community',[6,11,2,10]]
]);

addArtist('Daft Punk', [
  ['Discovery', 2001, ['One More Time','5:20'], ['Digital Love','4:58'], ['Harder, Better, Faster, Stronger','3:45']],
  ['Random Access Memories', 2013, ['Get Lucky','6:09'], ['Instant Crush','5:37'], ['Giorgio by Moroder','9:04']],
  ['Homework', 1997, ['Around the World','7:09'], ['Da Funk','5:28']],
  ['Human After All', 2005, ['Robot Rock','4:47'], ['Technologic','4:44']],
  ['Alive 2007', 2007, ['One More Time / Aerodynamic','6:11'], ['Around the World (Live)','5:43']],
  ['TRON Legacy', 2010, ['Derezzed','1:44'], ['The Grid','1:36']]
], [
  ['Daft Punk Essentials','Featured',[0,3,6,9,8,7]],
  ['French Touch','Community',[2,7,1,10]],
  ['After Hours','Community',[4,5,12,13]]
]);

function search(query) {
  const normalize = s => s.toLowerCase().replace(/['’]/g,'');
  const q = normalize(query);
  const match = item => normalize(item.name).includes(q);
  const direct = catalog.filter(match);
  const hits = new Set(direct);
  for (const item of catalog) {
    if (item.type === 'Songs' && normalize(item.by+' '+item.album).includes(q)) hits.add(item);
    if (item.type === 'Albums' && normalize(item.by).includes(q)) hits.add(item);
  }
  for (const item of catalog) {
    if (item.items?.some(child => hits.has(child))) hits.add(item);
  }
  for (const item of catalog) {
    if (item.type === 'Artists' && item.items.some(album => hits.has(album))) hits.add(item);
  }
  const groups = Object.fromEntries(categories.map(type => [type, [...hits].filter(i => i.type === type)]));
  // Mix the strongest direct hit with a few results from each category.
  const first = direct.find(i => normalize(i.name) === q) || direct[0];
  const ranked = new Set(first ? [first] : []);
  for (let n=0; ranked.size < hits.size; n++) {
    for (const type of ['Songs','Albums','Artists','Playlists']) {
      const item = groups[type][n];
      if (item) ranked.add(item);
    }
  }
  groups.All = [...ranked];
  return groups;
}
