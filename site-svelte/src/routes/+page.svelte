<script lang="ts">
  import Portfolio from '$lib/Portfolio.svelte';
  import SectionHeader from '@turtletech/ui/src/lib/components/SectionHeader/SectionHeader.svelte';
  import FeatureGrid from '@turtletech/ui/src/lib/components/FeatureGrid/FeatureGrid.svelte';
  import InstallCards from '@turtletech/ui/src/lib/components/InstallCards/InstallCards.svelte';
  import ProductFooter from '@turtletech/ui/src/lib/components/ProductFooter/ProductFooter.svelte';
  import NoiseTexture from '@turtletech/ui/src/lib/components/NoiseTexture/NoiseTexture.svelte';
  import ScrollReveal from '@turtletech/ui/src/lib/components/ScrollReveal/ScrollReveal.svelte';
  import SiteNav from '$lib/SiteNav.svelte';
  import DemoSection from '$lib/DemoSection.svelte';


  const iconShield = `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/></svg>`;
  const iconBars = `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><line x1="18" y1="20" x2="18" y2="10"/><line x1="12" y1="20" x2="12" y2="4"/><line x1="6" y1="20" x2="6" y2="14"/></svg>`;
  const iconBook = `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20"/><path d="M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2z"/></svg>`;
  const iconCode = `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></svg>`;
  const iconLayers = `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polygon points="12 2 2 7 12 12 22 7 12 2"/><polyline points="2 17 12 22 22 17"/><polyline points="2 12 12 17 22 12"/></svg>`;
  const iconClock = `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="10"/><polyline points="12 6 12 12 16 14"/></svg>`;

  const features = [
    {
      icon: iconShield,
      title: 'Zero Runtime Telemetry',
      description: 'Binaries and libraries never phone home. Meerkat reads only public package registries, GitHub API, Crossref, OpenAlex, Zenodo, and cookieless Antics rollups.',
    },
    {
      icon: iconBars,
      title: '8 Public Collectors Built In',
      description: 'crates.io, PyPI (pypistats), conda-forge, npm, CRAN, GitHub Releases, Crossref + OpenAlex citations, and Zenodo archive downloads in one JSON snapshot.',
    },
    {
      icon: iconCode,
      title: 'Zero-Dep Runtime Citations',
      description: 'Generate self-contained C++20 headers, Rust AtomicU64 modules, and Python atexit hooks from one citations.toml so users cite the exact methods they ran.',
    },
    {
      icon: iconClock,
      title: 'Load-Safe Antics Snapshots',
      description: 'One HTTP GET per project per week into static stats.json + SVG by default. Never iframes polling /share routes; opt-in embeds require zero-JS /d/{token}/widget.',
    },
    {
      icon: iconLayers,
      title: 'Scoped Portfolio Rollups',
      description: 'Aggregate live stats.json feeds across lab, personal, or company sites with automatic cross-paper DOI deduplication so citations are never double-counted.',
    },
    {
      icon: iconBook,
      title: 'Native Docs Output',
      description: 'Renders clean Org-mode, Sphinx MyST, Hugo, and MkDocs Material pages plus a crisp SVG bar chart -- powered purely by Python 3.11+ stdlib.',
    },
  ];

  const stackLinks = [
    {
      name: 'Antics Analytics',
      desc: 'Cookieless docs traffic & public /d/{token}/widget embeds that feed directly into Meerkat snapshots.',
      href: 'https://antics.turtletech.us/',
    },
    {
      name: 'OokCite Citations',
      desc: 'Verify DOIs, audit BibTeX entries, and format references cleanly for your citations.toml and manuscripts.',
      href: 'https://ookcite.turtletech.us/',
    },
    {
      name: 'Snapper Formatter',
      desc: 'Semantic line breaks for Org-mode, LaTeX, Markdown, and RST -- clean git diffs for collaborative papers.',
      href: 'https://snapper.turtletech.us/',
    },
    {
      name: 'Ridley Paper Library',
      desc: 'Local-first research paper library and PDF annotator for Linux, desktop, and Android.',
      href: 'https://ridley.turtletech.us/',
    },
  ];

  const installOptions = [
    {
      title: 'GitHub Actions step',
      lines: [
        { text: '# .github/workflows/update_stats.yml', type: 'comment' as const },
        { text: '- uses: TurtleTech-ehf/meerkat@v1', type: 'cmd' as const },
        { text: '  with:', type: 'flag' as const },
        { text: '    config: meerkat.toml', type: 'flag' as const },
      ],
    },
    {
      title: 'Python and Git',
      lines: [
        { text: '# Python 3.11+ in an active environment', type: 'comment' as const },
        { text: 'python -m pip install git+https://github.com/TurtleTech-ehf/meerkat.git@9be1bfcc7a7ddeca37c50eb92056c98457bee79e', type: 'cmd' as const },
        { text: 'meerkat fetch --config meerkat.toml', type: 'cmd' as const },
      ],
    },
    {
      title: 'Runtime Citation Codegen',
      lines: [
        { text: '# generate C++20, Rust, or Python registries', type: 'comment' as const },
        { text: 'meerkat check-cite --config citations.toml', type: 'cmd' as const },
        { text: 'meerkat codegen-cite --lang cpp --out include/CitationsRegistry.hpp', type: 'cmd' as const },
      ],
    },
    {
      title: 'Portfolio Rollup',
      lines: [
        { text: '# count each shared paper once', type: 'comment' as const },
        { text: 'meerkat rollup --manifest rollup.toml', type: 'cmd' as const },
      ],
    },
  ];
