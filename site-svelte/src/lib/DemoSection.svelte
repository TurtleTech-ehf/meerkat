<script lang="ts">
  import { onMount } from 'svelte';
  import portfolio from './portfolio.json';
  import contributionsSample from './contributions.sample.json';
  import ContributionsCard from './ContributionsCard.svelte';
  import { decodeStatsSnapshotPacked, type DecodedSnapshot } from './capnpDecoder';

  const samples: Record<string, { tagline: string; toml: string }> = {
    eon: {
      tagline: 'Rare events and long timescales in atomistic simulations',
      toml: `schema_version = 1\n\n[project]\nname = "eOn"\nslug = "eon"\nrepo = "TheochemUI/eOn"\ncitations_file = "citations.toml"\n\n[registries]\nconda_forge = ["eon"]\npypi = ["pyeonclient"]\n\n[antics]\nmode = "dashboard"\ndomain = "eondocs.org"\nembed = false`,
    },
    'seams-core': {
      tagline: 'Water and ice structures in molecular simulations',
      toml: `schema_version = 1\n\n[project]\nname = "d-SEAMS"\nslug = "seams-core"\nrepo = "d-SEAMS/seams-core"\ncitations_file = "citations.toml"\n\n[registries]\npypi = ["pydseamslib"]`,
    },
    rsx: {
      tagline: 'Reaction paths in chemical systems',
      toml: `schema_version = 1\n\n[project]\nname = "rsx"\nslug = "rsx"\nrepo = "rgbiotools/rsx-rs"\ncitations_file = "citations.toml"\n\n[registries]\ncrates = ["rsxcore", "rsx-cli"]\npypi = ["pyrsx"]`,
    },
  };
  const presets = portfolio.reports.flatMap(report => {
    const sample = samples[report.id];
    if (!sample || !report.channels || !report.updated || !report.source) return [];
    return [{ ...report, ...sample, channels: report.channels, date: report.updated.slice(0, 10) }];
  });

  type MethodSpec = {
    key: string;
    enumName: string;
    label: string;
    citation: string;
    doi: string;
    always?: boolean;
    bib: string;
  };

  const methods: MethodSpec[] = [
    {
      key: 'eon_base',
      enumName: 'EonBase',
      label: 'eOn (base)',
      citation: 'Chill et al., Comput. Mater. Sci. 93, 211-220 (2014)',
      doi: '10.1016/j.commatsci.2014.05.039',
      always: true,
      bib: '@article{chill2014eon,\n  author = {Chill, Samuel T. and Welborn, Matthew and Terrell, Rye and Zhang, Liang and Berthet, Jean-Claude and Pedersen, Andreas and J\\\'onsson, Hannes and Henkelman, Graeme},\n  journal = {Comput. Mater. Sci.},\n  year = {2014},\n  doi = {10.1016/j.commatsci.2014.05.039}\n}',
    },
    {
      key: 'gpr_dimer',
      enumName: 'GprDimer',
      label: 'GPR-Dimer',
      citation: 'Goswami et al., J. Chem. Theory Comput. 21(16), 7935-7943 (2025)',
      doi: '10.1021/acs.jctc.5c00866',
      bib: '@article{goswami2025efficient,\n  author = {Goswami, Rohit and Masterov, Maxim and Kamath, Satish and Pe\\~na-Torres, Alejandro and J\\\'onsson, Hannes},\n  journal = {J. Chem. Theory Comput.},\n  year = {2025},\n  doi = {10.1021/acs.jctc.5c00866}\n}',
    },
    {
      key: 'ci_neb',
      enumName: 'CiNeb',
      label: 'CI-NEB',
      citation: 'Henkelman, Uberuaga & Jonsson, J. Chem. Phys. 113(22), 9901 (2000)',
      doi: '10.1063/1.1329672',
      bib: '@article{henkelman2000cineb,\n  author = {Henkelman, Graeme and Uberuaga, Blas P. and J\\\'onsson, Hannes},\n  journal = {J. Chem. Phys.},\n  year = {2000},\n  doi = {10.1063/1.1329672}\n}',
    },
    {
      key: 'metatomic',
      enumName: 'Metatomic',
      label: 'Metatomic',
      citation: 'Bigi et al., J. Chem. Phys. 164(6), 064113 (2026)',
      doi: '10.1063/5.0304911',
      bib: '@article{bigi2026metatomic,\n  author = {Bigi, Filippo and Abbott, Joseph W. and ... and Goswami, Rohit and Fraux, Guillaume},\n  journal = {J. Chem. Phys.},\n  year = {2026},\n  doi = {10.1063/5.0304911}\n}',
    },
  ];

  const langPalette = ['#114232', '#c87f28', '#2a6f56', '#4a7c59', '#7a6c5d', '#3d5a80', '#8c5e58', '#6b7280'];

  let activeTab = $state<'stats' | 'upstream' | 'capnp' | 'cite'>('stats');
  let selectedPresetId = $state('eon');
  let selectedLang = $state<'cpp' | 'rust' | 'python'>('cpp');
  let enabledKeys = $state<string[]>(['eon_base', 'gpr_dimer', 'metatomic']);

  let liveCapnp = $state<DecodedSnapshot | null>(null);
  let jsonByteLen = $state<number>(0);
  let capnpError = $state<string>('');

  onMount(async () => {
    try {
      const [binRes, jsonRes] = await Promise.all([
        fetch('/stats.capnp.bin'),
        fetch('/stats.json'),
      ]);
      if (!binRes.ok) throw new Error(`HTTP ${binRes.status} loading /stats.capnp.bin`);
      const buf = new Uint8Array(await binRes.arrayBuffer());
      liveCapnp = decodeStatsSnapshotPacked(buf);
      if (jsonRes.ok) {
        const text = await jsonRes.text();
        jsonByteLen = new TextEncoder().encode(JSON.stringify(JSON.parse(text))).byteLength;
      }
    } catch (err) {
      capnpError = err instanceof Error ? err.message : String(err);
    }
  });

  const preset = $derived(presets.find((p) => p.id === selectedPresetId) || presets[0]);
  const maxChannel = $derived(Math.max(...preset.channels.map((c) => c.count), 1));
  const activeMethods = $derived(methods.filter((m) => m.always || enabledKeys.includes(m.key)));
  const topLangs = $derived((liveCapnp?.codebase?.languages ?? []).filter((l) => l.code > 0).slice(0, 8));
  const totalSloc = $derived(Math.max(liveCapnp?.codebase?.total_code ?? 1, 1));
  const wirePct = $derived(
    liveCapnp && jsonByteLen > 0
      ? Math.round((liveCapnp.wire.packed_bytes / jsonByteLen) * 1000) / 10
      : 0,
  );
  const savedPct = $derived(wirePct > 0 ? Math.round((100 - wirePct) * 10) / 10 : 0);

  function toggleMethod(key: string) {
    if (key === 'eon_base') return;
    if (enabledKeys.includes(key)) {
      enabledKeys = enabledKeys.filter((k) => k !== key);
    } else {
      enabledKeys = [...enabledKeys, key];
    }
  }

  const codeSnippet = $derived.by(() => {
    const chosen = activeMethods.filter((m) => !m.always);
    if (selectedLang === 'cpp') {
      const calls = chosen
        .map((m) => `  eon::cite::please_cite(eon::cite::CiteKey::${m.enumName});`)
        .join('\n');
      return `#include "eon/CitationsRegistry.hpp"\n\nvoid run_job(const std::filesystem::path& run_dir) {\n${calls || '  // Base citation is always active automatically'}\n  eon::cite::emit_summary(std::cerr, run_dir);\n}`;
    }
    if (selectedLang === 'rust') {
      const calls = chosen
        .map((m) => `    citations::please_cite(citations::CiteKey::${m.enumName});`)
        .join('\n');
      return `mod citations; // zero-dep AtomicU64 bitmask\n\npub fn run_job() {\n${calls || '    // Base citation is always active automatically'}\n    citations::emit_stderr(false);\n}`;
    }
    const calls = chosen.map((m) => `    please_cite("${m.key}")`).join('\n');
    return `from mypkg._citations import enable_atexit_citations, please_cite\n\nenable_atexit_citations()  # auto-silent under pytest & NO_CITE=1\n\ndef run_job():\n${calls || '    pass  # Base citation is always active automatically'}`;
  });

  const stderrBanner = $derived.by(() => {
    const lines = [
      '------------------------------------------------------------------------',
      'Please cite the following works for the methods used in this run:',
      ...activeMethods.map((m) => `  [${m.label}]  ${m.citation}  doi:${m.doi}`),
      'Full BibTeX written to: eon_citations.bib (suppress with --no-cite or NO_CITE=1)',
      '------------------------------------------------------------------------',
    ];
    return lines.join('\n');
  });

  const capnpUsageSnippet = `import { Message, unpack } from "@haozeke/capnp";
import * as M from "./generated/meerkat";

// Fetched straight from /stats.capnp.bin — zero JSON.parse
const packed = new Uint8Array(await (await fetch("/stats.capnp.bin")).arrayBuffer());
const root = Message.fromFlat(unpack(packed)).root();
const cb = M.StatsSnapshot_getCodebase(root);
console.log(M.CodebaseMetrics_getTotalCode(cb), "SLOC via tokei");`;
</script>

