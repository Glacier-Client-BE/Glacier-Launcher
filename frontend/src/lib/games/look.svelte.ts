/** How the home of a game looks on this PC: which time of day, and whether it turns. */
export type Mood = 'auto' | string

const KEY = 'glacier.games.look'

function read(): { mood: Mood; turn: boolean | null; music: boolean } {
  const fallback = { mood: '', turn: null, music: false }
  try {
    return { ...fallback, ...JSON.parse(localStorage.getItem(KEY) ?? '{}') }
  } catch {
    return fallback
  }
}

export const look = $state(read())

/** The player's own choice, else what Windows and the launcher say about motion. */
export function turns(): boolean {
  return look.turn ?? !(matchMedia('(prefers-reduced-motion: reduce)').matches || !!document.querySelector('.no-animations'))
}

export function saveLook(change: Partial<typeof look>) {
  Object.assign(look, change)
  try {
    localStorage.setItem(KEY, JSON.stringify(look))
  } catch {
    /* lasts until the launcher closes */
  }
}

/** The pictures to show now. */
export function moodNow(moods: string[], usual: string): string {
  let mood = look.mood || usual
  if (mood === 'auto') {
    const h = new Date().getHours()
    mood = h >= 9 && h < 17 ? 'day' : (h >= 7 && h < 9) || (h >= 17 && h < 20) ? 'dusk' : 'night'
  }
  return moods.includes(mood) ? mood : usual
}
