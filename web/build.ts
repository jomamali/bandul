import { spawnSync } from "node:child_process";
import { copyFileSync, cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import ts from "typescript";
import { compile, preprocess } from "svelte/compiler";
import { render } from "svelte/server";
import { compile as compileMarkdown } from "mdsvex";
import { rewriteChoose, rewriteTypst } from "./src/choose";

const webDir = dirname(fileURLToPath(import.meta.url));
const rootDir = resolve(webDir, "..");
const distDir = join(webDir, "dist");
const tmpDir = join(webDir, ".ssr-tmp");

// 1. Build the Macroquad wasm game.
const cargo = spawnSync(
  "cargo",
  ["build", "--release", "--target", "wasm32-unknown-unknown", "-p", "experiment", "-p", "aljabar"],
  { cwd: rootDir, stdio: "inherit" },
);
if (cargo.status !== 0) process.exit(cargo.status ?? 1);

// 1b. Build the headless aljabar wasm module and bindgen glue.
// const aljabarCargo = spawnSync(
//   "cargo",
//   ["build", "--release", "--target", "wasm32-unknown-unknown", "-p", "aljabar"],
//   { cwd: rootDir, stdio: "inherit" },
// );
// if (aljabarCargo.status !== 0) process.exit(aljabarCargo.status ?? 1);

const aljabarOut = join(webDir, "src/generated/aljabar");
mkdirSync(aljabarOut, { recursive: true });
const bindgen = spawnSync(
  "wasm-bindgen",
  [
    "--target",
    "web",
    "--out-dir",
    aljabarOut,
    join(rootDir, "target/wasm32-unknown-unknown/release/aljabar.wasm"),
  ],
  { cwd: rootDir, stdio: "inherit" },
);
if (bindgen.status !== 0) process.exit(bindgen.status ?? 1);

// 2. Assemble static runtime files.
rmSync(distDir, { recursive: true, force: true });
mkdirSync(distDir, { recursive: true });
copyFileSync(join(webDir, "public/mq_js_bundle.js"), join(distDir, "mq_js_bundle.js"));
copyFileSync(
  join(rootDir, "target/wasm32-unknown-unknown/release/experiment.wasm"),
  join(distDir, "experiment.wasm"),
);
copyFileSync(join(aljabarOut, "aljabar_bg.wasm"), join(distDir, "aljabar_bg.wasm"));
cpSync(join(rootDir, "experiment/assets"), join(distDir, "assets"), { recursive: true });
copyFileSync(
  join(webDir, "node_modules/ruviz/generated/raw/ruviz_web_raw_bg.wasm"),
  join(distDir, "ruviz_web_raw_bg.wasm"),
);

// 3. Bundle the browser boot script and its imports as an ES module.
declare const Bun: {
  build(options: Record<string, unknown>): Promise<{
    success: boolean;
    outputs: Array<{ text(): Promise<string> }>;
    logs: unknown[];
  }>;
};
const debug = process.argv.includes("--debug") || process.env.DEBUG === "1";
const boot = await Bun.build({
  entrypoints: [join(webDir, "src/boot.ts")],
  target: "browser",
  format: "esm",
  define: { __DEBUG__: JSON.stringify(debug) },
  minify: !debug,
});
if (!boot.success || !boot.outputs[0]) {
  console.error(boot.logs);
  process.exit(1);
}
writeFileSync(join(distDir, "boot.js"), await boot.outputs[0].text());

// 4. Render .svx content and App.svelte to static HTML at build time (SSR-only, no hydration).
const tsScript = {
  script: ({ content, attributes }: { content: string; attributes: Record<string, unknown> }) => {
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
};

mkdirSync(tmpDir, { recursive: true });
let seq = 0;

async function renderServer(source: string, filename: string, props?: Record<string, unknown>) {
  const preprocessed = await preprocess(source, tsScript, { filename });
  const compiled = compile(preprocessed.code, { filename, generate: "server" });
  const compiledPath = join(tmpDir, `${++seq}-${filename.split("/").pop()}.server.js`);
  writeFileSync(compiledPath, compiled.js.code);
  try {
    const mod = await import(`${pathToFileURL(compiledPath).href}?t=${Date.now()}`);
    return render(mod.default, props ? { props } : undefined).body;
  } finally {
    rmSync(compiledPath, { force: true });
  }
}

const stepIds = ["briefing", "hypothesis"];
const steps = [];
try {
  for (const id of stepIds) {
    const filename = join(webDir, `content/${id}.svx`);
    const raw = rewriteChoose(readFileSync(filename, "utf8"), filename);
    const md = compileMarkdown(raw, { filename });
    steps.push({
      id,
      title: String(md.metadata?.title ?? id),
      html: await renderServer(md.code, `${id}.svx`),
    });
  }

  const challengePath = join(webDir, "content/aljabar.svx");
  const challengeRaw = rewriteTypst(rewriteChoose(readFileSync(challengePath, "utf8"), challengePath));
  const challengeMd = compileMarkdown(challengeRaw, { filename: challengePath });
  const challenge = await renderServer(challengeMd.code, "aljabar.svx");

  const appPath = join(webDir, "src/App.svelte");
  const body = await renderServer(readFileSync(appPath, "utf8"), appPath, { steps, challenge });

  const css = readFileSync(join(webDir, "src/app.css"), "utf8");
  const html = `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0, viewport-fit=cover" />
  <title>Lagrangian Double Pendulum</title>
  <style>
${css}  </style>
</head>
<body>
  <div id="app">${body}</div>
  <script type="module" src="boot.js"></script>
</body>
</html>
`;
  writeFileSync(join(distDir, "index.html"), html);
  console.log(`Built static SSR site -> ${distDir}`);
} finally {
  rmSync(tmpDir, { recursive: true, force: true });
}
