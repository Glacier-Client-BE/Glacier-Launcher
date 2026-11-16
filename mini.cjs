const { compile } = require('./frontend/node_modules/svelte/src/compiler/index.js');
const cases = {
  minimal: `{#if a}
  <div class="home-grid">
    <div class="home-main">
      <h1>x</h1>
      <section class="c">
        <div class="l"></div>
        <div class="r">
          {#if b}
            {#if c}
              {@const x = 1}
              <C p={x} />
            {/if}
            {#if d}
              <C />
            {/if}
          {/if}
          <p>status</p>
        </div>
      </section>
    </div>
  </div>
{/if}`,
  noConst: `{#if a}
  <div>
    <div>
      <section>
        <div></div>
        <div>
          {#if b}
            {#if c}<C p={1} />{/if}
            {#if d}<C />{/if}
          {/if}
          <p>status</p>
        </div>
      </section>
    </div>
  </div>
{/if}`,
};
for (const [k, v] of Object.entries(cases)) {
  try { compile(v, { filename: 'T.svelte', generate: 'client' }); console.log('OK  ', k); }
  catch (e) { console.log('FAIL', k, e.message.split('\n')[0], e.start && e.start.line); }
}
