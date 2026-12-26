export function open(module, query, host) {
  if (host.audioClock !== 1 || host.sampleRate !== 48000)
    throw new Error('Musica requires 48 kHz audio consumption feedback')
  return module.openPortableSession(host, {
    userFiles: ['save/musica/'],
    audio: true,
  })
}
