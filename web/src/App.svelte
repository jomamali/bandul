<script lang="ts">
  type Step = { id: string; title: string; html: string };
  let { steps }: { steps: Step[] } = $props();
  const heading = "Comfy-Style Macroquad";
  const hypothesis = steps.find((s) => s.id === "hypothesis")?.html ?? "";
</script>

<div class="shell">
  <header>
    <h2>{heading}</h2>
    <div id="status">Aku teka: {@html hypothesis}</div>
  </header>
  <canvas id="glcanvas" tabindex="1"></canvas>
  <div class="controls">
    <button id="check-data" type="button">Check data</button>
    <button id="toggle-run" type="button" disabled>Start</button>
  </div>
</div>

<dialog id="intro" open>
  {#each steps as step, i}
    <section class="intro-step" data-step={i} hidden={i !== 0}>
      <h3>{step.title}</h3>
      {@html step.html}
    </section>
  {/each}
  <button id="intro-next" type="button">Next</button>
</dialog>

<dialog id="record-dialog" aria-labelledby="record-title">
  <h1 id="record-title">Record measurement</h1>
  <dl class="record-values">
    <div><dt>Length</dt><dd id="record-length">—</dd></div>
    <div><dt>Release angle</dt><dd id="record-angle">—</dd></div>
    <div><dt>Swings</dt><dd id="record-swings">—</dd></div>
    <div><dt>Time</dt><dd id="record-time">—</dd></div>
    <div><dt>Period</dt><dd id="record-period">—</dd></div>
  </dl>
  <form method="dialog" class="dialog-actions">
    <button type="submit" value="accept" autofocus>Accept</button>
    <button type="submit" value="discard">Discard</button>
  </form>
</dialog>

<dialog id="data-dialog" aria-labelledby="data-title">
  <header class="data-header">
    <h1 id="data-title">Measurements</h1>
    <button id="data-close" type="button">Close</button>
  </header>
  <p id="data-empty">No measurements recorded yet. Accept a run to add one.</p>
  <div
    class="table-wrap"
    role="region"
    aria-labelledby="measurements-caption"
    tabindex="0"
  >
    <table id="measurements-table">
      <caption id="measurements-caption" class="visually-hidden">
        Recorded pendulum measurements
      </caption>
      <thead>
        <tr>
          <th scope="col" data-key="id">
            <button type="button" data-sort="id" aria-description="Sortable">
              Run<span class="sort-icon" aria-hidden="true"></span>
            </button>
          </th>
          <th scope="col" data-key="length">
            <button type="button" data-sort="length" aria-description="Sortable">
              Length (m)<span class="sort-icon" aria-hidden="true"></span>
            </button>
          </th>
          <th scope="col" data-key="angle">
            <button type="button" data-sort="angle" aria-description="Sortable">
              Angle (°)<span class="sort-icon" aria-hidden="true"></span>
            </button>
          </th>
          <th scope="col" data-key="swings">
            <button type="button" data-sort="swings" aria-description="Sortable">
              Swings<span class="sort-icon" aria-hidden="true"></span>
            </button>
          </th>
          <th scope="col" data-key="time">
            <button type="button" data-sort="time" aria-description="Sortable">
              Time (s)<span class="sort-icon" aria-hidden="true"></span>
            </button>
          </th>
          <th scope="col" data-key="period">
            <button type="button" data-sort="period" aria-description="Sortable">
              Period (s)<span class="sort-icon" aria-hidden="true"></span>
            </button>
          </th>
          <th scope="col">Actions</th>
        </tr>
      </thead>
      <tbody id="measurements-body"></tbody>
    </table>
  </div>
  <footer class="data-footer">
    <button id="clear-data" type="button" disabled>Clear all</button>
    <button id="open-analysis" type="button" class="primary">Analysis</button>
  </footer>
</dialog>

<section id="analysis-view" aria-labelledby="analysis-title" hidden>
  <header class="analysis-header">
    <h1 id="analysis-title" tabindex="-1">Analysis</h1>
    <button id="analysis-back" type="button">Back to experiment</button>
  </header>
  <div class="analysis-body">
    <figure class="chart-figure">
      <div class="chart-frame">
        <canvas
          id="analysis-chart"
          role="img"
          aria-label="Scatter plot of period against length with the line y = mx + c"
          hidden
        ></canvas>
        <p id="analysis-message" class="analysis-message">
          No measurements to plot yet.
        </p>
      </div>
      <figcaption>
        Select two plotted points to draw a line through them. The dashed line is y = mx + c.
      </figcaption>
    </figure>

    <div class="line-controls" aria-label="Line controls">
      <div class="axis-controls" aria-label="Axis settings">
        <div class="axis-field">
          <label class="control-label" for="x-axis">X axis</label>
          <select id="x-axis">
            <option value="length" selected>Length</option>
            <option value="angle">Angle</option>
            <option value="swings">Swings</option>
            <option value="time">Time</option>
            <option value="period">Period</option>
          </select>
        </div>
        <div class="counter-field">
          <span id="x-power-label" class="control-label">X power</span>
          <div id="x-power-counter" class="counter">
            <input
              id="x-power-value"
              type="number"
              inputmode="decimal"
              step="0.5"
              min="0.5"
              max="4"
              value="1.00"
              autocomplete="off"
              aria-labelledby="x-power-label"
            />
            <div class="counter-buttons">
              <button id="x-power-up" type="button" aria-label="Increase X power">▲</button>
              <button id="x-power-down" type="button" aria-label="Decrease X power">▼</button>
            </div>
          </div>
        </div>
        <div class="axis-field">
          <label class="control-label" for="y-axis">Y axis</label>
          <select id="y-axis">
            <option value="length">Length</option>
            <option value="angle">Angle</option>
            <option value="swings">Swings</option>
            <option value="time">Time</option>
            <option value="period" selected>Period</option>
          </select>
        </div>
        <div class="counter-field">
          <span id="y-power-label" class="control-label">Y power</span>
          <div id="y-power-counter" class="counter">
            <input
              id="y-power-value"
              type="number"
              inputmode="decimal"
              step="0.5"
              min="0.5"
              max="4"
              value="1.00"
              autocomplete="off"
              aria-labelledby="y-power-label"
            />
            <div class="counter-buttons">
              <button id="y-power-up" type="button" aria-label="Increase Y power">▲</button>
              <button id="y-power-down" type="button" aria-label="Decrease Y power">▼</button>
            </div>
          </div>
        </div>
      </div>
      <p class="equation" id="line-equation">y = 1.00x + 0.00</p>
      <div class="line-counters">
        <div class="counter-field">
          <span id="slope-label" class="control-label">Slope (m)</span>
          <div id="slope-counter" class="counter">
            <input
              id="slope-value"
              type="number"
              inputmode="decimal"
              step="0.01"
              min="0"
              max="5"
              value="1.00"
              autocomplete="off"
              aria-labelledby="slope-label"
            />
            <div class="counter-buttons">
              <button id="slope-up" type="button" aria-label="Increase slope">▲</button>
              <button id="slope-down" type="button" aria-label="Decrease slope">▼</button>
            </div>
          </div>
        </div>
        <div class="counter-field">
          <span id="intercept-label" class="control-label">Intercept (c)</span>
          <div id="intercept-counter" class="counter">
            <input
              id="intercept-value"
              type="number"
              inputmode="decimal"
              step="0.01"
              min="-5"
              max="5"
              value="0.00"
              autocomplete="off"
              aria-labelledby="intercept-label"
            />
            <div class="counter-buttons">
              <button id="intercept-up" type="button" aria-label="Increase intercept">▲</button>
              <button id="intercept-down" type="button" aria-label="Decrease intercept">▼</button>
            </div>
          </div>
        </div>
      </div>
      <p id="point-status" class="point-status" role="status">
        Click two points to draw line. Use control to refine
      </p>
    </div>
  </div>
</section>

<p id="table-status" class="visually-hidden" role="status"></p>
