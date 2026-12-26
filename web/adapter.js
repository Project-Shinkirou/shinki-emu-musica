export function open(module, query, host) {
  if (host.audioClock !== 1 || host.sampleRate !== 48000)
    throw new Error('Musica requires 48 kHz audio consumption feedback')
  // Manager advertises async text even when no provider is available.
  // Only start replacement requests when the player enables translation.
  const asyncText = host.asyncText && host.settings?.translate_dialogue === true
  const session = module.openPortableSession({...host, asyncText}, {
    userFiles: ['save/musica/'],
    boolSettings: ['text_shadow', 'bgm_muted'],
    audio: true,
  })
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
