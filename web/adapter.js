// Mount only the files granted by the browser. MEMFS holds metadata while
// reads go directly to the host in bounded chunks, including PAZ seeks.
function mountGame(fs, host) {
  fs.mkdirTree('/game')
  fs.mount(fs.filesystems.MEMFS, {}, '/game')
  const unmount = () => fs.unmount('/game')
  try {
    host.paths.forEach((name, id) => {
      if (name.toLowerCase().startsWith('save/musica/')) return
      if (/[\\:\0]/.test(name) ||
          name.split('/').some(part => !part || part === '.' || part === '..'))
        throw new Error('Invalid Musica game path')
      const {size} = host.files[id]
      if (!Number.isSafeInteger(size) || size < 0)
        throw new Error('Invalid Musica file size')
      const path = '/game/' + name
      fs.mkdirTree(path.slice(0, path.lastIndexOf('/')))
      const node = fs.create(path, 0o444)
      node.usedBytes = size
      node.stream_ops = {
        llseek: node.stream_ops.llseek,
        read(_stream, dst, offset, length, position) {
          let done = 0
          while (done < length && position + done < size) {
            const count = Math.min(length - done, size - position - done, 1 << 20)
            const bytes = dst.subarray(offset + done, offset + done + count)
            let read
            try {
              read = host.readAt(id, position + done, bytes)
            } catch {
              throw new fs.ErrnoError(29) // Emscripten EIO
            }
            if (!Number.isInteger(read) || read <= 0 || read > count)
              throw new fs.ErrnoError(29)
            done += read
          }
          return done
        },
      }
    })
    return unmount
  } catch (error) {
    unmount()
    throw error
  }
}

export function open(module, query, host) {
  if (host.audioClock !== 1 || host.sampleRate !== 48000)
    throw new Error('Musica requires 48 kHz audio consumption feedback')
  // Manager advertises async text even when no provider is available.
  // Only start replacement requests when the player enables translation.
  const asyncText = host.asyncText && host.settings?.translate_dialogue === true
  const runtime = module.instance()
  if (runtime.activeSession) throw new Error('Session already open')
  const unmount = host.paths.includes('key.toml') ? mountGame(runtime.FS, host) : undefined
  let session
  let mounted = Boolean(unmount)
  const release = () => {
    if (!mounted) return
    mounted = false
    unmount()
  }
  try {
    session = module.openPortableSession({...host, asyncText}, {
      userFiles: ['save/musica/'],
      boolSettings: ['text_shadow', 'bgm_muted'],
      audio: true,
    })
  } catch (error) {
    release()
    throw error
  }
  for (const method of ['requestClose', 'free']) {
    const close = session[method]
    session[method] = () => {
      try { return close() } finally { release() }
    }
  }
  // The Web UI may lack CJK fonts. Omit native save cards and settings
  // until those stores are available in the browser.
  const labels = new Map([
    [0x1001, 'Quick save'], [0x1002, 'Quick load'],
    [0x1005, 'Auto'], [0x1006, 'Skip'], [0x1007, 'Backlog'],
  ])
  const actions = session.menuActions().filter(item => labels.has(item.control))
    .map(item => ({...item, label: labels.get(item.control)}))
  session.menuActions = () => actions
  return session
}
