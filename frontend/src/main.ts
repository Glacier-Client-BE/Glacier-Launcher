import { mount } from 'svelte'
import './icons'
import './app.css'
import './styles/java.css'
import './styles/shell.css'
import './styles/cover.css'
import './styles/revamp.css'
import './interop.js'
import App from './App.svelte'
import { installTooltips } from './lib/tooltip'

installTooltips()

const app = mount(App, {
  target: document.getElementById('root')!,
})

export default app
