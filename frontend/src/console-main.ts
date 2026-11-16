import { mount } from 'svelte'
import './icons'
import GameConsoleApp from './GameConsoleApp.svelte'
import { installTooltips } from './lib/tooltip'

installTooltips()

const app = mount(GameConsoleApp, {
  target: document.getElementById('root')!,
})

export default app
