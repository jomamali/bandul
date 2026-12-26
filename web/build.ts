import { spawnSync } from "node:child_process";
import { copyFileSync, cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import ts from "typescript";
import { compile, preprocess } from "svelte/compiler";
import { render } from "svelte/server";

const webDir = dirname(fileURLToPath(import.meta.url));
const rootDir = resolve(webDir, "..");
const distDir = join(webDir, "dist");
const tmpDir = join(webDir, ".ssr-tmp");

// 1. Build the Macroquad wasm game.
const cargo = spawnSync(
  "cargo",
  ["build", "--release", "--target", "wasm32-unknown-unknown", "-p", "experiment"],
  { cwd: rootDir, stdio: "inherit" },
);
if (cargo.status !== 0) process.exit(cargo.status ?? 1);

// 2. Assemble static runtime files.
rmSync(distDir, { recursive: true, force: true });
mkdirSync(distDir, { recursive: true });
copyFileSync(join(webDir, "public/mq_js_bundle.js"), join(distDir, "mq_js_bundle.js"));
copyFileSync(
  join(rootDir, "target/wasm32-unknown-unknown/release/experiment.wasm"),
  join(distDir, "experiment.wasm"),
);
cpSync(join(rootDir, "experiment/assets"), join(distDir, "assets"), { recursive: true });

// 3. Transpile the browser boot script.
const bootJs = ts.transpileModule(readFileSync(join(webDir, "src/boot.ts"), "utf8"), {
  compilerOptions: {
    target: ts.ScriptTarget.ES2022,
    module: ts.ModuleKind.None,
    removeComments: true,
  },
}).outputText;
writeFileSync(join(distDir, "boot.js"), bootJs);

// 4. Render App.svelte to static HTML at build time (SSR-only, no hydration).
const appPath = join(webDir, "src/App.svelte");
const preprocessed = await preprocess(
  readFileSync(appPath, "utf8"),
  {
    script: ({ content, attributes }) => {
      if (attributes.lang !== "ts") return;
      return {
        code: ts.transpileModule(content, {
          compilerOptions: {
            target: ts.ScriptTarget.ES2022,
            module: ts.ModuleKind.ESNext,
            verbatimModuleSyntax: true,
          },
        }).outputText,
      };
    },
  },
  { filename: appPath },
);
const compiled = compile(preprocessed.code, { filename: appPath, generate: "server" });

mkdirSync(tmpDir, { recursive: true });
const compiledPath = join(tmpDir, "App.server.js");
writeFileSync(compiledPath, compiled.js.code);
let body: string;
try {
  const mod = await import(`${pathToFileURL(compiledPath).href}?t=${Date.now()}`);
  body = render(mod.default).body;
} finally {
  rmSync(tmpDir, { recursive: true, force: true });
}

const css = readFileSync(join(webDir, "src/app.css"), "utf8");
const html = `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0, maximum-scale=1.0, user-scalable=no" />
  <title>Lagrangian Double Pendulum</title>
  <style>
${css}  </style>
</head>
<body>
  <div id="app">${body}</div>
  <script src="boot.js"></script>
</body>
</html>
`;
writeFileSync(join(distDir, "index.html"), html);
console.log(`Built static SSR site -> ${distDir}`);
