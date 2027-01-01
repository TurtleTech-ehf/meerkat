<script lang="ts">
  import SiteNav from '#lib/SiteNav.svelte';
  import ProductFooter from '@turtletech/ui/src/lib/components/ProductFooter/ProductFooter.svelte';
  import projects from '#lib/community.json';

  const url = 'https://meerkat.turtletech.us/community/';
  const badgeUrl = 'https://meerkat.turtletech.us/meerkat-badge.svg';
  const repo = 'https://github.com/TurtleTech-ehf/meerkat';

  const snippets: Record<string, string> = {
    HTML: `<a href="https://meerkat.turtletech.us/"><img src="${badgeUrl}" width="188" height="36" alt="Tracked with Meerkat"></a>`,
    Markdown: `[![Tracked with Meerkat](${badgeUrl})](https://meerkat.turtletech.us/)`,
    'Org-mode': `[[https://meerkat.turtletech.us/][${badgeUrl}]]`,
  };

  let format = $state('Markdown');
  let status = $state('');
  let hide: ReturnType<typeof setTimeout>;

  async function copy(value: string, label: string) {
    clearTimeout(hide);
    try {
      await navigator.clipboard.writeText(value.trim());
      status = `${label} copied.`;
    } catch {
      status = 'Select the snippet and copy it manually.';
    }
    hide = setTimeout(() => (status = ''), 4000);
  }
</script>

<svelte:head>
  <title>Meerkat Community · Projects &amp; Badge</title>
  <meta name="description" content="Open-source and scientific software publishing zero-telemetry adoption stats and method-aware citations with Meerkat." />
  <link rel="canonical" href={url} />
</svelte:head>

<SiteNav current="community" />

<main>
  <header>
    <span class="label">Community</span>
    <h1>Meerkat in the wild.</h1>
    <p>Explore public reports and documentation for open-source software.</p>
  </header>

  <section id="directory">
    <h2>Projects</h2>
    <p><a href="https://research.rgoswami.me/software/stats/">Compare research software projects</a> by downloads, citations or GitHub stars.</p>
    <ul>
      {#each projects as site (site.url)}
        <li>
          <a href={site.url}>
            <strong>{site.name}</strong>
            <span>{site.description}</span>
            <span class="arrow" aria-hidden="true">↗</span>
          </a>
        </li>
      {/each}
    </ul>
  </section>

  <section id="badge">
    <div class="pair">
      <h2>Add the Meerkat badge</h2>
      <a href="/meerkat-badge.svg" download aria-label="Download Tracked with Meerkat SVG badge">
        <img src="/meerkat-badge.svg" width="188" height="36" alt="Tracked with Meerkat" />
      </a>
    </div>
    <p>Drop this lightweight, zero-script SVG badge into your README, footer, or <code>/stats</code> page.</p>
    <div class="formats" role="group" aria-label="Badge snippet format">
      {#each Object.keys(snippets) as kind}
        <button type="button" aria-pressed={format === kind} onclick={() => { format = kind; status = ''; }}>
          {kind}
        </button>
      {/each}
    </div>
    <pre><code>{snippets[format]}</code></pre>
    <button type="button" onclick={() => copy(snippets[format], `${format} badge`)}>Copy {format} snippet</button>
  </section>

  <section id="join">
    <h2>List your project</h2>
    <p>
      Using Meerkat on your docs or scientific package? Open a pull request editing
      <a href={repo + '/edit/main/site-svelte/src/lib/community.json'}><code>site-svelte/src/lib/community.json</code></a>
      with your project name, public report or documentation URL, repository URL, and a one-line summary.
    </p>
  </section>

  <a class="back" href="/">← Back to Meerkat</a>
  <div class="status" role="status">{status}</div>
</main>

<ProductFooter
  links={[
    { text: 'Docs', href: '/docs/' },
    { text: 'Antics', href: 'https://antics.turtletech.us/' },
    { text: 'OokCite', href: 'https://ookcite.turtletech.us/' },
  ]}
  license="MIT License"
  repoUrl={repo}
  analyticsBadge
  badgeOrigin=""
/>

<style>
  main { width: min(66rem, 90%); margin: auto; padding: 2.5rem 0 4rem; }
  .label { font: 600 .8rem 'JetBrains Mono', monospace; letter-spacing: .12em; color: var(--accent); text-transform: uppercase; }
  h1, h2 { color: var(--heading); line-height: 1.08; letter-spacing: -.03em; }
  h1 { font-size: clamp(2.5rem, 5vw, 4rem); margin: .6rem 0 1rem; }
  h2 { font-size: clamp(1.6rem, 3.5vw, 2.2rem); margin: 0 0 .8rem; }
  p { color: var(--text); max-width: 65ch; font-size: 1.08rem; line-height: 1.55; }
  section { border-top: 1px solid color-mix(in srgb, var(--text) 18%, transparent); padding: 2.2rem 0; }
  ul { margin: 1.2rem 0 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fit, minmax(min(18rem, 100%), 1fr)); gap: 0 2rem; list-style: none; }
  li { border-top: 1px solid color-mix(in srgb, var(--text) 16%, transparent); }
  li a { display: grid; padding: 1rem 0; grid-template-columns: minmax(0, 1fr) auto; gap: .25rem .65rem; text-decoration: none; color: var(--text-muted); }
  strong { color: var(--primary); font-size: 1.12rem; }
  li a:hover strong { text-decoration: underline; }
  .arrow { grid-column: 2; grid-row: 1 / 3; align-self: center; color: var(--accent); font-size: 1.35rem; }
  .pair, .formats { display: flex; align-items: center; gap: .8rem 1rem; flex-wrap: wrap; }
  .pair { justify-content: space-between; }
  button { cursor: pointer; min-height: 44px; color: var(--primary); font: inherit; font-weight: 600; border: 1.5px solid var(--primary); background: transparent; padding: .45em 1em; border-radius: 2rem; }
  button:hover, .formats [aria-pressed=true] { color: var(--on-primary); background: var(--primary); }
  pre { background: var(--code-bg); color: var(--code-text); border-radius: .6rem; margin: 1.2rem 0; padding: 1.2rem; font: .88rem/1.6 'JetBrains Mono', monospace; white-space: pre-wrap; overflow-wrap: anywhere; }
  a, code { overflow-wrap: anywhere; }
  button:focus-visible, a:focus-visible { outline: 3px solid var(--primary); outline-offset: 3px; }
  a { color: var(--primary); font-weight: 600; }
  .back { display: inline-block; margin-top: 1rem; }
  .status:not(:empty) { position: fixed; bottom: 1rem; inset-inline: 5%; width: fit-content; max-width: 90%; margin: auto; padding: .65rem 1.4rem; background: var(--text); color: var(--bg); border-radius: 1rem; pointer-events: none; }
</style>
