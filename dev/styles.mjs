// Photographs the generator's six styles, to look at them after a change of src/core/overlay_styles.css, and draws
// the small pictures of the generator's list (assets/styles) when asked. The pages come from a test, once:
//   STYLES_OUT=target/styles cargo test write_the_styles -- --ignored
//   node dev/styles.mjs target/styles target/styles-shots [filter]      transparent PNGs, with the CSS as it is now
//   node dev/styles.mjs target/styles assets/styles --list              the list's pictures (needs ImageMagick)
import http from "node:http"; import { readFileSync, existsSync, writeFileSync, mkdtempSync, rmSync, readdirSync, mkdirSync } from "node:fs"; import { spawn, execFileSync } from "node:child_process"; import { tmpdir } from "node:os";
const [,, src, out, arg = ""] = process.argv, list_only = arg === "--list", filter = list_only ? "-starting$" : arg, A = new URL("../", import.meta.url).pathname, sleep = ms => new Promise(r => setTimeout(r, ms));
mkdirSync(out, { recursive: true });
const live = readFileSync(A + "src/core/overlay_styles.css", "utf8");
const pal = {}; for (const m of readFileSync(A + "src/core/overlay_templates.rs", "utf8").matchAll(/Preset::(\w+) => \["(#\w+)", "(#\w+)", "(#\w+)", "(#\w+)", "(#\w+)"\]/g)) pal[m[1].toLowerCase()] = m.slice(2);
const fonts = readFileSync(A + "src/core/fonts.rs", "utf8"); let face = "";
for (const m of fonts.matchAll(/font!\("([^"]+)", "([^"]+)", "([^"]+)", "[^"]+"(, italic)?\)/g)) face += `@font-face{font-family:"${m[1]}";src:url(/f/${m[2]}.woff2);font-weight:${m[3]};font-style:${m[4] ? "italic" : "normal"}}`;
const mock = (about, id) => { const s = { ...about.settings }, p = pal[id.split("-")[0]]; ["primaryColor", "accentColor", "backgroundColor", "surfaceColor", "textColor"].forEach((k, i) => s[k] = p[i]); if (s.frameLabel) s.frameLabel = "Ana Plays";
return `<style>${face}</style><script>window.streamerz={settings:${JSON.stringify(s)},preview:true,testing:true,onSettings(f){f(this.settings)},control(){},on(){},set(){},alerts(){},position:s=>s.positionMs,logo:b=>"/i/"+b+".svg",
song(f){f({title:"Garota de Ipanema",artist:"Tom Jobim",playing:true,durationMs:200000,positionMs:84000})},
chat(f){[["bia.live","boaa, chegueei","twitch"],["Leo Martins","qual jogo hoje?","youtube"],["ana_plays","esse overlay tá lindo demais, quem fez?","kick"],["duda","oi gente!! acabei de chegar do trabalho e já vim direto pra cá","twitch"],["River","salve salve","tiktok"]].forEach(x=>f({user:x[0],text:x[1],platform:x[2]}))}}</script>`; };
const type = { css: "text/css", js: "text/javascript", html: "text/html; charset=utf-8", svg: "image/svg+xml" };
const srv = http.createServer((q, a) => { const p = decodeURIComponent(q.url.split("?")[0]).slice(1); let f = p.startsWith("f/") ? A + "assets/overlays/fonts/" + p.slice(2) : p.startsWith("i/") ? A + "assets/icons/" + p.slice(2) : src + "/" + p;
  if (!existsSync(f)) { a.writeHead(404); return a.end(); } let d = readFileSync(f); const id = p.split("/")[0];
  if (p.endsWith(".html")) d = d.toString().replace("<head>", "<head>" + mock(JSON.parse(readFileSync(src + "/" + id + "/about.json")), id));
  if (p.endsWith("style.css")) d = d.toString().split("* { box-sizing")[0] + live;
  a.writeHead(200, { "content-type": type[f.split(".").pop()] || "application/octet-stream" }); a.end(d); }).listen(0, "127.0.0.1"); await new Promise(r => srv.once("listening", r));
const base = `http://127.0.0.1:${srv.address().port}/`, dir = mkdtempSync(tmpdir() + "/look-"), port = 9400 + Math.floor(Math.random() * 400);
const chrome = spawn("chromium", ["--headless=new", "--hide-scrollbars", "--remote-debugging-port=" + port, "--user-data-dir=" + dir, "about:blank"], { stdio: "ignore" });
for (let i = 0; i < 60; i++) { try { await fetch(`http://127.0.0.1:${port}/json`); break; } catch { await sleep(150); } }
async function one(id) { const about = JSON.parse(readFileSync(`${src}/${id}/about.json`)), t = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: "PUT" })).json(), ws = new WebSocket(t.webSocketDebuggerUrl); await new Promise(r => ws.onopen = r); let k = 0; const w = {};
  ws.onmessage = m => { const d = JSON.parse(m.data); if (d.id) w[d.id]?.(d); if (d.method === "Runtime.exceptionThrown") console.log(id, "ERROR", d.params.exceptionDetails.exception?.description?.slice(0, 300)); };
  const cmd = (method, params = {}) => new Promise(r => { w[++k] = r; ws.send(JSON.stringify({ id: k, method, params })); });
  await cmd("Runtime.enable"); await cmd("Page.enable"); await cmd("Emulation.setFocusEmulationEnabled", { enabled: true });
  await cmd("Emulation.setDeviceMetricsOverride", { width: about.width, height: about.height, deviceScaleFactor: 1, mobile: false });
  await cmd("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
  await cmd("Page.navigate", { url: base + id + "/index.html" }); await sleep(1500);
  const s = await cmd("Page.captureScreenshot"); writeFileSync(`${out}/${id}.png`, Buffer.from(s.result.data, "base64")); ws.close(); await fetch(`http://127.0.0.1:${port}/json/close/${t.id}`); }
const list = readdirSync(src).filter(id => new RegExp(filter).test(id)); await Promise.all(Array.from({ length: 5 }, async () => { while (list.length) await one(list.shift()); }));
chrome.kill(); srv.close(); await sleep(300); try { rmSync(dir, { recursive: true, force: true }); } catch {}
if (list_only) for (const id of readdirSync(out).filter(f => f.endsWith("-starting.png"))) {
  execFileSync("magick", [out + "/" + id, "-resize", "312x", "-colors", "128", "-strip", out + "/" + id.replace("-starting", "")]);
  rmSync(out + "/" + id);
}