</script>

<svelte:head>
  <title>meerkat -- Zero-Telemetry Adoption Stats &amp; Runtime Citations</title>
  <meta name="description" content="Public adoption statistics, load-safe Antics snapshots, scoped portfolio rollups, and method-aware C++20, Rust, and Python runtime citations for open-source and scientific software.">
  <link rel="canonical" href="https://meerkat.turtletech.us/">
  <meta property="og:url" content="https://meerkat.turtletech.us/">
  <meta property="og:title" content="meerkat -- Zero-Telemetry Adoption Stats &amp; Runtime Citations">
  <meta property="og:description" content="Track public downloads, scholarly citations, and cookieless docs traffic without runtime telemetry. Generate C++20, Rust, and Python citation hooks from one citations.toml.">
  <meta name="twitter:title" content="meerkat -- Adoption Stats &amp; Runtime Citations">
  <meta name="twitter:description" content="Zero-telemetry public adoption stats and method-aware runtime citations for FOSS and research software.">
</svelte:head>

<NoiseTexture />
<SiteNav current="home" />

<main>
<div class="intro">
  <div class="pitch">
    <img class="mascot" src="/meerkat_logo.png" alt="" width="118" height="118" fetchpriority="high" />
    <h1>Measure adoption <span>without tracking users.</span></h1>
    <p>Meerkat turns public download counts, citations and GitHub stars into a report for your software. Publish it alongside your docs. Your users never need to send you data.</p>
    <div class="actions">
      <a class="start" href="/docs/quickstart.html" data-sveltekit-reload>Build a report <span aria-hidden="true">→</span></a>
      <a href="https://github.com/TurtleTech-ehf/meerkat">View on GitHub <span aria-hidden="true">↗</span></a>
    </div>
  </div>
  <Portfolio />
</div>

<section class="demo-section">
  <div class="container">
    <ScrollReveal>
      <SectionHeader
        label="Interactive Preview"
        title="From a project to a report"
        subtitle="Explore a dated project report and its configuration, or choose methods to see the citations a program can print."
      />
    </ScrollReveal>
    <ScrollReveal>
      <DemoSection />
    </ScrollReveal>
  </div>
</section>

<section class="features-section">
  <div class="container">
    <ScrollReveal>
      <SectionHeader
        label="Built for Maintainers"
        title="Where the numbers come from"
        subtitle="Run Meerkat locally or in a scheduled build. Visitors can read the published snapshot without querying a registry or database."
      />
    </ScrollReveal>
    <ScrollReveal>
      <FeatureGrid {features} />
    </ScrollReveal>
  </div>
</section>

