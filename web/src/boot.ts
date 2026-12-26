type WasmExports = {
  game_state?: () => number;
  game_swing_count?: () => number;
  set_running?: (running: number) => void;
};

// Global function defined by the classic script mq_js_bundle.js.
declare const load: (wasmPath: string) => void;

function wasm(): WasmExports | undefined {
  return (globalThis as { wasm_exports?: WasmExports }).wasm_exports;
}

// Mirrors PlayState in experiment/src/game.rs.
const PlayState = {
  Setup: 0,
  Stopped: 1,
  Running: 2,
  read(): 0 | 1 | 2 {
    const raw = wasm()?.game_state?.();
    return raw === PlayState.Stopped || raw === PlayState.Running
      ? raw
      : PlayState.Setup;
  },
} as const;
type PlayState = (typeof PlayState)["Setup" | "Stopped" | "Running"];

// Mirrors the swing count shared from game.rs.
const SwingCount = {
  read(): number {
    return wasm()?.game_swing_count?.() ?? 0;
  },
};

function start(): void {
  const wasmPath = "experiment.wasm";
  const statusEl = document.getElementById("status");
  const canvas = document.getElementById("glcanvas") as HTMLCanvasElement | null;
  const toggleButton = document.getElementById("toggle-run") as HTMLButtonElement | null;

  function syncToggle(): void {
    if (!toggleButton) return;
    const state = PlayState.read();
    const running = state === PlayState.Running;
    toggleButton.disabled = state === PlayState.Setup;
    toggleButton.textContent = running ? "Stop" : "Start";
    toggleButton.setAttribute("aria-pressed", String(running));
  }

  toggleButton?.addEventListener("click", () => {
    const api = wasm();
    const state = PlayState.read();
    if (!api?.set_running || state === PlayState.Setup) return;
    api.set_running(state === PlayState.Running ? 0 : 1);
    syncToggle();
    canvas?.focus();
  });

  // Keep the button in sync with Space/R handled inside the game loop.
  window.setInterval(syncToggle, 100);
  syncToggle();

  if (statusEl) {
    statusEl.textContent = "Canvas active — click canvas to focus controls (WASD + Space)";
  }

  if (document.getElementById("mq-bundle")) {
    load(wasmPath);
    return;
  }
  const script = document.createElement("script");
  script.id = "mq-bundle";
  script.src = "mq_js_bundle.js";
  script.onload = () => load(wasmPath);
  document.body.appendChild(script);
}

start();
