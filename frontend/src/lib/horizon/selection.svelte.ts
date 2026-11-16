/**
 * The Horizon instance the Launch button starts. App.svelte's home, the
 * Versions panel and the Instances panel all read and write this one value,
 * so picking an instance anywhere changes it everywhere. Kept in
 * localStorage so it survives a restart; an empty string means the default.
 */
const KEY = 'glacier.horizon.instance'

function read(): string {
  try {
    return localStorage.getItem(KEY) ?? ''
  } catch {
    return ''
  }
}

let id = $state(read())

export const horizonSelection = {
  get id(): string {
    return id
  },
  set id(value: string) {
    id = value
    try {
      localStorage.setItem(KEY, value)
    } catch {
      // Private window or blocked storage: the choice just lasts for this run.
    }
  },
}
