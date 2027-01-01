// Packs dist/ into one HTML file that plays when opened from disk, without a web server.
// Run it after build.sh: node package.mjs <output.html>
import { readFileSync, writeFileSync } from 'node:fs';
import { gzipSync } from 'node:zlib';

const out = process.argv[2] ?? 'shoot-em-wasm.html';
const read = name => readFileSync(new URL(`dist/${name}`, import.meta.url));
const packed = name => gzipSync(read(name), { level: 9 }).toString('base64');

let page = read('index.html').toString();
function swap(from, to) {
  if (page.split(from).length !== 2) throw new Error(`Expected exactly one ${from} in index.html`);
  page = page.replace(from, () => to);
}
swap('<link rel="stylesheet" href="style.css">', `<style>\n${read('style.css')}</style>`);
// Browsers do not let a page opened from disk load the files next to it, so they travel inside.
swap('<script type="module">', `<script type="text/plain" id="game-js">${packed('game.js')}</script>
<script type="text/plain" id="game-wasm">${packed('game_bg.wasm')}</script>
<script type="module">
function unpack(id, type) {
  const bytes = Uint8Array.from(atob(document.getElementById(id).textContent), c => c.charCodeAt(0));
  return new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip')), { headers: { 'content-type': type } });
}`);
swap("import('./game.js')", "unpack('game-js', 'text/javascript').blob().then(b => import(URL.createObjectURL(b)))");
swap("fetch('./game_bg.wasm')", "unpack('game-wasm', 'application/wasm')");
writeFileSync(out, page);
console.log(`${out}: ${(page.length / 1e6).toFixed(1)} MB`);
