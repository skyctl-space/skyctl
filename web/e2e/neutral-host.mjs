// Screenshots are committed to a public repository: a script that takes them refuses a server that would show the name of the machine it runs on.
// Start the server with SKYCTL_HOSTNAME=skybox.
export async function requireNeutralHost(base) {
  const box = await fetch(base + '/api/box').then((r) => r.json())
  if (box.hostname !== 'skybox') throw new Error(`start the server with SKYCTL_HOSTNAME=skybox before taking screenshots (it calls this computer "${box.hostname}")`)
}
