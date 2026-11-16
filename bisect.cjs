const fs = require('fs');
const { compile } = require('./frontend/node_modules/svelte/src/compiler/index.js');
const lines = fs.readFileSync('frontend/src/App.svelte', 'utf8').split('\n');
function test(label, cut) {
  const copy = lines.slice();
  // cut = [from,to] 1-based inclusive; replace with nothing
  copy.splice(cut[0] - 1, cut[1] - cut[0] + 1, '<!-- CUT -->');
  try {
    compile(copy.join('\n'), { filename: 'App.svelte', generate: 'client' });
    console.log('OK  ', label);
  } catch (e) {
    console.log('FAIL', label, '->', e.start && e.start.line, e.message.split('\n')[0]);
  }
}
test('cut instance cards 3066-3113', [3066, 3113]);
test('cut btn-row 2798-3064', [2798, 3064]);
test('cut aside 3136-3159', [3136, 3159]);
test('cut recents 3118-3133', [3118, 3133]);
test('cut skin 2785-2795', [2785, 2795]);