<div class="demo-shell">
  <div class="tab-bar" role="group" aria-label="Meerkat interactive demo">
    <button type="button" aria-pressed={activeTab === 'stats'} class:active={activeTab === 'stats'} onclick={() => (activeTab = 'stats')}>
      Project reports
    </button>
    <button type="button" aria-pressed={activeTab === 'upstream'} class:active={activeTab === 'upstream'} onclick={() => (activeTab = 'upstream')}>
      Upstream &amp; CV
    </button>
    <button type="button" aria-pressed={activeTab === 'capnp'} class:active={activeTab === 'capnp'} onclick={() => (activeTab = 'capnp')}>
      Cap'n Proto + tokei (live)
    </button>
    <button type="button" aria-pressed={activeTab === 'cite'} class:active={activeTab === 'cite'} onclick={() => (activeTab = 'cite')}>
      Citation examples
    </button>
  </div>

  {#if activeTab === 'stats'}
    <div class="panel">
      <div class="pill-row" role="group" aria-label="Project">
        {#each presets as item}
          <button type="button" class="pill" aria-pressed={item.id === preset.id} class:selected={item.id === preset.id} onclick={() => (selectedPresetId = item.id)}>
            {item.name}
          </button>
        {/each}
      </div>

      <div class="split-grid">
        <div class="preview-card" aria-live="polite">
          <div class="card-head">
            <h3>{preset.name}</h3>
            <time class="report-date" datetime={preset.date}>{preset.date}</time>
          </div>
          <p class="tagline">{preset.tagline}</p>

          <div class="kpi-row">
            <div class="kpi">
              <span class="kpi-val">{preset.downloads.toLocaleString('en-US')}</span>
              <span class="kpi-lbl">Downloads</span>
            </div>
            <div class="kpi">
              <span class="kpi-val">{preset.citations.toLocaleString('en-US')}</span>
              <span class="kpi-lbl">Citations</span>
            </div>
            <div class="kpi">
              <span class="kpi-val">{preset.stars.toLocaleString('en-US')}</span>
              <span class="kpi-lbl">GitHub stars</span>
            </div>
          </div>

          <div class="bars">
            {#each preset.channels as ch}
              <div class="bar-row">
                <div class="bar-meta">
                  <span>{ch.label}</span>
                  <strong>{ch.count.toLocaleString('en-US')}</strong>
                </div>
                <div class="bar-track">
                  <div class="bar-fill" style:width={100 * ch.count / maxChannel + '%'}></div>
                </div>
              </div>
            {/each}
          </div>
          <a href={preset.source}>Source report (JSON) <span aria-hidden="true">↗</span></a>
        </div>

        <div class="code-card">
          <div class="code-title">Example meerkat.toml</div>
          <pre><code>{preset.toml}</code></pre>
        </div>
      </div>
    </div>
  {:else if activeTab === 'upstream'}
    <div class="panel">
      <ContributionsCard data={contributionsSample} />
    </div>
  {:else if activeTab === 'capnp'}
    <div class="panel">
      <div class="split-grid">
        <div class="preview-card" aria-live="polite">
          <div class="card-head">
            <h3>Live Browser Decode: <code>/stats.capnp.bin</code></h3>
            {#if liveCapnp}
              <span class="report-date">schema v{liveCapnp.schema_version}</span>
            {/if}
          </div>
          <p class="tagline">
            Encoded in Rust (<code>capnp</code> + <code>tokei</code> crate) and decoded live in your browser using pure TypeScript <code>@haozeke/capnp</code> (<code>capnp-ts</code>).
          </p>

          {#if liveCapnp}
            <div class="kpi-row">
              <div class="kpi">
                <span class="kpi-val">{liveCapnp.wire.packed_bytes.toLocaleString('en-US')} B</span>
                <span class="kpi-lbl">Packed Cap'n Proto</span>
              </div>
              {#if jsonByteLen > 0}
                <div class="kpi">
                  <span class="kpi-val">{savedPct}% smaller</span>
                  <span class="kpi-lbl">vs {jsonByteLen.toLocaleString('en-US')} B JSON</span>
                </div>
              {/if}
              <div class="kpi">
                <span class="kpi-val">{liveCapnp.wire.decode_ms} ms</span>
                <span class="kpi-lbl">Zero-copy decode</span>
              </div>
            </div>

            {#if liveCapnp.codebase}
              <div class="stacked-bar" aria-label="Codebase language breakdown from tokei">
                {#each topLangs as lang, idx}
                  <div
                    class="stacked-seg"
                    style:width={(100 * lang.code / totalSloc) + '%'}
                    style:background={langPalette[idx % langPalette.length]}
                    title={`${lang.name}: ${lang.code.toLocaleString('en-US')} SLOC (${lang.files} files)`}
                  ></div>
                {/each}
              </div>

              <div class="bars">
                {#each topLangs.slice(0, 6) as lang, idx}
                  <div class="bar-row">
                    <div class="bar-meta">
                      <span class="lang-key">
                        <span class="swatch" style:background={langPalette[idx % langPalette.length]}></span>
                        {lang.name} ({lang.files} files)
                      </span>
                      <strong>{lang.code.toLocaleString('en-US')} SLOC</strong>
                    </div>
                  </div>
                {/each}
              </div>
            {/if}

            {#if liveCapnp.git_health}
              <p class="tagline">
                Git health: <strong>{liveCapnp.git_health.total_commits}</strong> commits ({liveCapnp.git_health.commits_90d} in 90d) · <strong>{liveCapnp.git_health.tag_count}</strong> tags (latest <code>{liveCapnp.git_health.latest_tag}</code>) · <strong>{liveCapnp.git_health.workflow_count}</strong> CI workflows{#if liveCapnp.git_health.swhid} · SWHID <code>{liveCapnp.git_health.swhid.slice(0, 20)}…</code>{/if}.
              </p>
            {/if}

            {#if liveCapnp.sustainability || liveCapnp.fairness}
              <p class="tagline">
                {#if liveCapnp.sustainability}
                  CHAOSS Bus Factor: <strong>{liveCapnp.sustainability.bus_factor}</strong>{#if liveCapnp.sustainability.openssf_score >= 0} · OpenSSF Scorecard: <strong>{liveCapnp.sustainability.openssf_score.toFixed(1)}/10</strong>{/if}{#if liveCapnp.sustainability.total_deps > 0 && liveCapnp.sustainability.libyears >= 0} · Freshness: <strong>{liveCapnp.sustainability.libyears.toFixed(1)} libyears</strong>{/if}
                {/if}
                {#if liveCapnp.sustainability && liveCapnp.fairness} · {/if}
                {#if liveCapnp.fairness}
                  FAIR4RS: <strong>{liveCapnp.fairness.passed_count}/{liveCapnp.fairness.total_count}</strong> checks passing
                {/if}
              </p>
            {/if}

            <div class="wire-links">
              <a href="/stats.capnp.bin" download>Download stats.capnp.bin ↗</a>
              <a href="/stats.json">Compare stats.json ↗</a>
            </div>
          {:else if capnpError}
            <p class="tagline">Could not decode live binary: {capnpError}</p>
          {:else}
            <p class="tagline">Fetching and unpacking <code>/stats.capnp.bin</code> with <code>@haozeke/capnp</code>…</p>
          {/if}
        </div>

        <div class="code-card">
          <div class="code-title">@haozeke/capnp (capnp-ts) Browser Decoder</div>
          <pre><code>{capnpUsageSnippet}</code></pre>
        </div>
      </div>
    </div>
  {:else}
    <div class="panel">
      <div class="controls-bar">
        <div class="pill-row" role="group" aria-label="Active scientific methods">
          {#each methods as m}
            <button
              type="button"
              class="pill"
              aria-pressed={m.always || enabledKeys.includes(m.key)}
              class:selected={m.always || enabledKeys.includes(m.key)}
              disabled={m.always}
              onclick={() => toggleMethod(m.key)}
            >
              {m.always ? '✓ ' : enabledKeys.includes(m.key) ? '✓ ' : '+ '}{m.label}
            </button>
          {/each}
        </div>
        <div class="pill-row" role="group" aria-label="Target language">
          {#each [['cpp', 'C++20'], ['rust', 'Rust'], ['python', 'Python']] as [id, lbl]}
            <button type="button" class="pill lang" aria-pressed={selectedLang === id} class:selected={selectedLang === id} onclick={() => (selectedLang = id as 'cpp' | 'rust' | 'python')}>
              {lbl}
            </button>
          {/each}
        </div>
      </div>

      <div class="split-grid">
        <div class="code-card">
          <div class="code-title">Generated Registry Usage ({selectedLang.toUpperCase()})</div>
          <pre><code>{codeSnippet}</code></pre>
        </div>
        <div class="code-card">
          <div class="code-title">Runtime stderr Banner (never corrupts stdout)</div>
          <pre><code>{stderrBanner}</code></pre>
        </div>
      </div>
    </div>
  {/if}
</div>

<style>
  .demo-shell {
    border: 1px solid color-mix(in srgb, var(--primary) 22%, transparent);
    border-radius: 14px;
    background: var(--bg);
    overflow: hidden;
    box-shadow: 0 12px 32px rgba(17, 66, 50, 0.08);
  }
  .tab-bar {
    display: flex;
    flex-wrap: wrap;
    border-bottom: 1px solid color-mix(in srgb, var(--text) 14%, transparent);
    background: var(--surface-warm);
  }
  .tab-bar button {
    flex: 1 1 13rem;
    padding: 0.95rem 1.1rem;
    border: none;
    background: transparent;
    color: var(--text-muted);
    font: 600 0.98rem/1.4 var(--sans);
    cursor: pointer;
    border-bottom: 3px solid transparent;
  }
  .tab-bar button.active {
    color: var(--primary);
    background: var(--bg);
    border-bottom-color: var(--accent);
  }
  .panel { padding: 1.5rem; display: flex; flex-direction: column; gap: 1.25rem; }
  .controls-bar { display: flex; justify-content: space-between; flex-wrap: wrap; gap: 0.75rem; }
  .pill-row { display: flex; flex-wrap: wrap; gap: 0.5rem; }
  .pill {
    padding: 0.45rem 0.9rem;
    border-radius: 999px;
    border: 1.5px solid color-mix(in srgb, var(--primary) 35%, transparent);
    background: var(--surface-warm-light);
    color: var(--text);
    font: 600 .95rem/1.4 var(--sans);
    min-height: 44px;
    cursor: pointer;
  }
  .pill.selected {
    background: var(--primary);
    border-color: var(--primary);
    color: var(--on-primary);
  }
  .pill.lang.selected {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-primary);
  }
  .pill:disabled { opacity: 0.85; cursor: default; }
  .split-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(19rem, 100%), 1fr)); gap: 1.25rem; align-items: stretch; }
  .preview-card a { align-self: flex-start; text-decoration: underline; text-underline-offset: .25em; font-weight: 600; }
  .preview-card {
    padding: 1.25rem;
    border-radius: 10px;
    background: var(--surface-warm-light);
    border: 1px solid color-mix(in srgb, var(--primary) 16%, transparent);
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
  }
  .card-head { display: flex; justify-content: space-between; align-items: center; gap: 0.5rem; flex-wrap: wrap; }
  .card-head h3 { margin: 0; font-size: 1.1rem; color: var(--heading); }
  .report-date {
    font-size: .85rem;
    font-weight: 700;
    padding: 0.2rem 0.55rem;
    border-radius: 999px;
    background: color-mix(in srgb, var(--primary) 14%, transparent);
    color: var(--heading);
  }
  .tagline { margin: 0; font-size: 0.88rem; color: var(--text-muted); }
  .kpi-row { display: flex; flex-wrap: wrap; gap: .75rem; }
  .kpi {
    flex: 1 1 4.5rem;
    border-block-start: 1px solid color-mix(in srgb, var(--text) 25%, transparent);
    padding-block-start: .4rem;
  }
  .kpi-val { display: block; font-size: 1.15rem; font-weight: 800; color: var(--heading); }
  .kpi-lbl { display: block; font-size: .85rem; color: var(--text-muted); }
  .stacked-bar {
    display: flex;
    height: 14px;
    border-radius: 999px;
    overflow: hidden;
    background: color-mix(in srgb, var(--text) 10%, transparent);
    gap: 1px;
  }
  .stacked-seg { height: 100%; min-width: 2px; }
  .lang-key { display: inline-flex; align-items: center; gap: 0.45rem; }
  .swatch { width: 10px; height: 10px; border-radius: 3px; display: inline-block; flex-shrink: 0; }
  .wire-links { display: flex; flex-wrap: wrap; gap: 1.1rem; }
  .bars { display: flex; flex-direction: column; gap: 0.45rem; }
  .bar-meta { display: flex; justify-content: space-between; font-size: 0.82rem; margin-bottom: 0.15rem; }
  .bar-track { height: 10px; border-radius: 999px; background: color-mix(in srgb, var(--text) 10%, transparent); overflow: hidden; }
  .bar-fill { background: var(--primary); height: 100%; border-radius: 999px; transition: width 0.25s ease; }
  .code-card {
    border-radius: 10px;
    background: var(--code-bg);
    color: var(--code-text);
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }
  .code-title {
    padding: 0.55rem 1rem;
    font: 600 0.78rem 'JetBrains Mono', monospace;
    color: #e4b378;
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
  }
  pre {
    margin: 0;
    padding: 1rem;
    font: 0.82rem/1.55 'JetBrains Mono', monospace;
    overflow-x: auto;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  @media (max-width: 34rem) {
    .panel, .preview-card { padding: .8rem; }
    .pill { padding-inline: .75rem; }
    .code-card, .split-grid, .preview-card { min-width: 0; }
  }
  @media (prefers-reduced-motion: reduce) { .bar-fill { transition: none; } }
</style>
