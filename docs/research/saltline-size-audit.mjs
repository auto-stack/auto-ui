// Static accounting only. Never evaluate the supplied page or request its fonts.
// Minifier identifiers below are specific to the mirror described in saltline-age-3d.md.
import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { gzipSync } from "node:zlib";

const page = readFileSync(process.argv[2] ?? "D:/github/saltline-fable-5.2/index.html");
const html = page.toString("utf8");
function at(marker, from = 0) {
  const i = html.indexOf(marker, from);
  if (i < 0) throw new Error("Unexpected build, missing marker " + marker);
  return i;
}
const start = at("(()=>{var _M=Object.defineProperty");
const split = at("var oi={min:", start);
const end = at("</script>", split);
const setStart = at("var c3={asphalt:", split);
const sets = html.slice(setStart, at("},cA=[", setStart));
const recipes = [...sets.matchAll(/(\w+):\{fn:"(\w+)",size:([\d.]+),tile:([^}]+)}/g)];
const namedStart = at("l1={asphalt:Nt(", setStart);
const named = html.slice(namedStart, at("}}", namedStart) + 2);
const game = html.slice(split, end);
const bytes = (a, b) => Buffer.byteLength(html.slice(a, b));
const layout = {};
for (const budget of [1024, 2048]) {
  const histogram = {};
  let pixels = 0;
  for (const [, , , factor, options] of recipes) {
    const side = options.includes("hero:!0") && budget === 2048 ? 2048 : Math.round(1024 * Number(factor));
    histogram[side] = (histogram[side] ?? 0) + 1;
    pixels += side ** 2;
  }
  layout[budget] = {histogram, estimatedMiBIfAllBaked: +(pixels * 4 * 3 * 1.34 / 2 ** 20).toFixed(2)};
}
console.log(JSON.stringify({
  sha256: createHash("sha256").update(page).digest("hex"),
  totalBytes: page.length,
  simulatedGzip9Bytes: gzipSync(page, {level: 9}).length,
  approximateLibraryPrefixBytes: bytes(start, split),
  gameScriptBytes: bytes(split, end),
  remainderBytes: page.length - bytes(start, end),
  recipeCount: recipes.length,
  uniqueFunctions: new Set(recipes.map(m => m[2])).size,
  namedMaterialCount: [...named.matchAll(/\w+:(Nt|Xa)\(/g)].length,
  layout,
  possibleExternalAssetTokens: game.match(/\.glb\b|\.gltf\b|\.fbx\b|\.png\b|\.jpe?g\b|\.webp\b|\.ktx2\b|;base64,|\bfetch\s*\(/ig) ?? [],
}, null, 2));
