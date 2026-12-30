<script lang="ts">
  type Step = { id: string; title: string; html: string };
  let { steps, challenge }: { steps: Step[]; challenge: string } = $props();
  const heading = "Amali Bandul";
  const hypothesis = steps.find((s) => s.id === "hypothesis")?.html ?? "";

  const entities: Record<string, string> = { amp: "&", lt: "<", gt: ">", quot: '"', "#39": "'" };
  const innerHypothesis = hypothesis
    .replace(/<select[^>]*>[\s\S]*?<option[^>]*>([\s\S]*?)<\/option>[\s\S]*?<\/select>/g, "$1")
    .replace(/<[^>]+>/g, "")
    .replace(/&(amp|lt|gt|quot|#39);/g, (_, e: string) => entities[e] ?? "");
</script>

<div id="experiment-view">
  <div class="shell">
    <header>
      <h2>{heading}</h2>
      <div id="status">Aku teka: {innerHypothesis} </div>
    </header>
    <canvas id="glcanvas" tabindex="1"></canvas>
    <div class="controls">
      <button
        id="check-data"
        type="button"
        aria-controls="data-sidebar"
        aria-expanded="false"
      >Check data</button>
      <button id="toggle-run" type="button" disabled>Start</button>
    </div>
  </div>

  <aside id="data-sidebar" aria-labelledby="data-title" hidden>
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
      <button id="reset-app" type="button">Reset</button>
      <button id="open-analysis" type="button" class="primary">Analysis</button>
    </footer>
  </aside>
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

<dialog id="edit-dialog" aria-labelledby="edit-title">
  <h1 id="edit-title">Edit measurement</h1>
  <form id="edit-form" novalidate>
    <div class="edit-fields">
      <div class="edit-field">
        <label for="edit-length">Length (m)</label>
        <input
          id="edit-length"
          data-field="length"
          type="text"
          inputmode="decimal"
          autocomplete="off"
        />
        <p id="edit-length-error" class="field-error" hidden></p>
      </div>
      <div class="edit-field">
        <label for="edit-angle">Angle (degrees)</label>
        <input
          id="edit-angle"
          data-field="angle"
          type="text"
          inputmode="decimal"
          autocomplete="off"
        />
        <p id="edit-angle-error" class="field-error" hidden></p>
      </div>
      <div class="edit-field">
        <label for="edit-swings">Swings</label>
        <input
          id="edit-swings"
          data-field="swings"
          type="text"
          inputmode="numeric"
          autocomplete="off"
        />
        <p id="edit-swings-error" class="field-error" hidden></p>
      </div>
      <div class="edit-field">
        <label for="edit-time">Time (seconds)</label>
        <input
          id="edit-time"
          data-field="time"
          type="text"
          inputmode="decimal"
          autocomplete="off"
        />
        <p id="edit-time-error" class="field-error" hidden></p>
      </div>
    </div>
    <p class="edit-period">Period <span id="edit-period">—</span></p>
    <div class="dialog-actions edit-actions">
      <button id="edit-delete" type="button">Delete</button>
      <button id="edit-cancel" type="button">Cancel</button>
      <button id="edit-save" type="submit">Save</button>
    </div>
  </form>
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

    <div class="analysis-side">
      <div class="line-controls" aria-label="Line controls">
        <details class="line-details" id="line-details" open>
          <summary class="line-summary">
            <span class="equation" id="line-equation">y = 1.00x + 0.00</span>
            <span class="details-marker" aria-hidden="true"></span>
            <span class="visually-hidden">Details</span>
          </summary>
          <div class="line-details-body">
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
          </div>
        </details>
        <p id="point-status" class="point-status" role="status">
          Click two points to draw. Expand control to refine
        </p>
      </div>

      <section id="aljabar-challenge" class="aljabar-challenge" aria-labelledby="aljabar-title">
        <h2 id="aljabar-title">Aljabar bandul</h2>
        <div class="alj-challenge-copy">{@html challenge}</div>
        <div
          id="aljabar-board"
          class="alj-board"
          role="group"
          aria-label="Interactive equation"
        >
          <div id="aljabar-left" class="alj-side" data-side="left"></div>
          <div class="alj-equals" aria-hidden="true">
            <span class="alj-typst" data-typst="="></span>
          </div>
          <div id="aljabar-right" class="alj-side" data-side="right"></div>
        </div>
        <p id="aljabar-match" class="alj-match" hidden>
          <span class="alj-typst" data-typst="T^2 = (4 pi^2 / g) L"></span> matches
          <span class="alj-typst" data-typst="y = m x + c"></span>:
          <span class="alj-typst" data-typst="m = frac(4 pi^2, g)"></span>,
          <span class="alj-typst" data-typst="c = 0"></span>.
        </p>
        <p id="aljabar-hint" class="alj-hint" role="status"></p>
        <div class="alj-actions">
          <button id="aljabar-undo" type="button">Undo</button>
          <button id="aljabar-reset" type="button">Reset</button>
        </div>
      </section>

      <div
        class="axis-panel"
        id="axis-panel"
        data-active-axis="x"
        aria-labelledby="axis-panel-title"
      >
        <header class="axis-panel-header">
          <h2 id="axis-panel-title">Axis settings</h2>
          <button id="axis-done" type="button">Done</button>
        </header>

        <div class="axis-group" data-axis="x">
          <div class="axis-inline">
            <select id="x-axis" aria-label="Choose X axis">
              <option value="length" selected>Length</option>
              <option value="angle">Angle</option>
              <option value="swings">Swings</option>
              <option value="time">Time</option>
              <option value="period">Period</option>
            </select>
            <select id="x-transform" aria-label="Choose X transformation">
              <option value="power" selected>xⁿ</option>
              <option value="root">ⁿ√x</option>
              <option value="log">logₙ(x)</option>
            </select>
            <div class="n-stepper">
              <button id="x-transform-n-down" type="button" aria-label="Decrease X transformation n">−</button>
              <input
                id="x-transform-n"
                type="number"
                inputmode="numeric"
                step="1"
                min="-10"
                max="10"
                value="1"
                autocomplete="off"
                aria-label="X transformation n"
              />
              <button id="x-transform-n-up" type="button" aria-label="Increase X transformation n">+</button>
            </div>
          </div>
        </div>

        <div class="axis-group" data-axis="y">
          <div class="axis-inline">
            <select id="y-axis" aria-label="Choose Y axis">
              <option value="length">Length</option>
              <option value="angle">Angle</option>
              <option value="swings">Swings</option>
              <option value="time">Time</option>
              <option value="period" selected>Period</option>
            </select>
            <select id="y-transform" aria-label="Choose Y transformation">
              <option value="power" selected>yⁿ</option>
              <option value="root">ⁿ√y</option>
              <option value="log">logₙ(y)</option>
            </select>
            <div class="n-stepper">
              <button id="y-transform-n-down" type="button" aria-label="Decrease Y transformation n">−</button>
              <input
                id="y-transform-n"
                type="number"
                inputmode="numeric"
                step="1"
                min="-10"
                max="10"
                value="1"
                autocomplete="off"
                aria-label="Y transformation n"
              />
              <button id="y-transform-n-up" type="button" aria-label="Increase Y transformation n">+</button>
            </div>
          </div>
        </div>

        <p class="axis-preview" id="x-axis-preview">Length (m)</p>
        <p class="axis-preview" id="y-axis-preview">Period (s)</p>
      </div>
    </div>
  </div>

  <div class="axis-dock" role="group" aria-label="Axis settings">
    <button id="x-axis-toggle" type="button" aria-controls="axis-panel" aria-expanded="false">
      <span class="axis-dock-key">X</span>
      <span class="axis-dock-value" id="x-axis-summary">Length (m)</span>
    </button>
    <button id="y-axis-toggle" type="button" aria-controls="axis-panel" aria-expanded="false">
      <span class="axis-dock-key">Y</span>
      <span class="axis-dock-value" id="y-axis-summary">Period (s)</span>
    </button>
  </div>
</section>

<p id="table-status" class="visually-hidden" role="status"></p>
