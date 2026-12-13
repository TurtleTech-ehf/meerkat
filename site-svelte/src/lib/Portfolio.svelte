<script lang="ts">
  import { onMount } from 'svelte';
  import portfolio from './portfolio.json';

  const metrics = [
    { field: 'downloads', label: 'Downloads', unit: 'downloads' },
    { field: 'citations', label: 'Citations', unit: 'citations' },
    { field: 'stars', label: 'Stars', unit: 'GitHub stars' },
  ] as const;
  const format = new Intl.NumberFormat('en-US');
  const date = new Intl.DateTimeFormat('en-GB', {
    day: 'numeric', month: 'short', year: 'numeric', timeZone: 'UTC',
  }).format(new Date(portfolio.updated));
  let metric = $state<(typeof metrics)[number]>(metrics[0]);
  let interactive = $state(false);
  const ranked = $derived([...portfolio.reports].sort((a, b) => b[metric.field] - a[metric.field]));
  const maximum = $derived(Math.max(1, ...ranked.map(row => row[metric.field])));
  onMount(() => { interactive = true; });
</script>

<figure class="portfolio" aria-labelledby="sample-title">
  <figcaption>
    <h2 id="sample-title">Research software</h2>
    <time datetime={portfolio.updated}>{date}</time>
  </figcaption>
  <div class="metrics" role="group" aria-label="Compare projects by">
    {#each metrics as choice}
      <button type="button" disabled={!interactive} aria-pressed={metric.field === choice.field}
        aria-controls="ranking" onclick={() => metric = choice}>{choice.label}</button>
    {/each}
  </div>
  <div class="total" aria-live="polite" aria-atomic="true">
    <strong>{format.format(portfolio.totals[metric.field])}</strong>
    <span>{metric.unit}{metric.field === 'citations' ? ' across ' + portfolio.totals.dois + ' DOIs' : ''}</span>
  </div>
  <ol id="ranking" aria-label={'Projects by ' + metric.unit}>
    {#each ranked as project (project.id)}
      <li>
        <span>{project.name}</span>
        <span aria-hidden="true" class="track"><span style:width={100 * project[metric.field] / maximum + '%'}></span></span>
        <strong>{format.format(project[metric.field])}</strong>
      </li>
    {/each}
  </ol>
  <div class="source">
    <span>{ranked.length} of {portfolio.projects} projects reporting</span>
    <a href={portfolio.url}>Full report <span aria-hidden="true">↗</span></a>
  </div>
</figure>

<style>
  .portfolio {
    --paper: #fffcf3;
    --pale: #d3e6dc;
    --gold: #f9cd91;
    min-width: 0;
    color: var(--paper);
    background: #103f31;
    padding: clamp(1.1rem, 3.2vw, 2rem);
    border-radius: 1.4rem;
    box-shadow: 0 1.2rem 3.5rem -1.6rem #07261d66;
    border: 1px solid #406957;
    font-variant-numeric: tabular-nums;
  }
  figcaption, .source, .total {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: .25rem .7rem;
  }
  h2 { font-size: 1.2rem; line-height: 1.25; letter-spacing: -.025em; color: inherit; }
  time { font: .8rem/1.5 'JetBrains Mono', monospace; color: var(--pale); }
  .metrics {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: .2rem;
    padding: .25rem;
    margin-top: 1.25rem;
    background: #092f24;
    border-radius: .75rem;
  }
  button {
    border: 0;
    border-radius: .5rem;
    background: transparent;
    color: var(--pale);
    font: 650 1rem/1.2 var(--sans);
    padding: .4rem .1rem;
    min-height: 44px;
    cursor: pointer;
  }
  button:hover { color: white; text-decoration: underline; text-underline-offset: .24rem; }
  button[aria-pressed="true"] { color: #0c362a; background: var(--paper); }
  button:focus-visible, a:focus-visible { outline: 3px solid var(--gold); outline-offset: 3px; }
  .total { justify-content: flex-start; margin: 1.15rem 0 1rem; line-height: 1.2; color: var(--pale); }
  .total strong { color: var(--gold); font-size: clamp(2.4rem, 4vw, 3.4rem); line-height: 1; letter-spacing: -.045em; }
  ol { padding: 0; margin: 0; list-style: none; }
  li { display: grid; align-items: center; gap: .9rem; grid-template-columns: 7rem 1fr 4.65rem; min-height: 2rem; }
  li strong { font: 500 .9rem/1.4 'JetBrains Mono', monospace; text-align: right; }
  .track, .track span { display: block; height: .45rem; border-radius: .15rem; background: #396454; }
  .track span { background: #83dcb8; }
  li:first-child .track span { background: var(--gold); }
  .source {
    border-top: 1px solid #4b7263;
    margin-top: 1.2rem;
    padding-top: .75rem;
    color: var(--pale);
    align-items: center;
    font-size: .95rem;
  }
  a {
    display: inline-flex;
    gap: .35rem;
    align-items: center;
    min-height: 44px;
    font-weight: 650;
    color: var(--paper);
    text-decoration: underline;
    text-underline-offset: .24em;
  }
  a:hover { color: var(--gold); }
  @media (max-width: 27rem) {
    li { grid-template-columns: 6.4rem 1fr 3.8rem; font-size: .95rem; gap: .4rem; }
    li strong, button { font-size: .85rem; }
    .source { font-size: .88rem; }
    .metrics { gap: .1rem; }
  }
  @media (forced-colors: active) {
    button[aria-pressed="true"] { outline: 2px solid Highlight; }
    .track span { forced-color-adjust: none; background: CanvasText; }
  }
</style>
