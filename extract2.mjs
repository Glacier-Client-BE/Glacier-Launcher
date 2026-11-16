import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';

function extractBundle(html) {
  const m = html.match(/<script type="__bundler\/manifest">([\s\S]*?)<\/script>/);
  if (!m) return null;
  const t = html.match(/<script type="__bundler\/template">([\s\S]*?)<\/script>/);
  const p = html.match(/<script type="__bundler\/page_order">([\s\S]*?)<\/script>/);
  const manifest = JSON.parse(m[1]);
  const template = JSON.parse(t[1]);
  const pageOrder = p ? JSON.parse(p[1]) : [];
  const pageSet = new Set(pageOrder);
  const pages = {};
  const assets = {};
  for (const [uuid, entry] of Object.entries(manifest)) {
    let buf = Buffer.from(entry.data, 'base64');
    if (entry.compressed) buf = zlib.gunzipSync(buf);
    if (pageSet.has(uuid)) pages[uuid] = buf.toString('utf8');
    else assets[uuid] = { mime: entry.mime, buf };
  }
  return { template, pageOrder, pages, assets };
}

function subst(template, assets) {
  let out = template;
  for (const [uuid, a] of Object.entries(assets)) out = out.split(uuid).join(`/__asset/${uuid}`);
  return out;
}

const files = process.argv.slice(2);
for (const file of files) {
  const html = fs.readFileSync(file, 'utf8');
  const base = path.basename(file, '.html').replace(/\s+/g, '-');
  const outDir = path.join('design-pages', base);
  fs.mkdirSync(outDir, { recursive: true });
  const root = extractBundle(html);
  const names = JSON.parse(fs.readFileSync(path.join('design-extract', base, 'manifest.json'), 'utf8'));
  let n = 0;
  for (const uuid of root.pageOrder) {
    const inner = root.pages[uuid];
    const bundle = extractBundle(inner);
    let label = names.assetMap[uuid].replace('page-', '').replace('.html', '');
    if (!bundle) {
      fs.writeFileSync(path.join(outDir, `raw-${label}.html`), inner);
      console.log('raw', label);
      continue;
    }
    // inner bundle: template with its own assets; write everything
    for (const [au, a] of Object.entries(bundle.assets)) {
      const ext = (a.mime.split('/')[1] || 'bin').replace(/[^a-z0-9]/gi, '');
      fs.writeFileSync(path.join(outDir, `asset-${au.slice(0, 8)}.${ext}`), a.buf);
    }
    let tpl = bundle.template;
    for (const [au, a] of Object.entries(bundle.assets)) tpl = tpl.split(au).join(`./asset-${au.slice(0, 8)}.${(a.mime.split('/')[1] || 'bin').replace(/[^a-z0-9]/gi, '')}`);
    fs.writeFileSync(path.join(outDir, `page-${label}.html`), tpl);
    n++;
    console.log('page', label, 'assets', Object.keys(bundle.assets).length, 'len', tpl.length);
  }
  console.log(base, '->', n, 'pages');
}
