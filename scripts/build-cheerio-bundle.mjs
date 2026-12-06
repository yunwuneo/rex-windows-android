#!/usr/bin/env node
/**
 * Reproducible build script for `crates/rex-core/resources/cheerio.bundle.js`.
 *
 * Bundles MIT-licensed `cheerio@1.2.0` (`dist/browser/index.js`) as a classic IIFE
 * exposing `globalThis.cheerio = { load, contains, merge }` with zero Node or DOM
 * globals required (compatible with QuickJS / RexScript v0.0.6).
 *
 * Note: `entities` inside Cheerio uses `atob` (falling back to `Buffer.from`) to unpack
 * its compact HTML entity trie. We provide a strictly IIFE-local `atob` helper via
 * esbuild banner/wrapper so `globalThis.atob` and `globalThis.Buffer` remain `undefined`
 * in the RexScript global environment per `docs/specs/02-rexscript-runtime.md` §3.4.
 */
import { build } from "esbuild";
import {
  copyFileSync,
  mkdirSync,
  readFileSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const rootDir = resolve(__dirname, "..");
const outDir = resolve(rootDir, "crates", "rex-core", "resources");
const outFile = resolve(outDir, "cheerio.bundle.js");
const licenseOut = resolve(rootDir, "src-tauri", "resources", "cheerio.LICENSE.txt");

mkdirSync(outDir, { recursive: true });

const pkgPath = resolve(rootDir, "node_modules", "cheerio", "package.json");
const pkg = JSON.parse(readFileSync(pkgPath, "utf8"));
const browserEntry = resolve(
  rootDir,
  "node_modules",
  "cheerio",
  "dist",
  "browser",
  "index.js",
);

const result = await build({
  stdin: {
    contents: `
import * as cheerioExports from ${JSON.stringify(browserEntry)};
var g = typeof globalThis !== "undefined" ? globalThis : this;
g.cheerio = {
  load: cheerioExports.load,
  contains: cheerioExports.contains,
  merge: cheerioExports.merge,
};
`,
    resolveDir: rootDir,
    sourcefile: "cheerio-entry.js",
  },
  bundle: true,
  format: "iife",
  platform: "neutral",
  mainFields: ["browser", "module", "main"],
  conditions: ["browser", "import", "default"],
  target: ["es2020"],
  minify: true,
  legalComments: "none",
  write: false,
});

const bundledBody = result.outputFiles[0].text;

// Wrap with an IIFE-scoped pure-JS `atob` helper (never attached to globalThis, zero regex overhead).
const finalSource = [
  `/* Cheerio ${pkg.version} (MIT) - bundled for RexScript QuickJS runtime via scripts/build-cheerio-bundle.mjs */`,
  `(function(){`,
  `var _b64="ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";`,
  `var _lut=new Int16Array(128);`,
  `for(var _i=0;_i<128;_i++)_lut[_i]=-1;`,
  `for(var _j=0;_j<64;_j++)_lut[_b64.charCodeAt(_j)]=_j;`,
  `function atob(input){`,
  `var s=String(input),len=s.length,chunks=[],buf="",i=0,q=[];`,
  `for(i=0;i<len;i++){`,
  `var ch=s.charCodeAt(i);`,
  `if(ch<=32)continue;`,
  `if(ch===61){q.push(-1);continue;}`,
  `var v=ch<128?_lut[ch]:-1;`,
  `if(v>=0)q.push(v);`,
  `if(q.length===4){`,
  `var c1=q[0],c2=q[1],c3=q[2],c4=q[3];q.length=0;`,
  `buf+=String.fromCharCode((c1<<2)|(c2>>4));`,
  `if(c3>=0)buf+=String.fromCharCode(((c2&15)<<4)|(c3>>2));`,
  `if(c4>=0)buf+=String.fromCharCode(((c3&3)<<6)|c4);`,
  `if(buf.length>=4096){chunks.push(buf);buf="";}`,
  `}`,
  `}`,
  `if(q.length>=2){`,
  `var a1=q[0],a2=q[1],a3=q.length>2?q[2]:-1;`,
  `buf+=String.fromCharCode((a1<<2)|(a2>>4));`,
  `if(a3>=0)buf+=String.fromCharCode(((a2&15)<<4)|(a3>>2));`,
  `}`,
  `if(buf.length)chunks.push(buf);`,
  `return chunks.join("");`,
  `}`,
  bundledBody,
  `})();`,
  ``,
].join("\n");

writeFileSync(outFile, finalSource, "utf8");

const licenseSrc = resolve(rootDir, "node_modules", "cheerio", "LICENSE");
copyFileSync(licenseSrc, licenseOut);

const sizeKb = (statSync(outFile).size / 1024).toFixed(1);
console.log(
  `Built ${outFile} (${sizeKb} KiB) from cheerio@${pkg.version} and copied LICENSE.`,
);
