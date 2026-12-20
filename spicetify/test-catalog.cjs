const assert = require('node:assert/strict');
const test = require('node:test');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const source = fs.readFileSync(path.join(__dirname, 'vgd.js'), 'utf8');
const read = () => {
  const match = source.match(/\/\* player-catalog:start \*\/([\s\S]*?)\/\* player-catalog:end \*\//);
  assert.ok(match, 'Spicetify has no catalog packet builder');
  return vm.runInNewContext(match[1] + '\nplayerCatalogPacket', { URL });
};
const ticket = '0123456789abcdef0123456789abcdef';
const id = '4aawyAB9vmqN3uQ7FjRGTy';
const one = { id, name:'Mix', owner:{ id:'me' }, tracks:{ total:1 },
  access_token:'do-not-copy', href:'https://api.spotify.com/private', images:[{url:'https://cover.example/d'}] };
const request = {ticket, kind:'playlists', offset:0};
const own = {offset:0, total:1, next:null, items:[one]};
const json = value => JSON.parse(JSON.stringify(value));

test('catalog packet copies only selected headers and never credentials or URLs', () => {
  const make=read();
  assert.deepEqual(json(make(request,own,'me')), {ticket,version:1,kind:'playlists',offset:0,total:1,nextOffset:null,
    rows:[{id,title:'Mix',bucket:'owned',count:1}]});
  const following={...own,items:[{...one,owner:{id:'another'}}]};
  assert.equal(make(request,following,'me').rows[0].bucket,'following');
});

test('catalog packet refuses an unknown page or next destination', () => {
  const make=read();
  assert.throws(()=>make(request,{...own,offset:1},'me'));
  assert.throws(()=>make(request,{...own,total:2,next:'https://another.example/v1/me/playlists?offset=1'},'me'));
  assert.throws(()=>make(request,{...own,total:2,next:'https://api.spotify.com/v1/me/playlists?offset=2'},'me'));
  const next=make(request,{...own,total:2,next:'https://api.spotify.com/v1/me/playlists?offset=1&limit=1'},'me');
  assert.equal(next.nextOffset,1);
  assert.equal('next' in next,false);
});

test('favorite track header contains only a count and no track payload', () => {
  const make=read();
  assert.deepEqual(json(make({ticket,kind:'saved',offset:0},{offset:0,total:42,items:[{title:'not copied'}]},'me')),
    {ticket,version:1,kind:'saved',offset:0,total:42,nextOffset:null,rows:[]});
});

const readIdentityHelpers=()=>{
  const match=source.match(/\/\* player-catalog:start \*\/([\s\S]*?)\/\* player-catalog:end \*\//);
  assert.ok(match);
  return vm.runInNewContext(match[1]+'\n({catalogIdentity,sameCatalogIdentity,accountBoundPacket,catalogPacketVersion})',{URL});
};

const readFlow = () => {
  const match=source.match(/\/\* player-catalog-flow:start \*\/([\s\S]*?)\/\* player-catalog-flow:end \*\//);
  assert.ok(match,'Spicetify has no approved catalog flow');
  return vm.runInNewContext(match[1]+'\nrunPlayerCatalogTransfer',{playerCatalogPacket:read(),...readIdentityHelpers()});
};

test('approved flow waits without Spotify, then reads only locally granted pages',async()=>{
  const run=readFlow(), calls=[], packets=[];
  let waiting=true;
  const result=await run({
    claim:async kind=>{
      calls.push('claim:'+kind);
      if(waiting){waiting=false;return {state:'waiting'};}
      return {state:'page',kind,ticket,offset:0};
    },
    pause:async()=>{calls.push('pause');},
    account:async()=>{calls.push('account');return 'me';},
    page:async(kind,offset)=>{
      calls.push('get:'+kind+':'+offset);
      return kind==='saved'?{offset:0,total:42,items:[one]}:own;
    },
    post:async packet=>{packets.push(json(packet));},
  });
  assert.equal(result,true);
  assert.deepEqual(calls.slice(0,3),['claim:saved','pause','claim:saved']);
  assert.deepEqual(calls.filter(s=>s.startsWith('get:')),['get:saved:0','get:playlists:0']);
  assert.equal(packets[0].rows.length,0);
  assert.equal(packets[1].rows[0].id,id);
});

test('catalog coverage does not publish an inconsistent final playlist page',async()=>{
  for (const change of ['stable','duplicate','total']) {
    const run=readFlow(), packets=[], reads=[];
    const other={...one,id:'4uLU6hMCjMI75M1A2tKUQC'};
    let offset=0;
    const transfer=run({
      claim:async kind=>({state:'page',kind,ticket,offset:kind==='saved'?0:offset}),
      pause:async()=>{},
      account:async()=> 'me',
      page:async(kind,n)=>{
        reads.push([kind,n]);
        if(kind==='saved')return {offset:0,total:42};
        return n===0 ? {...own,total:change==='total'?3:2,
          next:'https://api.spotify.com/v1/me/playlists?offset=1'}
          : {offset:1,total:2,next:null,items:[change==='duplicate'?one:other]};
      },
      post:async packet=>{
        packets.push(json(packet));
        if(packet.kind==='playlists')offset=packet.nextOffset;
      },
    });
    if(change==='stable'){
      assert.equal(await transfer,true);
      assert.deepEqual(packets.map(p=>[p.kind,p.offset,p.nextOffset]),[
        ['saved',0,null],['playlists',0,1],['playlists',1,null]]);
      assert.deepEqual(packets.flatMap(p=>p.rows.map(row=>row.id)),[id,other.id]);
    }else{
      await assert.rejects(transfer,/playlist catalog changed/,change);
      assert.deepEqual(packets.map(p=>[p.kind,p.offset,p.nextOffset]),[
        ['saved',0,null],['playlists',0,1]]);
    }
    assert.deepEqual(reads,[['saved',0],['playlists',0],['playlists',1]]);
  }
});

test('approved flow stops without publishing if Spotify account changed during a read',async()=>{
  const run=readFlow();
  let calls=0,published=false;
  await assert.rejects(run({
    claim:async kind=>({state:'page',kind,ticket,offset:0}),
    pause:async()=>{},
    account:async()=>++calls===1?'initial':'changed',
    page:async()=>({offset:0,total:42}),
    post:async()=>{published=true;},
  }),/account changed/);
  assert.equal(published,false);
});

test('approved flow refuses an unrelated ticket before attempting Spotify',async()=>{
  const run=readFlow();
  await assert.rejects(run({
    claim:async()=>({state:'page',kind:'playlists',ticket,offset:0}),
    pause:async()=>{},
    account:async()=>{throw new Error('Spotify was called');},
    page:async()=>{throw new Error('Spotify was called');},
    post:async()=>{throw new Error('Unexpected delivery');},
  }),/invalid catalog ticket/);
});

const readDetails = () => {
  const match=source.match(/\/\* player-catalog:start \*\/([\s\S]*?)\/\* player-catalog:end \*\//);
  assert.ok(match);
  return vm.runInNewContext(match[1]+'\nplayerCatalogDetailsPacket',{URL});
};
const track = {id:'4uLU6hMCjMI75M1A2tKUQC',type:'track',name:'Example',
  artists:[{name:'Artist',href:'https://ignored.example/'}],duration_ms:1200,
  preview_url:'https://stream.example/audio',external_urls:{spotify:'https://ignored.example/?secret=1'}};
const selected = {ticket,target:{kind:'playlist',id},offset:0};

test('selected detail packet preserves repeated and unavailable positions without audio links',()=>{
  const make=readDetails();
  const response={offset:0,total:3,next:null,items:[
    {track,added_at:'2026-01-02T03:04:05Z'}, {track:null}, {item:track,added_at:'2026-01-03T03:04:05Z'},
  ]};
  const packet=json(make(selected,response));
  assert.equal(packet.rows.length,3);
  assert.equal(packet.rows[1],null);
  assert.equal(packet.rows[0].id,packet.rows[2].id);
  assert.notEqual(packet.rows[0].addedAt,packet.rows[2].addedAt);
  assert.deepEqual(Object.keys(packet.rows[0]),['id','title','artists','durationMs','addedAt']);
});

test('selected detail packet rejects a different collection or offset in continuation',()=>{
  const make=readDetails();
  const other='4uLU6hMCjMI75M1A2tKUQC';
  const base={offset:0,total:2,items:[{track}]};
  assert.throws(()=>make(selected,{...base,next:'https://api.spotify.com/v1/playlists/'+other+'/items?offset=1'}));
  assert.throws(()=>make(selected,{...base,next:'https://api.spotify.com/v1/playlists/'+id+'/items?offset=2'}));
  assert.throws(()=>make(selected,{...base,offset:1,next:null}));
  assert.equal(make(selected,{...base,next:'https://api.spotify.com/v1/playlists/'+id+'/items?offset=1'}).nextOffset,1);
});

test('saved detail page keeps the local target and suppresses inaccessible tracks',()=>{
  const make=readDetails();
  const packet=json(make({ticket,target:{kind:'saved',secretToken:'ignored'},offset:0},
    {offset:0,total:2,next:null,items:[{track:{...track,is_local:true}},{track:{...track,is_playable:false}}]}));
  assert.deepEqual(packet.target,{kind:'saved'});
  assert.deepEqual(packet.rows,[null,null]);
});

const readDetailsFlow=()=>{
  const match=source.match(/\/\* player-details-flow:start \*\/([\s\S]*?)\/\* player-details-flow:end \*\//);
  assert.ok(match,'Spicetify has no approved selected-list flow');
  return vm.runInNewContext(match[1]+'\nrunPlayerDetailsTransfer',{playerCatalogDetailsPacket:readDetails(),...readIdentityHelpers()});
};
const selection='33333333333333333333333333333333';

test('details flow waits without Spotify and reads exactly the selected list',async()=>{
  const run=readDetailsFlow(),calls=[];
  let waiting=true,done=false;
  await run({identity:'owner',stopped:()=>done,
    claim:async()=>{calls.push('claim');if(waiting){waiting=false;return {state:'waiting'};}
      return {state:'page',kind:'details',ticket,selectionId:selection,target:{kind:'playlist',id},offset:0};},
    pause:async()=>{calls.push('pause');},
    account:async()=>{calls.push('account');return 'owner';},
    page:async(target,offset)=>{calls.push('get:'+target.id+':'+offset);return {offset:0,total:1,next:null,items:[{track}]};},
    post:async packet=>{assert.equal(packet.target.id,id);done=true;return true;},
  });
  assert.deepEqual(calls.slice(0,3),['claim','pause','claim']);
  assert.deepEqual(calls.filter(s=>s.startsWith('get:')),['get:'+id+':0']);
});

test('details flow never reads from a different signed-in Spotify account',async()=>{
  const run=readDetailsFlow();
  await assert.rejects(run({identity:'owner',stopped:()=>false,pause:async()=>{},
    claim:async()=>({state:'page',kind:'details',ticket,selectionId:selection,target:{kind:'saved'},offset:0}),
    account:async()=> 'different',
    page:async()=>{throw new Error('unexpected read');},
    post:async()=>{throw new Error('unexpected post');},
  }),/account changed/);
});

test('details flow discards a refused old page when a new selection appears',async()=>{
  const run=readDetailsFlow(), posted=[];
  let first=true,done=false;
  const newer='44444444444444444444444444444444';
  const nextTicket='55555555555555555555555555555555';
  await run({identity:'owner',stopped:()=>done,pause:async()=>{},
    claim:async()=>{if(first){first=false;return {state:'page',kind:'details',ticket,selectionId:selection,target:{kind:'playlist',id},offset:0};}
      return {state:'page',kind:'details',ticket:nextTicket,selectionId:newer,target:{kind:'saved'},offset:0};},
    account:async()=> 'owner',
    page:async()=>({offset:0,total:1,next:null,items:[{track}]}),
    post:async packet=>{posted.push([packet.ticket,packet.target.kind]);if(packet.ticket===ticket)return false;done=true;return true;},
  });
  assert.deepEqual(posted,[[ticket,'playlist'],[nextTicket,'saved']]);
});

test('native catalog sends stable account ID separately from the playlist owner ID',async()=>{
  const run=readFlow(),out=[];
  const account=async()=>({userId:'me',accountId:'StableA'});
  await run({claim:async kind=>({state:'page',kind,ticket,offset:0,packetVersion:2}),pause:async()=>{},account,
    page:async kind=>kind==='saved'?{offset:0,total:1}:own,post:async packet=>out.push(json(packet))});
  assert.deepEqual(out.map(p=>[p.version,p.accountId]),[[2,'StableA'],[2,'StableA']]);
  assert.equal(out[1].rows[0].bucket,'owned');
  assert.equal(Object.hasOwn(out[1],'userId'),false);
});

test('native catalog never sends after stable account changes even if the user alias matches',async()=>{
  const run=readFlow();let calls=0,published=false;
  await assert.rejects(run({claim:async kind=>({state:'page',kind,ticket,offset:0,packetVersion:2}),pause:async()=>{},
    account:async()=>({userId:'same',accountId:++calls===1?'StableA':'StableB'}),
    page:async()=>({offset:0,total:1}),post:async()=>{published=true;}}),/account changed/);
  assert.equal(published,false);
});

test('selected details use version 2 only for the pinned stable account',async()=>{
  const run=readDetailsFlow();let done=false;
  await run({identity:{userId:'me',accountId:'StableA'},stopped:()=>done,pause:async()=>{},
    claim:async()=>({state:'page',kind:'details',ticket,packetVersion:2,playlistRevision:true,selectionId:selection,target:{kind:'saved'},offset:0}),
    account:async()=>({userId:'me',accountId:'StableA'}),
    page:async()=>({offset:0,total:1,next:null,items:[{track}]}),
    post:async packet=>{
      assert.deepEqual([packet.version,packet.accountId],[2,'StableA']);
      assert.equal(Object.hasOwn(packet,'userId'),false);
      done=true;
      return true;
    }});
});

test('selected playlist checks the same revision around reading items',async()=>{
  const run=readDetailsFlow(),calls=[];
  let done=false;
  await run({identity:{userId:'me',accountId:'StableA'},stopped:()=>done,pause:async()=>{},
    claim:async()=>({state:'page',kind:'details',ticket,packetVersion:2,playlistRevision:true,selectionId:selection,target:{kind:'playlist',id},offset:0}),
    account:async()=>({userId:'me',accountId:'StableA'}),
    revision:async target=>{calls.push('revision:'+target.id);return 'same+/=';},
    page:async()=>{calls.push('items');return {offset:0,total:1,next:null,items:[{track}]};},
    post:async packet=>{assert.equal(packet.playlistRevision,'same+/=');done=true;return true;}});
  assert.deepEqual(calls,['revision:'+id,'items','revision:'+id]);
});

test('selected playlist suppresses upload when content changed at the same count',async()=>{
  const run=readDetailsFlow();let calls=0,published=false;
  await assert.rejects(run({identity:{userId:'me',accountId:'StableA'},stopped:()=>false,pause:async()=>{},
    claim:async()=>({state:'page',kind:'details',ticket,packetVersion:2,playlistRevision:true,selectionId:selection,target:{kind:'playlist',id},offset:0}),
    account:async()=>({userId:'me',accountId:'StableA'}),
    revision:async()=>++calls===1?'versionA':'versionB',
    page:async()=>({offset:0,total:1,next:null,items:[{track}]}),
    post:async()=>{published=true;return true;}}),/playlist changed/);
  assert.equal(published,false);
});

test('saved tracks never invoke the playlist revision endpoint',async()=>{
  const run=readDetailsFlow();let done=false;
  await run({identity:{userId:'me',accountId:'StableA'},stopped:()=>done,pause:async()=>{},
    claim:async()=>({state:'page',kind:'details',ticket,packetVersion:2,playlistRevision:true,selectionId:selection,target:{kind:'saved'},offset:0}),
    account:async()=>({userId:'me',accountId:'StableA'}),
    revision:async()=>{throw new Error('unexpected playlist metadata call');},
    page:async()=>({offset:0,total:1,next:null,items:[{track}]}),
    post:async packet=>{assert.equal(Object.hasOwn(packet,'playlistRevision'),false);done=true;return true;}});
});

test('older Player ticket stays on v1 despite an immutable Spotify account ID',async()=>{
  const run=readFlow(),packets=[];
  await run({claim:async kind=>({state:'page',kind,ticket,offset:0}),pause:async()=>{},
    account:async()=>({userId:'me',accountId:'StableA'}),
    page:async kind=>kind==='saved'?{offset:0,total:1}:own,post:async packet=>packets.push(json(packet))});
  assert.deepEqual(packets.map(p=>[p.version,Object.hasOwn(p,'accountId')]),[[1,false],[1,false]]);
});

test('older detail ticket never reads playlist revision or emits account proof',async()=>{
  const run=readDetailsFlow();let done=false;
  await run({identity:{userId:'me',accountId:'StableA'},stopped:()=>done,pause:async()=>{},
    claim:async()=>({state:'page',kind:'details',ticket,selectionId:selection,target:{kind:'playlist',id},offset:0}),
    account:async()=>({userId:'me',accountId:'StableA'}),
    revision:async()=>{throw new Error('old Player did not ask for revision');},
    page:async()=>({offset:0,total:1,next:null,items:[{track}]}),
    post:async packet=>{assert.equal(packet.version,1);assert.equal(Object.hasOwn(packet,'accountId'),false);done=true;return true;}});
});

test('bulk sender waits without touching Spotify until Player grants a page',async()=>{
  const run=readDetailsFlow(),calls=[];let done=false;
  await run({identity:{userId:'me',accountId:'StableA'},allowBulk:true,stopped:()=>done,
    claim:async section=>{calls.push(section);return{state:'waiting'};},
    pause:async()=>{done=true;},account:async()=>{throw Error('unexpected Spotify access');},
    page:async()=>{throw Error('unexpected read');},post:async()=>{throw Error('unexpected send');}});
  assert.deepEqual(calls,['details','bulk']);
});

test('bulk sender reads only the granted target and exact resume offset',async()=>{
  const run=readDetailsFlow(),calls=[];let done=false;
  await run({identity:{userId:'me',accountId:'StableA'},allowBulk:true,stopped:()=>done,pause:async()=>{},
    claim:async kind=>kind==='details'?{state:'waiting'}:{state:'page',kind:'bulk',packetVersion:2,playlistRevision:true,
      ticket,target:{kind:'playlist',id},offset:40},
    account:async()=>({userId:'me',accountId:'StableA'}),
    revision:async target=>{calls.push('revision:'+target.id);return 'FixedVersion';},
    page:async(target,offset)=>{calls.push(target.id+':'+offset);return {offset,total:41,next:null,items:[{track}]};},
    post:async packet=>{
      assert.equal(packet.version,2);assert.equal(packet.accountId,'StableA');
      assert.equal(packet.offset,40);assert.equal(packet.playlistRevision,'FixedVersion');
      done=true;return true;
    }});
  assert.deepEqual(calls,['revision:'+id,id+':40','revision:'+id]);
});

test('bulk sender never reads a page for a switched Spotify account',async()=>{
  const run=readDetailsFlow();
  await assert.rejects(run({identity:{userId:'me',accountId:'StableA'},allowBulk:true,stopped:()=>false,pause:async()=>{},
    claim:async kind=>kind==='details'?{state:'waiting'}:{state:'page',kind:'bulk',packetVersion:2,
      ticket,target:{kind:'saved'},offset:0},
    account:async()=>({userId:'me',accountId:'WrongAccount'}),
    page:async()=>{throw Error('unexpected Spotify read');},
    post:async()=>{throw Error('unexpected upload');}}),/account changed/);
});

function likedPlayerFixture(items, totalLength) {
  function block(from, to) {
    const start=source.indexOf(from), end=source.indexOf(to,start+from.length);
    assert.ok(start>=0 && end>start);
    return source.slice(start,end);
  }
  const offered=[];
  const env = {
    S:{ Platform:{LibraryAPI:{getTracks: async()=>({items,totalLength})}},
      CosmosAsync:{get:async()=>assert.fail('explicit LibraryAPI fixture unexpectedly used Web API')} },
    isTrack: uri=>String(uri).startsWith('spotify:track:'),
    isLiked: uri=>uri==='spotify:collection:tracks',
    isPlaylist:()=>false, isAlbum:()=>false,
    artistNames:artists=>artists || [], bestImage:()=>undefined,
    track:(uri,title,_artist,_album,_duration,_image,idx)=>({id:uri.split(':').at(-1),title,idx}),
    withPlayerContext: item=>item, t: (_ru,en)=>en,
    say: text=>assert.fail(text), offerPlayerSend:(packet,note)=>offered.push({packet,note}),
  };
  const flow=vm.runInNewContext(block('  async function liked(', '  /** ')
    +'\n'+block('  async function transferToPlayer(', '\n  const can')
    +'\n({liked,transferToPlayer})', env);
  return {flow, offered};
}

test('existing VGD LibraryAPI passes an explicit Saved total to Player only with full coverage', async()=>{
  const first={uri:'spotify:track:'+id,name:'First'};
  const second={uri:'spotify:track:4uLU6hMCjMI75M1A2tKUQC',name:'Second'};
  const {flow,offered}=likedPlayerFixture([first,second],2);
  assert.equal((await flow.liked()).length,2,'existing downloader still receives a list');
  await flow.transferToPlayer(['spotify:collection:tracks']);
  const {packet,note}=offered[0];
  assert.equal(packet.reportedTotal,2);
  assert.equal(packet.complete,true);
  assert.deepEqual(json(packet.tracks.map(row=>row.position)),[0,1]);
  assert.equal(note,'');
});

test('existing VGD LibraryAPI does not claim complete Saved Tracks with a gap or unknown total', async()=>{
  const a={uri:'spotify:track:'+id,name:'First'};
  const b={uri:'spotify:track:4uLU6hMCjMI75M1A2tKUQC',name:'Second'};
  for(const [items,total] of [[[a,null,b],3],[[a,b],undefined],[[a,b],1]]){
    const {flow,offered}=likedPlayerFixture(items,total);
    await flow.transferToPlayer(['spotify:collection:tracks']);
    assert.equal(offered[0].packet.complete,false);
    if(total===3){assert.equal(offered[0].packet.reportedTotal,3);}
    else {assert.equal('reportedTotal' in offered[0].packet,false);}
  }
});

function playerSendFixture(statuses, relayStatuses=[]) {
  function block(from, to) {
    const start=source.indexOf(from), end=source.indexOf(to,start+from.length);
    assert.ok(start>=0 && end>start);
    return source.slice(start,end);
  }
  const transferId='01234567-89ab-4def-8123-456789abcdef';
  const posts=[], launches=[], notices=[], dialogs=[], relay=[];
  const send=vm.runInNewContext(
    block('  async function requestPlayerLaunch(', '  function playerDialog(')
    + block('  function offerPlayerSend(', '  async function transferToPlayer(')
    + '\n offerPlayerSend', {
      APP:"http://127.0.0.1:38517", uuidV4:()=>transferId, openPlayerImport:id=>launches.push(id),
      AbortController, setTimeout:(fn,delay)=>{if(delay<=2000 && delay!==900) queueMicrotask(fn);},
      clearTimeout:()=>{}, navigator:{userActivation:{isActive:true}}, t:(_ru,en)=>en,
      playerDialog:(note,label,action,link)=>dialogs.push({note,label,action,link}),
      say:(text,error=false)=>notices.push({text,error}),
      fetch:async(url,request)=>{
        if (url.startsWith('http://127.0.0.1:38519/')) {
          relay.push(json({url,method:request.method,body:request.body,credentials:request.credentials,
            redirect:request.redirect,headers:request.headers}));
          return {status:relayStatuses.shift() ?? 404};
        }
        posts.push({url,method:request.method,id:request.headers['X-Transfer-Id'],
                    body:request.body,credentials:request.credentials,redirect:request.redirect});
        assert.ok(statuses.length,'unexpected retry');
        const response=statuses.shift();
        return typeof response==='number'?{status:response}:response;
      },
    }
  );
  return {send,statuses,transferId,posts,launches,notices,dialogs,relay};
}

test('existing Player launch fallback resends the exact packet and ticket only after manual confirmation', async()=>{
  const f=playerSendFixture([403,403,403,403,403,403]);
  const packet={v:1,provider:'spotify',name:'Saved fixtures',tracks:[{id}]};
  await f.send(packet,'');
  assert.deepEqual(f.launches,[f.transferId]);
  assert.equal(f.notices.length,0);
  assert.equal(f.dialogs.length,1);
  assert.equal(f.dialogs[0].link,'krutoy-player://import/'+f.transferId);
  assert.equal(f.posts.length,6);
  // This ack represents opening the one-time Windows link, not a live OS launch.
  f.statuses.push({status:202,json:async()=>({previewId:f.transferId})});
  await f.dialogs[0].action();
  assert.equal(f.posts.length,7);
  for (const post of f.posts) assert.deepEqual(post,{
    url:'http://127.0.0.1:38518/v1/import',method:'POST',id:f.transferId,
    body:JSON.stringify(packet),credentials:'omit',redirect:'error',
  });
  assert.deepEqual(f.launches,[f.transferId]);
  assert.deepEqual(f.notices,[{text:'List sent to Krutoi Player for review',error:false}]);
});

test('existing sender does not report that a preview opened for a conflict or mismatched ack', async()=>{
  for (const bad of [409,{status:202,json:async()=>({previewId:'other-id'})}]) {
    const f=playerSendFixture([403,bad]);
    await f.send({v:1,provider:'spotify',tracks:[{id}]},'');
    assert.equal(f.posts.length,2);
    assert.deepEqual(f.posts[0],f.posts[1]);
    assert.deepEqual(f.launches,[f.transferId]);
    assert.equal(f.dialogs.length,0);
    assert.equal(f.notices.length,1);
    assert.equal(f.notices[0].error,true);
    assert.match(f.notices[0].text,/HTTP 409|mismatched previewId/);
  }
});

test('fallback offers an ordinary Player link but sends nothing until Send is clicked', ()=>{
  const start=source.indexOf('  function playerDialog(');
  const end=source.indexOf('  function offerPlayerSend(', start);
  assert.ok(start>=0&&end>start);
  let dialog, sends=0;
  const make=vm.runInNewContext(source.slice(start,end)+'\nplayerDialog',{
    PLAYER_NAME:'Player', t:(_ru,en)=>en,
    document:{createElement:tag=>({tag,children:[],setAttribute(){},addEventListener(){},
      append(...kids){this.children.push(...kids);},focus(){},showModal(){},close(){}}),
      body:{append:element=>{dialog=element;}}},
  });
  const href='krutoy-player://import/01234567-89ab-4def-8123-456789abcdef';
  make('Retry', 'Send', ()=>sends++, href);
  const open=dialog.children.find(el=>el.tag==='a');
  assert.equal(open?.href,href);
  assert.equal(open.textContent,'Open Player');
  assert.equal(open.onclick,undefined);
  assert.ok(dialog.children.some(el=>el.textContent==='Copy link'));
  assert.equal(sends,0);
  dialog.children.find(el=>el.textContent==='Send').onclick();
  assert.equal(sends,1);
  make('Initial','Send',()=>sends++);
  assert.equal(dialog.children.some(el=>el.tag==='a'),false);
});

test('Player launcher receives only the ID, without requiring native VGD', async()=>{
  const f=playerSendFixture([],[202]);
  const packet={v:1,provider:'spotify',name:'Saved fixtures',tracks:[{id}]};
  f.statuses.push({status:202,json:async()=>({previewId:f.transferId})});
  await f.send(packet,'');
  assert.deepEqual(f.relay,[{
    url:'http://127.0.0.1:38519/spotify/player-preview',method:'POST',
    body:JSON.stringify(f.transferId),credentials:'omit',redirect:'error',
    headers:{'Content-Type':'application/json','X-Transfer-Id':f.transferId},
  }]);
  assert.equal(f.launches.length,0);
  assert.equal(f.posts.length,1);
  assert.equal(f.posts[0].id,f.transferId);
  assert.equal(f.posts[0].body,JSON.stringify(packet));
  assert.deepEqual(f.notices,[{text:'List sent to Krutoi Player for review',error:false}]);
});

function readNativeSaved() {
  const match=source.match(/\/\* player-catalog:start \*\/([\s\S]*?)\/\* player-catalog:end \*\//);
  assert.ok(match);
  return vm.runInNewContext(match[1]+'\nmakeNativeSavedCatalog',{URL});
}

const nativeRows = [
  {uri:'spotify:track:'+id,name:'First', artists:[{name:'Artist'}],duration:{milliseconds:7654},addedAt:'2026-12-17T11:00:00Z'},
  null,
  {uri:'spotify:track:4uLU6hMCjMI75M1A2tKUQC',name:'Last'},
];

test('native Saved catalog reads a shallow count and keeps one exact detail snapshot', async()=>{
  const seen=[];
  const data=readNativeSaved()(async query=>{
    seen.push(json(query));
    return {totalLength:3,items:query.limit===1?nativeRows.slice(0,1):nativeRows};
  });
  assert.deepEqual(json(await data.header()),{offset:0,total:3});
  assert.equal(seen.length,1);
  const a=await data.page(0,2);
  const b=await data.page(2,2);
  assert.equal(seen.length,2);
  assert.equal(seen[0].limit,1);
  assert.equal(seen[1].limit,-1);
  assert.equal(a.items[0].track.id,id);
  assert.equal(a.items[0].track.duration_ms,7654);
  assert.equal(a.items[0].added_at,'2026-12-17T11:00:00Z');
  assert.equal(a.items[1],null);
  assert.match(a.next,/offset=2/);
  assert.equal(b.next,null);
  assert.equal(b.items.length,1);
});

test('native Saved catalog can prove an empty collection but not an unknown count', async()=>{
  const none=readNativeSaved()(async()=>({totalLength:0,items:[]}));
  assert.deepEqual(json(await none.header()),{offset:0,total:0});
  assert.deepEqual(json(await none.page(0)),{offset:0,total:0,next:null,items:[]});
  const unknown=readNativeSaved()(async()=>({items:[]}));
  await assert.rejects(unknown.header(),/coverage/);
});
test('native Saved catalog rejects conflicting totals, changed snapshot and repeated IDs',async()=>{
  for(const rows of [nativeRows.slice(0,2),[nativeRows[0],null,nativeRows[0]]]){
    const data=readNativeSaved()(async q=>({total:3,items:q.limit===1?nativeRows.slice(0,1):rows}));
    await data.header();
    await assert.rejects(data.page(0),/coverage/);
  }
  const data=readNativeSaved()(async()=>({total:3,totalLength:4,items:nativeRows.slice(0,1)}));
  await assert.rejects(data.header(),/coverage/);
});

function catalogLaunchFixture(status) {
  const start=source.indexOf('  async function requestPlayerLaunch(');
  const end=source.indexOf('  async function sendPlayerPacket(',start);
  assert.ok(start>=0&&end>start);
  const sends=[], fallback=[];
  const helpers=vm.runInNewContext(source.slice(start,end)+'\n({requestPlayerLaunch,launchSpotifyCatalog})',{
    AbortController,setTimeout,clearTimeout,
    fetch:async(url,request)=>{sends.push({url,request});return {status};},
    openPlayerImport:(...args)=>fallback.push(args)
  });
  return {helpers,sends,fallback};
}
test('catalog launch uses the dedicated Player route and sends only the offer ID', async()=>{
  const f=catalogLaunchFixture(202);
  await f.helpers.launchSpotifyCatalog(ticket);
  assert.equal(f.sends.length,1);
  assert.equal(f.sends[0].url,'http://127.0.0.1:38519/spotify/player-catalog');
  assert.equal(f.sends[0].request.body,JSON.stringify(ticket));
  assert.equal(f.sends[0].request.headers['X-Transfer-Id'],ticket);
  assert.equal(f.sends[0].request.credentials,'omit');
  assert.deepEqual(f.fallback,[]);
});
test('catalog launch retains the same URI fallback if bridge is unavailable and rejects unknown intents',async()=>{
  const f=catalogLaunchFixture(404);
  await f.helpers.launchSpotifyCatalog(ticket);
  assert.deepEqual(f.fallback,[[ticket,'spotify-catalog']]);
  assert.equal(await f.helpers.requestPlayerLaunch(ticket,'other-intent'),false);
  assert.equal(f.sends.length,1);
});

test('catalog progress identifies failing phases without exposing provider errors', async()=>{
  const run=readFlow();
  for (const fail of ['claim','identity','list','shape','delivery']) {
    const phases=[];
    await assert.rejects(run({
      onStage: phase=>phases.push(phase),
      claim: async kind=>{if(fail==='claim') throw new Error('private fixture');return {state:'page',kind,ticket,offset:0};},
      account: async()=>{if(fail==='identity') throw new Error('private fixture');return 'me';},
      page: async()=>{if(fail==='list') throw new Error('private fixture');return fail==='shape'?{}:{offset:0,total:1};},
      post: async()=>{throw new Error('private fixture');},
      pause: async()=>{},
    }));
    assert.equal(phases.at(-1),fail);
    assert.ok(!JSON.stringify(phases).includes('private'));
  }
});

// Exercise the real launcher-to-headers orchestrator, not only its injected page loop.
function nativeOfferFixture(failure,reportPhases=false,reportIdentityReasons=false) {
  const events=[],notifications=[],packets=[],claims=[],dialogs=[],direct=[],reports=[];
  const id='aa'.repeat(16), savedTicket='bb'.repeat(16), playlistsTicket='cc'.repeat(16);
  const fragments=[
    ['/* player-catalog:start */','/* player-catalog:end */'],
    ['/* player-catalog-flow:start */','/* player-catalog-flow:end */'],
    ['/* player-details-flow:start */','/* player-details-flow:end */'],
    ['let sendingPlayerCatalog=false;', 'async function requestPlayerLaunch('],
  ].map(([start,end])=>{
    const a=source.indexOf(start), b=source.indexOf(end,a+start.length);
    assert.ok(a>=0 && b>a);
    return source.slice(a,b);
  });
  const reply=(status,data)=>({status,ok:status>=200 && status<300,json:async()=>data});
  let stopDetails;
  const run=vm.runInNewContext(fragments.join('\n')+'\nofferPlayerCatalog',{
    URL,AbortController,
    setTimeout(fn,delay){if(delay===550)queueMicrotask(fn);if(delay===65000)stopDetails=fn;return 1;},
    clearTimeout(){},
    uuidV4:()=>id,
    launchSpotifyCatalog: async offer=>{assert.equal(offer,id);events.push('launch');},
    t:(_ru,en)=>en,
    say:(text,error=false)=>notifications.push([text,error]),
    playerDialog:(note,label,action)=>dialogs.push({note,label,action}),
    transferToPlayer:(...args)=>{direct.push(json(args));},
    S:{
      Platform:{LibraryAPI:{async getTracks(query){
        assert.equal(query.limit,1); events.push('saved:count');
        return {totalLength:7,items:[{name:'not shared'}]};
      }}},
      CosmosAsync:{async get(url){
        if(url==='https://api.spotify.com/v1/me'){
          events.push('profile');
          if(failure==='profile') throw Error('private fixture response');
          if(failure==='profile-denied') throw Object.assign(Error('private fixture response'),{status:403});
          if(failure==='profile-rate') return {error:{status:'429',message:'private fixture response'}};
          if(failure==='profile-format') return {theOnlyField:'private fixture response'};
          if(failure==='profile-stable-only') return {account_id:'Stable-Account_01'};
          return {id:'me',account_id:'StableFixture01'};
        }
        assert.equal(url,'https://api.spotify.com/v1/me/playlists?limit=50&offset=0');
        events.push('playlists:read');
        if(failure==='playlist') throw Object.assign(Error('provider is unavailable'),{status:503});
        if(failure==='rate-limit') return {error:{status:429}};
        return own;
      }},
    },
    fetch:async (url,options)=>{
      assert.equal(options.credentials,'omit');
      assert.equal(options.redirect,'error');
      assert.equal(options.method,'POST');
      const body=JSON.parse(options.body), header=options.headers['X-Transfer-Id'];
      if(url==='http://127.0.0.1:38518/v1/account-ticket'){
        assert.equal(header,id);
        assert.deepEqual(Object.keys(body),['section']);
        if(body.section.startsWith('report_')){
          reports.push({section:body.section,keys:Object.keys(body)});
          return reply(200,{state:'reported'});
        }
        claims.push(body.section);
        if(failure==='claim') return reply(403,{});
        if(claims.length===1)return reply(200,{state:'waiting'});
        if(body.section==='details'){stopDetails();return reply(200,{state:'waiting'});}
        assert.ok(['saved','playlists'].includes(body.section));
        return reply(200,{state:'page',kind:body.section,offset:0,packetVersion:2,bulkRead:true,opaqueAccountProof:true,reportPhases,reportIdentityReasons,
          ticket:body.section==='saved'?savedTicket:playlistsTicket});
      }
      assert.equal(url,'http://127.0.0.1:38518/v1/account-page');
      assert.equal(header,body.ticket);
      assert.equal(body.accountId,failure==='profile-stable-only'?'Stable-Account_01':'StableFixture01');
      packets.push(body);
      return reply(failure==='delivery'?403:202,{});
    },
  });
  return {run,events,notifications,packets,claims,dialogs,direct,reports};
}

test('production catalogue offer sends the exact locally granted metadata pages',async()=>{
  const f=nativeOfferFixture();
  await f.run();
  assert.deepEqual(f.claims,['saved','saved','playlists','details']);
  assert.deepEqual(f.events,['launch','profile','saved:count','profile','profile','playlists:read','profile']);
  assert.deepEqual(f.packets.map(({kind,total,rows})=>[kind,total,rows.length]),[['saved',7,0],['playlists',1,1]]);
  assert.ok(f.notifications.every(([,err])=>!err));
  assert.ok(!JSON.stringify(f.packets).includes('not shared'));
});

test('production catalogue offer stops at the actual denied step without logging response data',async()=>{
  for(const [failure,label,reads,posts] of [
    ['claim','Player approval',0,0],['profile','Spotify profile',1,0],['delivery','delivery to Player',3,1],
  ]){
    const f=nativeOfferFixture(failure);
    await f.run();
    assert.equal(f.events.length-1,reads);
    assert.equal(f.packets.length,posts);
    assert.deepEqual(f.notifications.at(-1),['Spotify catalog not sent. Stage: '+label+'.',true]);
    assert.ok(!JSON.stringify(f.notifications).includes('private fixture response'));
  }
});

test('catalog failure offers the existing Liked preview only after an explicit click',async()=>{
  for (const failure of ['claim','profile','delivery']) {
    const f=nativeOfferFixture(failure);
    await f.run();
    assert.equal(f.direct.length,0);
    assert.equal(f.dialogs.length,failure==='claim'?0:1);
    if(f.dialogs.length) {
      assert.equal(f.dialogs[0].label,'Send Liked Songs');
      await f.dialogs[0].action();
      assert.deepEqual(f.direct,[[['spotify:collection:tracks'],null,{desktopSavedOnly:true}]]);
    }
  }
});

test('direct fallback cannot try another service when Spotify Desktop has no Saved result',async()=>{
  const a=source.indexOf('async function liked('), b=source.indexOf('async function album(',a);
  assert.ok(a>=0 && b>a);
  let externalReads=0;
  const read=vm.runInNewContext(source.slice(a,b)+'\nliked',{
    S:{Platform:{LibraryAPI:{getTracks:async()=>{throw Error('offline');}}},
      CosmosAsync:{get:async()=>{externalReads++;}}},t:(_ru,en)=>en,
  });
  await assert.rejects(read(true,undefined,{desktopOnly:true}),/Spotify Desktop did not supply/);
  assert.equal(externalReads,0);
});

test('desktop-only fallback builds the normal explicit Liked preview with complete coverage', async()=>{
  const {flow,offered}=likedPlayerFixture([{uri:'spotify:track:'+id,name:'First'}],1);
  await flow.transferToPlayer(['spotify:collection:tracks'],undefined,{desktopSavedOnly:true});
  assert.equal(offered.length,1);
  const {packet}=offered[0];
  assert.equal(packet.provider,'spotify');
  assert.equal(packet.complete,true);
  assert.equal(packet.reportedTotal,1);
  assert.deepEqual(json(packet.tracks.map(row=>row.position)),[0]);
});

test('already accepted Liked Songs remain selectable when the playlist request fails',async()=>{
  const f=nativeOfferFixture('playlist');
  await f.run();
  assert.deepEqual(f.claims,['saved','saved','playlists','details']);
  assert.deepEqual(f.packets.map(({kind})=>kind),['saved']);
  assert.ok(f.notifications.some(([m])=>m==='Playlists did not load. Liked Songs are available to review in Player.'));
  assert.equal(f.dialogs.length,0);
  assert.equal(f.direct.length,0);
});

test('rate limited playlist response never opens the Saved detail worker',async()=>{
  const f=nativeOfferFixture('rate-limit');
  await f.run();
  assert.deepEqual(f.claims,['saved','saved','playlists']);
  assert.deepEqual(f.packets.map(({kind})=>kind),['saved']);
  assert.equal(f.direct.length,0);
  assert.equal(f.dialogs.length,0);
});

test('only an opted-in grant receives a single closed failure phase without response data',async()=>{
  for (const [failure,advertise,expected] of [
    ['claim',true,[]],['profile',false,[]],['profile',true,['report_identity']],
    ['delivery',true,['report_delivery']],['playlist',true,['report_partial']],
  ]) {
    const f=nativeOfferFixture(failure,advertise);
    await f.run();
    assert.deepEqual(f.reports.map(r=>r.section),expected);
    assert.ok(f.reports.every(r=>r.keys.length===1 && r.keys[0]==='section'));
    assert.equal(f.direct.length,0);
  }
});

test('QA identity detail reports classify status or shape without sharing error contents',async()=>{
  for (const [fail,expected] of [
    ['profile-denied','report_identity_denied'],['profile-rate','report_identity_rate'],
    ['profile-format','report_identity_format'],['profile','report_identity'],
  ]) {
    const f=nativeOfferFixture(fail,true,true);
    await f.run();
    assert.deepEqual(f.reports,[{section:expected,keys:['section']}]);
    assert.equal(f.packets.length,0);
    assert.ok(!JSON.stringify(f.notifications).includes('private fixture response'));
    if(fail==='profile-rate') assert.equal(f.dialogs.length,0);
  }
});

test('opaque Spotify account proof is sent only to upgraded receivers and remains exact', async()=>{
  for (const [opaqueAccountProof,version] of [[true,2],[undefined,1]]) {
    const run=readFlow(),packets=[];
    await run({claim:async kind=>({state:'page',kind,ticket,offset:0,packetVersion:2,opaqueAccountProof}),
      account:async()=>({userId:'me',accountId:'Opaque-id_42'}),
      page:async kind=>kind==='saved'?{offset:0,total:1}:own,
      post:async packet=>packets.push(json(packet)),pause:async()=>{}});
    assert.ok(packets.every(p=>p.version===version));
    assert.ok(packets.every(p=>p.accountId===(version===2?'Opaque-id_42':undefined)));
  }
  const {catalogIdentity,sameCatalogIdentity}=readIdentityHelpers();
  assert.equal(sameCatalogIdentity(catalogIdentity({userId:'me',accountId:'Opaque-id_42'}),
    catalogIdentity({userId:'me',accountId:'Opaque-id_43'})),false);
});

test('blank optional profile proof permits preview but never promotes the user ID into account proof',()=>{
  const {catalogIdentity,catalogPacketVersion}=readIdentityHelpers();
  const identity=catalogIdentity({userId:'me',accountId:''});
  assert.equal(identity.accountId,null);
  assert.equal(catalogPacketVersion({packetVersion:2,opaqueAccountProof:true},identity),1);
  assert.throws(()=>catalogIdentity({userId:'me',accountId:'accounts/user'}),/invalid Spotify account proof/);
  assert.throws(()=>catalogIdentity({accountId:''}),/invalid Spotify user identity/);
});

test('stable account proof without a public owner ID permits Saved only and never guesses ownership',async()=>{
  const f=nativeOfferFixture('profile-stable-only',true,true);
  await f.run();
  assert.deepEqual(f.claims,['saved','saved','details']);
  assert.deepEqual(f.packets.map(({kind,accountId})=>[kind,accountId]),[['saved','Stable-Account_01']]);
  assert.ok(!f.events.includes('playlists:read'));
  assert.deepEqual(f.reports.map(r=>r.section),['report_partial']);
  assert.equal(f.direct.length,0);
});

test('account menu offers the Spotify library without a selected playlist or implicit read',async()=>{
  const start=source.indexOf('  const can = (uris, _uids, ctx) =>');
  const end=source.indexOf('\n  // ',source.indexOf('console.error("VGD: Player ContextMenu"',start));
  assert.ok(start>=0 && end>start);
  const items=[], f=nativeOfferFixture('claim');
  vm.runInNewContext(source.slice(start,end),{
    S:{Menu:{Item:class {
      constructor(label,checked,run){Object.assign(this,{label,checked,run});}
      register(){items.push(this);}
    }}}, t:(_ru,en)=>en, offerPlayerCatalog:f.run,
  });
  assert.equal(items.length,1,'expected one account-level transfer action without a selected URI');
  assert.equal(items[0].label,'Spotify library in Player');
  assert.equal(items[0].checked,false);
  assert.deepEqual(f.events,[]);
  await items[0].run();
  assert.deepEqual(f.events,['launch']);
  assert.deepEqual(f.claims,['saved']);
  assert.deepEqual(f.packets,[]);
});

test('Spotify Liked Songs exposes only the desktop-only Player action; playlists retain catalogue', async()=>{
  const start=source.indexOf('      const singleLiked =');
  const end=source.indexOf('\n    }',start);
  assert.ok(start>=0 && end>start);
  const items=[], transfers=[];
  const liked='spotify:collection:tracks', playlist='spotify:playlist:fixture', track='spotify:track:fixture';
  vm.runInNewContext(source.slice(start,end),{
    S:{ContextMenu:{Item:class {
      constructor(label,run,visible){Object.assign(this,{label,run,visible});}
      register(){items.push(this);}
    }}},
    t:(_ru,en)=>en, PLAYER_NAME:'Send to Krutoi Player',
    isLiked:uri=>uri===liked, isPlaylist:uri=>uri===playlist,
    canPlayer:()=>true, transferToPlayer:(...args)=>transfers.push(args),
    offerPlayerCatalog:()=>assert.fail('direct Saved action opened catalogue'),
  });
  const forUri=(uri)=>items.filter(item=>item.visible([uri]));
  assert.deepEqual(forUri(liked).map(x=>x.label),['Send Liked Songs to Krutoi Player']);
  assert.deepEqual(forUri(playlist).map(x=>x.label),['Send to Krutoi Player','Spotify library in Player']);
  assert.deepEqual(forUri(track).map(x=>x.label),['Send to Krutoi Player']);
  const contextOnly=items.filter(item=>item.visible([],undefined,liked));
  assert.equal(contextOnly.length,1);
  await contextOnly[0].run([],undefined,liked);
  assert.deepEqual(json(transfers),[[[],liked,{desktopSavedOnly:true}]]);
});

test('selected Player playlist can use the native reader without Web API or title lookup',async()=>{
  const start=source.indexOf('  async function playlist(');
  const end=source.indexOf('  async function playlistName(',start);
  assert.ok(start>=0&&end>start);
  let external=0;
  let native=true;
  const uri='spotify:playlist:fixture', song='spotify:track:'+id;
  const playlist=vm.runInNewContext(source.slice(start,end)+'\nplaylist',{
    S:{Platform:{PlaylistAPI:{getContents:async got=>{
      assert.equal(got,uri);
      return native?{items:[{uri:song,name:'QA'},{uri:song,name:'QA'}],totalLength:2}:{items:[]};
    }}},CosmosAsync:{get:async()=>{external++;return {items:[]};}}},
    gql:async()=>{throw new Error('shape unsupported')},PAGE:50,idOf:()=>id,
    playlistName:async()=>{external++;return 'legacy';},
    localMetadata:()=>({}),first:(...values)=>values.find(Boolean),artistNames:()=>[],albumCover:()=>null,
    track:(uri,title,artist,album,duration,cover,idx)=>uri?{uri,title,idx}:null,
    withPlayerContext:x=>x,t:(_ru,en)=>en,
  });
  const result=await playlist(uri,{desktopOnly:true});
  assert.equal(result.name,'Spotify');
  assert.equal(result.total,2);
  assert.deepEqual(json(result.tracks.map(i=>[i.uri,i.idx])),[[song,1],[song,2]]);
  native=false;
  await assert.rejects(playlist(uri,{desktopOnly:true}),/Spotify Desktop did not supply this playlist/);
  assert.equal(external,0);
  assert.equal((await playlist(uri)).name,'legacy','VGD retains the old fallback');
  assert.equal(external,2);
});

test('explicit selected playlist sends one preview packet and keeps repeats across a missing position',async()=>{
  function block(from,to){
    const start=source.indexOf(from),end=source.indexOf(to,start+from.length);
    assert.ok(start>=0&&end>start,from);
    return source.slice(start,end);
  }
  const playlistId='37i9dQZF1DXcBWIGoYBM5M', selected='spotify:playlist:'+playlistId;
  const nonce='21d85229-8dbb-41fd-97b8-2b0d026365f0', song='spotify:track:'+id;
  const calls=[],dialogs=[],toasts=[];
  const script=block('  async function playlist(', '  async function playlistName(')
    +block('  async function requestPlayerLaunch(', '  function playerDialog(')
    +block('  function offerPlayerSend(', '\n  const sendList')
    +'\ntransferToPlayer';
  const transfer=vm.runInNewContext(script,{
    S:{Platform:{PlaylistAPI:{
      getMetadata:async uri=>{assert.equal(uri,selected);return {name:'QA Selected'};},
      getContents:async uri=>{assert.equal(uri,selected);return {
        items:[{uri:song,name:'QA Track'},null,{uri:song,name:'QA Track'}],totalLength:3,
      };},
    }},CosmosAsync:{get:async()=>assert.fail('explicit preview unexpectedly used Web API')}},
    gql:async()=>{throw new Error('test native reader fallback');},PAGE:50,
    playlistName:async()=>assert.fail('external title read'),idOf:uri=>uri.split(':').at(-1),
    isPlaylist:uri=>uri===selected,isTrack:uri=>String(uri).startsWith('spotify:track:'),
    localMetadata:()=>({}),first:(...values)=>values.find(Boolean),artistNames:()=>[],albumCover:()=>null,
    track:(uri,title,artist,album,duration,cover,idx)=>uri?{id:uri.split(':').at(-1),title,idx,_playerArtists:['QA Artist']}:null,
    withPlayerContext:x=>x,t:(_ru,en)=>en,
    say:(text,error)=>{assert.ok(!error,text);toasts.push(text);},
    uuidV4:()=>nonce,navigator:{userActivation:{isActive:true}},AbortController,setTimeout,clearTimeout,
    playerDialog:(note,label,action)=>dialogs.push({note,label,action}),
    openPlayerImport:()=>assert.fail('unexpected fallback'),
    fetch:async(url,options)=>{
      calls.push({url,ticket:options.headers['X-Transfer-Id'],packet:JSON.parse(options.body)});
      return {status:202,json:async()=>({previewId:nonce})};
    },
  });
  await transfer([selected]);
  assert.equal(dialogs.length,1,'incomplete list waits for explicit preview confirmation');
  assert.equal(calls.length,0);
  await dialogs[0].action();
  assert.deepEqual(calls.map(x=>x.url),['http://127.0.0.1:38519/spotify/player-preview','http://127.0.0.1:38518/v1/import']);
  assert.ok(calls.every(x=>x.ticket===nonce));
  assert.equal(calls[0].packet,nonce);
  assert.deepEqual(calls[1].packet.tracks.map(i=>[i.id,i.position]),[[id,0],[id,2]]);
  const p=calls[1].packet;
  assert.ok(p.tracks.every(i=>i.artists[0]==='QA Artist'));
  assert.equal(p.collectionId,playlistId);
  assert.equal(p.reportedTotal,3);
  assert.equal(p.complete,false);
  assert.equal(p.coverage.entries,'partial');
  assert.ok(!('accountId' in p)&&!('mode' in p));
  assert.match(toasts.at(-1),/for review/);
});