<section class="stack-section">
  <div class="container">
    <ScrollReveal>
      <SectionHeader
        label="TurtleTech Research Stack"
        title="Traffic and citations"
        subtitle="Include public documentation traffic from Antics, or check a reference with OokCite."
      />
    </ScrollReveal>
    <ScrollReveal>
      <ul class="stack-grid">
        {#each stackLinks as item}
          <li>
            <a href={item.href}>
              <span class="stack-name">{item.name} →</span>
              <span class="stack-desc">{item.desc}</span>
            </a>
          </li>
        {/each}
      </ul>
    </ScrollReveal>
  </div>
</section>

<section class="install-section">
  <div class="container">
    <ScrollReveal>
      <SectionHeader label="Get Started" title="Publish your first report" />
    </ScrollReveal>
    <ScrollReveal>
      <InstallCards options={installOptions} />
    </ScrollReveal>
  </div>
</section>

<section class="community-band" aria-labelledby="community-title">
  <div class="container">
    <div>
      <h2 id="community-title">Projects using Meerkat</h2>
      <p>Explore project reports and get a badge for your README or site.</p>
      <a href="/community/">Browse the directory →</a>
    </div>
    <nav class="badges" aria-label="Project badges">
    <a class="badge" href="/community/#badge" aria-label="Get the Tracked with Meerkat badge">
      <img src="/meerkat-badge.svg" alt="Tracked with Meerkat" width="188" height="36" />
    </a>
    <a class="badge" href="https://ookcite.turtletech.us/"><img src="https://snapper.turtletech.us/ookcite-badge.svg" alt="Cite with OokCite" width="172" height="36" loading="lazy" referrerpolicy="no-referrer" /></a>
    <a class="badge" href="https://antics.turtletech.us/"><img src="https://snapper.turtletech.us/antics-badge.svg" alt="Stats by Antics" width="172" height="36" loading="lazy" referrerpolicy="no-referrer" /></a>
    </nav>
  </div>
</section>
</main>

<ProductFooter
  links={[
    { text: 'Community', href: '/community/' },
    { text: 'Docs', href: '/docs/' },
    { text: 'Antics', href: 'https://antics.turtletech.us/' },
    { text: 'OokCite', href: 'https://ookcite.turtletech.us/' },
  ]}
  license="MIT License"
  repoUrl="https://github.com/TurtleTech-ehf/meerkat"
/>

<style>
  .intro {
    width: min(73rem, 91%);
    margin: 0 auto;
    padding: clamp(2.5rem, 6vw, 5.5rem) 0;
    display: grid;
    grid-template-columns: minmax(0, .96fr) minmax(0, 1fr);
    gap: clamp(2rem, 5.5vw, 5rem);
    align-items: center;
  }
  .mascot { display: block; object-fit: contain; margin: 0 0 1.2rem; }
  h1 {
    font-size: clamp(3rem, 5.2vw, 4.65rem);
    font-weight: 780;
    line-height: 1;
    letter-spacing: -.05em;
    text-wrap: balance;
    color: var(--heading);
    margin: 0;
  }
  h1 span { color: var(--accent); }
  .pitch p {
    margin: 1.35rem 0 1.6rem;
    color: var(--text);
    font-size: clamp(1.05rem, 1.55vw, 1.22rem);
    line-height: 1.55;
    max-width: 46ch;
  }
  .actions { display: flex; flex-wrap: wrap; align-items: center; gap: .35rem 1.5rem; }
  .actions a {
    display: inline-flex; gap: .55rem; min-height: 48px; align-items: center;
    font-weight: 700; font-size: 1.05rem; text-decoration: underline; text-underline-offset: .25em;
  }
  .actions .start {
    background: var(--primary); padding: .8rem 1.35rem; border-radius: .65rem;
    color: var(--on-primary); text-decoration: none;
  }
  .actions .start:hover { background: var(--primary-light); }
  .actions span { font-size: 1.3rem; line-height: 1; }
  .badges { display: flex; flex-wrap: wrap; align-items: center; gap: 0 .65rem; }
  .demo-section {
    background: linear-gradient(180deg, var(--bg) 0%, var(--surface-warm-light) 100%);
  }
  .features-section {
    background: var(--surface-warm-light);
    border-top: 1px solid color-mix(in srgb, var(--primary) 12%, transparent);
  }
  .stack-section {
    background: var(--bg);
  }
  .stack-grid {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(15rem, 1fr));
    gap: 1rem;
  }
  .stack-grid a {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    height: 100%;
    padding: 1.35rem 1.5rem;
    border: 1px solid color-mix(in srgb, var(--primary) 18%, transparent);
    border-radius: 10px;
    background: var(--surface-warm-light);
    color: var(--text);
    text-decoration: none;
    transition: border-color 0.18s ease, transform 0.18s ease;
  }
  .stack-grid a:hover,
  .stack-grid a:focus-visible {
    border-color: var(--accent);
    transform: translateY(-2px);
  }
  .stack-name { font-weight: 700; color: var(--primary); font-size: 1.05rem; }
  .stack-desc { font-size: 0.92rem; color: var(--text-muted); line-height: 1.45; }
  .install-section { background: var(--surface-warm-light); }
  .install-section :global(pre.install-code) { white-space: pre-wrap; overflow-wrap: anywhere; }
  .community-band { padding: 3rem 0; background: var(--surface-warm); }
  .community-band .container { display: flex; align-items: center; flex-wrap: wrap; gap: 1.5rem; }
  .community-band .container div { flex: 1 1 28rem; }
  .community-band h2 { color: var(--heading); font-size: clamp(1.7rem, 3vw, 2.2rem); line-height: 1.2; margin: 0; }
  .community-band p { max-width: 62ch; font-size: 1.08rem; margin: .65rem 0; }
  .community-band a { color: var(--primary); text-decoration: underline; text-underline-offset: .2em; font-weight: 650; }
  .community-band .badge { display: inline-flex; padding: .5rem 0; }
  @media (max-width: 58rem) {
    .intro { grid-template-columns: minmax(0, 1fr); max-width: 39rem; }
    .mascot { width: 82px; height: 82px; }
    .pitch p { max-width: none; }
    .container { padding: 0 5%; }
  }
  @media (max-width: 28rem) {
    h1 { font-size: clamp(2.35rem, 10.5vw, 3rem); }
    .actions { gap: .25rem .95rem; }
    .actions a { font-size: .96rem; }
    .actions .start { padding: .65rem .95rem; }
    .intro { padding: 1.7rem 0; gap: 1.5rem; }
    .pitch p { margin: 1rem 0; }
    .stack-grid { grid-template-columns: minmax(0, 1fr); }
  }
</style>
