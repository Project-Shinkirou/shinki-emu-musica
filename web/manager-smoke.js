async encoded => {
  const {local} = await import('./catalog.js')
  const {state} = await import('./storage.js')
  const plugin = 'shinki.emu.musica'

  if (new Map(await state('cores-v4-layout1') ?? []).has(plugin))
    throw Error('Refusing to replace an installed Musica core')
  const feed = await (await import('./catalog.js')).latest({url: local})
  if (feed.length !== 1 || feed[0].plugin_id !== plugin ||
      feed[0].version !== '0.0.0-host.1' ||
      !feed[0].runtime.display_name.startsWith('[TEST ONLY]'))
    throw Error('Expected isolated Musica prototype feed')
  await window.shinki('refresh')
  await window.shinki('install', JSON.stringify([plugin, local]))
  const core = new Map(await state('cores-v4-layout1')).get(plugin)
  if (!core || core.source !== local) throw Error('Local ZIP installation failed')
  const paths = Object.keys(encoded)
  const bytes = paths.map(path => Uint8Array.from(atob(encoded[path]), x => x.charCodeAt(0)))
  const files = paths.map((path,i) => new File([bytes[i]], path.split('/').pop()))
  const results = [['installed', core.entry.sha256]]
  for (let run = 0; run < 2; run++) {
    const worker = new Worker('./worker.js', {type: 'module'})
    const channel = new MessageChannel()
    const canvas = new OffscreenCanvas(200, 100)
    let timer, second = false
    try {
      await new Promise((resolve, reject) => {
        timer = setTimeout(() => reject(Error('Worker timeout ' + JSON.stringify(results))), 15000)
        worker.onerror = e => reject(Error(e.message))
        channel.port1.onmessage = ({data}) => {
          if (data.length !== 1024 || !data.every(Number.isFinite))
            return reject(Error('Invalid stereo PCM'))
          results.push(['pcm', data.length, Math.max(...data.map(Math.abs))])
          if (!data.some(v => Math.abs(v) > 0.001)) return reject(Error('Silent PCM'))
          worker.postMessage({type: 'close'})
        }
        worker.onmessage = ({data}) => {
          results.push([data.type, data.message || data.methods])
          if (data.type === 'error') reject(Error(data.message))
          if (data.type === 'started') {
            worker.postMessage({type: 'menu'})
          }
          if (data.type === 'menu') {
            const i = (Math.floor(data.height/2)*data.width + Math.floor(data.width/2))*4
            const rgba = [...data.data.slice(i, i+4)]
            results.push(['rgba', ...rgba])
            const expected = second ? '192,128,64,255' : '64,128,192,255'
            if (rgba.join() !== expected) return reject(Error('Unexpected frame ' + rgba))
            worker.postMessage({type: 'pause', mask: 0})
            if (!second) {
              second = true
              for (const kind of [2,3,4,5])
                worker.postMessage({type: 'input', kind, code: kind > 3 ? 13 : 0, x: 100, y: 50})
              setTimeout(() => worker.postMessage({type: 'menu'}), 250)
              return
            }
            channel.port1.postMessage(512)
          }
          if (data.type === 'closed') resolve()
        }
        worker.postMessage({
          ...core, type: 'start', canvas, width: 200, height: 100,
          display: {period: 0, passes: []}, files, paths,
          saves: [], audioPort: channel.port2, sampleRate: 48000,
        }, [canvas, channel.port2])
      })
    } finally {
      clearTimeout(timer)
      worker.terminate()
      channel.port1.close()
    }
  }
  // Reuse a single instance too. The normal player creates fresh Workers.
  async function checkInstance({core, bytes, files, paths, loader}) {
    const {instantiate} = await import(loader)
    const {module, adapter, query} = await instantiate(core)
    const runtime = module.instance()
    const slot = runtime._malloc(4)
    try {
      const pointer = () => new DataView(runtime.HEAPU8.buffer).getUint32(slot, true)
      if (query(4, slot) !== 0 || !pointer() ||
          new DataView(runtime.HEAPU8.buffer).getUint32(pointer() + 4, true) !== 4 ||
          new DataView(runtime.HEAPU8.buffer).getBigUint64(pointer() + 8, true) !== 0x53484b4900040001n)
        throw Error('ABI v4 query failed')
      if (query(3, slot) !== 1 || pointer()) throw Error('Unexpected ABI v3 acceptance')
    } finally {
      runtime._free(slot)
    }
    const sent = []
    const send = runtime._sendKey
    runtime._sendKey = (...args) => {
      sent.push(args[0])
      return send(...args)
    }
    for (let run = 0; run < 3; run++) {
      const reads = new Set()
      const session = adapter.open(module, query, {
        canvas: new OffscreenCanvas(2, 1), settings: {}, sampleRate: 44100,
        files, paths, saves: [],
        readAt(id, pos, dst) {
          if (pos < 0 || pos + dst.length > bytes[id].length) throw Error('Out of range')
          reads.add(id)
          dst.set(bytes[id].subarray(pos, pos + dst.length))
          return dst.length
        },

      })
      try {
        if (runtime.audioOffset !== 0) throw Error('Leaked audio phase')
        session.step(performance.now())
        for (const kind of [2, 3, 4, 5]) session.input(kind, 1, 0, kind > 3 ? 13 : 0)
        if (sent.splice(0).join() !== '2,3,4,5') throw Error('Missing bridge input')
        session.step(performance.now())
        if (reads.size !== files.length) throw Error('Missing fixture reads')
        const pcm = new Float32Array(1024)
        session.pause(1)
        module.renderAudio(pcm)
        if (pcm.some(v => v !== 0)) throw Error('Pause leaked audio')
        session.pause(0)
        module.renderAudio(pcm)
        if (!pcm.every(Number.isFinite) || !pcm.some(v => Math.abs(v) > 0.001))
          throw Error('Resume failed at 44.1 kHz')
      } finally {
        session.free()
      }
    }
  }
  const script = 'onmessage = e => (' + checkInstance.toString() +
    ')(e.data).then(() => postMessage({ok:true}), error => postMessage({error:String(error)}))'
  const url = URL.createObjectURL(new Blob([script], {type: 'text/javascript'}))
  const check = new Worker(url, {type: 'module'})
  try {
    await new Promise((resolve, reject) => {
      check.onerror = e => reject(Error(e.message))
      check.onmessage = ({data}) => {
        if (data.error) reject(Error(data.error))
        if (data.ok) resolve()
      }
      check.postMessage({core, bytes, files, paths, loader: new URL('./core-loader.js', location.href).href})
    })
  } finally {
    check.terminate()
    URL.revokeObjectURL(url)
  }
  results.push(['instance', 'v4 accepted', 'v3 rejected', 'pointer and key bridge', 'bounded reads', '44.1 kHz pause/resume'])
  // Exercise the browser player as well as the raw Worker message checks.
  const {play, sessionAction} = await import('./player.js')
  const saves = new Map()
  const storage = {saves, persist(path, data) {
    if (data) saves.set(path, data)
    else saves.delete(path)
  }}
  for (let run = 0; run < 2; run++) {
    const events = []
    await play(core, files.map((file,i) => ({file,path:paths[i]})), storage, null, {silent: false}, event => {
      events.push(event)
      if (event === 'started') {
        const canvas = document.getElementById('screen')
        for (const type of ['keydown', 'keyup'])
          canvas.dispatchEvent(new KeyboardEvent(type, {key: 'Enter', code: 'Enter', keyCode: 13, bubbles: true}))
        setTimeout(() => sessionAction('leave'), 250)
      }
    })
    if (events.join() !== 'started,closed') throw Error('Player lifecycle ' + events)
    results.push(['player', ...events])
  }
  return results
}
