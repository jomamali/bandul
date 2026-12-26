<script lang="ts">
  const heading: string = "Comfy-Style Macroquad";
  const loading: string = "Loading WASM...";
</script>

<div class="shell">
  <header>
    <h2>{heading}</h2>
    <p id="status">{loading}</p>
  </header>
  <canvas id="glcanvas" tabindex="1"></canvas>
  <button id="toggle-run" type="button" disabled>Start</button>
</div>
