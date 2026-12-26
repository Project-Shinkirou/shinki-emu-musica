async function openModule() {
  const wasm = await (await fetch('./core.wasm')).arrayBuffer()

  const {instantiate} = await import('./loader.mjs')
  const glue = await (await fetch('./module.mjs')).arrayBuffer()
  const adapter = await (await fetch('./adapter.js')).arrayBuffer()
  const loaded = await instantiate({glue, wasm, adapter})
  return {...loaded.module, openPortableSession: (host, opts) =>
      loaded.adapter.open(loaded.module, loaded.query, host, opts)}

}

function check(value) {
  if (!value) throw Error('Portable session assertion failed')
}
const canvas = new OffscreenCanvas(1280, 720)
const reader = new FileReaderSync()
const writes = []
function tone() {
 const n=48000, bytes=new Uint8Array(44+2*n), v=new DataView(bytes.buffer)
 for(const [at,text] of [[0,'RIFF'],[8,'WAVEfmt '],[36,'data']])bytes.set(new TextEncoder().encode(text),at)
 for(const [at,num] of [[4,bytes.length-8],[16,16],[24,n],[28,2*n],[40,2*n]])v.setUint32(at,num,true)
 for(const [at,num] of [[20,1],[22,1],[32,2],[34,16]])v.setUint16(at,num,true)
 for(let i=0;i<n;i++)v.setInt16(44+2*i,Math.round(4000*Math.sin(i*440*Math.PI*2/n)),true)
 return new File([bytes],'tone.wav')
}
const background = new OffscreenCanvas(1280,720)
const brush = background.getContext('2d')
brush.fillStyle = '#003366'
brush.fillRect(0,0,1280,720)
const bg = new File([await background.convertToBlob()], 'BG.png')
// Uncompressed ANI and zlib SQZ use the native scene decoders. Feed the
// same BGRA pixels through both to catch channel order and path issues.
async function nativePicture(ext) {
  const pixels = new Uint8Array(16*16*4)
  for(let i=0;i<pixels.length;i+=4) pixels.set([32,96,224,255],i)
  if(ext==='ani') {
    const head = new Uint8Array([0,1,1,0,0,0,0,0,102,0,16,0,16,0,32,0,0,0,0,0])
    return new File([head,pixels],'picture.ani')
  }
  const stream = new Blob([pixels]).stream().pipeThrough(new CompressionStream('deflate'))
  const data = await new Response(stream).arrayBuffer()
  const head = new Uint8Array(36)
  head.set(new TextEncoder().encode('SQZ1'))
  const view = new DataView(head.buffer)
  ;[32,16,16,1,36,data.byteLength,36,data.byteLength].forEach((v,i)=>view.setUint32(4+4*i,v,true))
  return new File([head,data],'picture.sqz')
}
const host = {
  canvas, asyncText:true, sampleRate: 48000, audioClock: 1,
  paths: ['ScR/Start.SC','bgm/tone.wav','bg/BG.png'], files: [new File(['.setglobal route = 9\r\n.stage * BG.png 0 0\r\n.playBGM tone.wav[50,-100]\r\n.message 1  Guide Choose a trail\r\n.select Hill:hill Lake:lake\r\n.label hill\r\n.message 2  Guide Summit\r\n.end\r\n.label lake\r\n.message 3  Guide Shore\r\n.end\r\n'], 'Start.SC'),tone(),bg],
  saves: new Map(),
  readAt(id, offset, out) {
    const bytes = reader.readAsArrayBuffer(this.files[id].slice(offset, offset + out.length))
    out.set(new Uint8Array(bytes))
    return bytes.byteLength
  },
  write(path, bytes) { writes.push([path, bytes]) },
  remove(path) { writes.push([path, null]) },
}
const request = r => new Promise((resolve, reject) => {
  r.onsuccess = () => resolve(r.result)
  r.onerror = () => reject(r.error)
})
try {
  const dbOpen = indexedDB.open('musica-test', 1)
  dbOpen.onupgradeneeded = () => dbOpen.result.createObjectStore('files')
  const db = await request(dbOpen)
  const opfs = location.hash.endsWith('-opfs')
    ? await (await navigator.storage.getDirectory()).getDirectoryHandle('trial', {create:true})
    : null
  const receipts = []
  const attempts = []
  let failNext = false
  host.commitFile = async (name, bytes) => {
    attempts.push(name)
    console.log('commit', name, bytes.length)
    if (failNext) {failNext = false; return false}
    if (opfs) {
      const handle = await opfs.getFileHandle(name.split('/').at(-1), {create:true})
      const stream = await handle.createWritable()
      await stream.write(bytes)
      await stream.close()
      receipts.push(name)
      return true
    }
    const tx = db.transaction('files','readwrite')
    tx.objectStore('files').put(bytes, name)
    await new Promise((resolve,reject) => {tx.oncomplete=resolve;tx.onabort=reject})
    receipts.push(name)
    return true
  }
  const m = await openModule()
  console.log(opfs ? 'OPFS' : 'IndexedDB')
  const ctx = canvas.getContext('2d', {willReadFrequently:true})
  const lit = () => {
    const p = ctx.getImageData(0,0,1280,720).data
    let n = 0
    for(let i=0;i<p.length;i+=4) if(p[i]) n++
    return n
  }
  for(let pass=0;pass<2;pass++){
    host.settings = pass ? {translate_dialogue:true} : {text_shadow:false}
    host.saves.clear()
    if (opfs) {
      for await (const [name, handle] of opfs.entries()) {
        host.saves.set('save/musica/'+name,new Uint8Array(await (await handle.getFile()).arrayBuffer()))
      }
    }
    const keys = await request(db.transaction('files').objectStore('files').getAllKeys())
    for(const key of keys) host.saves.set(key,await request(db.transaction('files').objectStore('files').get(key)))
    if(pass){
      const progress=JSON.parse(new TextDecoder().decode(host.saves.get('save/musica/progress-v1.json')))
      check(progress.configuration.text_shadow===false)
      check(progress.viewed.includes('bg.png') && progress.globals.route===9)
      console.log('restored gallery entry and global', progress.viewed, progress.globals.route)
    }
    const s=m.openPortableSession(host,{audio:true,userFiles:['save/musica/']})
    check(s.menuActions().some(item=>item.control===0x1001 && item.label==='Quick save'))
    check(!s.menuActions().some(item=>[0x1003,0x1004,0x1008].includes(item.control)))
    let audible=0,time=0,epoch,played=0
    async function step(n=12) {
      for(let i=0;i<n;i++){
        s.step(time+=16)
        const block=new Float32Array(1536)
        const receipt=m.renderAudio(block)
        if(block.some(v=>Math.abs(v)>0.00001)) audible++
        if(receipt){
          if(epoch!==receipt.epoch){epoch=receipt.epoch;played=0}
          m.acknowledgeAudio(epoch,played+=receipt.frames)
        }
        await new Promise(r=>setTimeout(r,4))
      }
    }
    async function key(code) {
      s.input(4,0,0,code)
      await step()
      s.input(5,0,0,code)
      await step(3)
    }
    await step()
    const pixel=Array.from(ctx.getImageData(10,10,1,1).data)
    console.log('initial',lit(),pixel)
    check(pixel.join(',')==='0,51,102,255')
    check(lit()===1962)
    s.pause(1); await step(2); s.pause(0); await step()
    await key(13)
    console.log('choice',lit())
    check(lit()===1014)
    if(pass) await key(40)
    await key(13)
    console.log('branch',lit(),'nonzero',audible,'played',played)
    check(audible>0 && lit()===(pass?1234:1420))
    if(!pass){
      s.control(0x1001)
      await step(28)
      console.log('saved',JSON.stringify(receipts))
      check(receipts.slice(-3).join(',')==='save/musica/1.png,save/musica/1.sav,save/musica/sysparams.txt')
    } else {
      s.control(0x1002)
      await step()
      console.log('restored',lit())
      check(lit()===1420)
    }
    s.free()
  }
  // Fail an automatic PNG and observe the receipt on the following turn.
  host.settings.translate_dialogue = false
  const before=attempts.length
  failNext=true
  const options={audio:true,userFiles:['save/musica/']}
  const failed=m.openPortableSession(host,options)
  for(let t=0;t<12;t++) failed.step(t*16)
  failed.input(4,0,0,13)
  failed.step(200)
  await new Promise(r=>setTimeout(r,20))
  let rejected=false
  try {failed.step(216)} catch {rejected=true}
  failed.free()
  check(rejected && attempts.length===before+1 && attempts.at(-1)==='save/musica/0.png')
  console.log('rejected PNG blocked SAV')
  // Closing within the same JS task cancels before commitFile is dispatched.
  const cancelled=m.openPortableSession(host,options)
  for(let t=0;t<12;t++) cancelled.step(t*16)
  cancelled.input(4,0,0,13)
  cancelled.step(200)
  cancelled.free()
  await new Promise(r=>setTimeout(r,20))
  check(attempts.length===before+1)
  console.log('close before dispatch issued no write')
  const project = {...host, saves:new Map(), asyncText:false, commitFile:undefined,
    paths:['scr/Start.SC','scr/INTRO.sc','bg/picture.ani'],
    files:[new File(['.include intro.sc\r\n.end\r\n'],'Start.SC')]}
  for(const ext of ['ani','sqz']){
    project.paths[2]='bg/picture.'+ext
    project.files[1]=new File(['.stage * Picture.'+ext+' 0 0\r\n.message 1  Guide Frame\r\n'],'INTRO.sc')
    project.files[2]=await nativePicture(ext)
    const session=m.openPortableSession(project,options)
    try {
      for(let i=0;i<12;i++)session.step(i*16)
      const rgba=Array.from(ctx.getImageData(4,4,1,1).data)
      console.log('native image',ext,rgba)
      check(rgba.join(',')==='224,96,32,255')
    } finally { session.free() }
  }
  // The included script uses the same size checks as the entry script.
  for (const size of [0, 16 * 1024 * 1024 + 1]) {
    const files = [project.files[0], new File([new Uint8Array(size)], 'INTRO.sc')]
    let failure = ''
    try {
      m.openPortableSession({...project, paths:project.paths.slice(0,2), files}, options).free()
    } catch(e) { failure = String(e) }
    console.log('invalid include', size, failure)
    check(failure.includes('asset size is outside the supported bound'))
  }
  let missing=false
  try {m.openPortableSession({...project,paths:project.paths.slice(1),files:project.files.slice(1)},options).free()}
  catch(e){console.log('missing entry',String(e));missing=String(e).includes('scr/start.sc')}
  check(missing)
  check(writes.length===0)
  db.close()
  postMessage('PASS')
} catch(e){postMessage(String(e.stack||e))}
