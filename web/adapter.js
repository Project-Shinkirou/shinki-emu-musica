export function open(module, query, host) {
  if (host.audioClock !== 1 || host.sampleRate !== 48000)
    throw new Error('Musica requires 48 kHz audio consumption feedback')
  // Manager advertises async text even when no provider is available.
  // Only start replacement requests when the player enables translation.
  const asyncText = host.asyncText && host.settings?.translate_dialogue === true
  return module.openPortableSession({...host, asyncText}, {
    userFiles: ['save/musica/'],
    audio: true,
  })
}
