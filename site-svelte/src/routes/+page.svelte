<script lang="ts">
  import HeroSection from '@turtletech/ui/src/lib/components/HeroSection/HeroSection.svelte';
  import SectionHeader from '@turtletech/ui/src/lib/components/SectionHeader/SectionHeader.svelte';
  import FeatureGrid from '@turtletech/ui/src/lib/components/FeatureGrid/FeatureGrid.svelte';
  import InstallCards from '@turtletech/ui/src/lib/components/InstallCards/InstallCards.svelte';
  import ProductFooter from '@turtletech/ui/src/lib/components/ProductFooter/ProductFooter.svelte';
  import NoiseTexture from '@turtletech/ui/src/lib/components/NoiseTexture/NoiseTexture.svelte';
  import ScrollReveal from '@turtletech/ui/src/lib/components/ScrollReveal/ScrollReveal.svelte';
  import SiteNav from '$lib/SiteNav.svelte';
  import DemoSection from '$lib/DemoSection.svelte';

  const githubIcon = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 19c-5 1.5-5-2.5-7-3m14 6v-3.87a3.37 3.37 0 0 0-.94-2.61c3.14-.35 6.44-1.54 6.44-7A5.44 5.44 0 0 0 20 4.77 5.07 5.07 0 0 0 19.91 1S18.73.65 16 2.48a13.38 13.38 0 0 0-7 0C6.27.65 5.09 1 5.09 1A5.07 5.07 0 0 0 5 4.77a5.44 5.44 0 0 0-1.5 3.78c0 5.42 3.3 6.61 6.44 7A3.37 3.37 0 0 0 9 18.13V22"/></svg>`;
  const docsIcon = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2 3h6a4 4 0 0 1 4 4v14a3 3 0 0 0-3-3H2z"/><path d="M22 3h-6a4 4 0 0 0-4 4v14a3 3 0 0 1 3-3h7z"/></svg>`;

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
      title: 'GitHub Action (weekly)',
      lines: [
        { text: '# .github/workflows/update_stats.yml', type: 'comment' as const },
        { text: '- uses: TurtleTech-ehf/meerkat@v1', type: 'cmd' as const },
        { text: '  with:', type: 'flag' as const },
        { text: '    config: meerkat.toml', type: 'flag' as const },
      ],
    },
    {
      title: 'Python (stdlib-only)',
      lines: [
        { text: '# zero third-party dependencies (Python 3.11+)', type: 'comment' as const },
        { text: 'pip install meerkat-stats', type: 'cmd' as const },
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
        { text: '# deduplicate shared DOIs across your fleet', type: 'comment' as const },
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

<HeroSection
  logoSrc="/meerkat_logo.png"
  logoAlt="meerkat mascot holding a forest-green tally clipboard"
  title="Public adoption stats and citations, zero telemetry."
  accentWord="zero telemetry."
  tagline="Meerkat watches public package registries, Crossref/OpenAlex citations, Zenodo, and cookieless Antics rollups -- and generates zero-dependency C++20, Rust, and Python runtime citations from one citations.toml."
  primaryCta={{ text: 'View on GitHub', href: 'https://github.com/TurtleTech-ehf/meerkat', icon: githubIcon }}
  secondaryCta={{ text: 'Read the Docs', href: '/docs/', icon: docsIcon }}
/>

<section class="demo-section">
  <div class="container">
    <ScrollReveal>
      <SectionHeader
        label="Interactive Preview"
        title="See what Meerkat builds"
        subtitle="Switch between live project adoption snapshots and method-aware C++20, Rust, and Python citation codegen."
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
        title="Honest metrics without spying on users"
        subtitle="Everything runs on a weekly GitHub Action using pure Python stdlib. No tracking pixels, no binary phone-home, no live database hits from visitor page loads."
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
        title="Pairs naturally with Antics &amp; OokCite"
        subtitle="Meerkat is free, MIT-licensed open source from TurtleTech ehf. (Reykjavik). Pair it with our privacy-first analytics and citation tools when you want hosted docs metrics or DOI auditing."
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
      <SectionHeader label="Get Started" title="One config file, weekly refresh" />
    </ScrollReveal>
    <ScrollReveal>
      <InstallCards options={installOptions} />
    </ScrollReveal>
  </div>
</section>

<section class="community-band" aria-labelledby="community-title">
  <div class="container">
    <div>
      <h2 id="community-title">Give the meerkat a mound</h2>
      <p>Browse scientific and open-source projects publishing weekly zero-telemetry /stats pages, and grab the optional SVG badge for your README or footer.</p>
      <a href="/community/">Explore the community showcase →</a>
    </div>
    <a class="badge" href="/community/#badge" aria-label="Get the Tracked with Meerkat badge">
      <img src="/meerkat-badge.svg" alt="Tracked with Meerkat" width="188" height="36" />
    </a>
  </div>
</section>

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
</style>
