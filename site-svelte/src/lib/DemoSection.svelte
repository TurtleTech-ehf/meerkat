<script lang="ts">
  type ProjectPreset = {
    id: string;
    name: string;
    tagline: string;
    downloads: number;
    citations: number;
    stars: number;
    channels: { label: string; count: number; color: string }[];
    toml: string;
  };

  const presets: ProjectPreset[] = [
    {
      id: 'eon',
      name: 'eOn',
      tagline: 'C++20 / Python kinetics engine (conda-forge + PyPI + GitHub + Zenodo)',
      downloads: 120856,
      citations: 135,
      stars: 112,
      channels: [
        { label: 'conda-forge', count: 114401, color: '#114232' },
        { label: 'GitHub Releases', count: 3683, color: '#2b7a5b' },
        { label: 'PyPI (pyeonclient)', count: 2532, color: '#c7622b' },
        { label: 'Zenodo', count: 240, color: '#d89b5b' },
      ],
      toml: `schema_version = 1\n\n[project]\nname = "eOn"\nslug = "eon"\nrepo = "TheochemUI/eOn"\ncitations_file = "citations.toml"\n\n[registries]\nconda_forge = ["eon"]\npypi = ["pyeonclient"]\n\n[antics]\nmode = "dashboard"\ndomain = "eondocs.org"\nembed = false`,
    },
    {
      id: 'rgpot',
      name: 'rgpot',
      tagline: 'Rust + C++ + Python RPC potentials (crates.io + PyPI)',
      downloads: 23992,
      citations: 0,
      stars: 19,
      channels: [
        { label: 'crates.io (rgpot-core)', count: 14820, color: '#114232' },
        { label: 'PyPI (rgpot)', count: 9172, color: '#c7622b' },
      ],
      toml: `schema_version = 1\n\n[project]\nname = "rgpot"\nslug = "rgpot"\nrepo = "OmniPotentRPC/rgpot"\ncitations_file = "citations.toml"\n\n[registries]\ncrates = ["rgpot-core"]\npypi = ["rgpot"]`,
    },
    {
      id: 'dseams',
      name: 'd-SEAMS',
      tagline: 'Ice & water structure engine (PyPI + Zenodo + 3 JCIM/PCCP/JCP DOIs)',
      downloads: 6875,
      citations: 21,
      stars: 118,
      channels: [
        { label: 'PyPI (pydseamslib)', count: 6420, color: '#114232' },
        { label: 'Zenodo Archive', count: 455, color: '#c7622b' },
      ],
      toml: `schema_version = 1\n\n[project]\nname = "d-SEAMS"\nslug = "seams-core"\nrepo = "d-SEAMS/seams-core"\ncitations_file = "citations.toml"\n\n[registries]\npypi = ["pydseamslib"]`,
    },
  ];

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

  let activeTab = $state<'stats' | 'cite'>('stats');
  let selectedPresetId = $state('eon');
  let selectedLang = $state<'cpp' | 'rust' | 'python'>('cpp');
  let enabledKeys = $state<string[]>(['eon_base', 'gpr_dimer', 'metatomic']);

  const preset = $derived(presets.find((p) => p.id === selectedPresetId) || presets[0]);
  const maxChannel = $derived(Math.max(...preset.channels.map((c) => c.count), 1));
  const activeMethods = $derived(methods.filter((m) => m.always || enabledKeys.includes(m.key)));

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
</script>

<div class="demo-shell">
  <div class="tab-bar" role="tablist" aria-label="Meerkat interactive demo">
    <button type="button" role="tab" aria-selected={activeTab === 'stats'} class:active={activeTab === 'stats'} onclick={() => (activeTab = 'stats')}>
      1. Zero-Telemetry /stats Snapshot
    </button>
    <button type="button" role="tab" aria-selected={activeTab === 'cite'} class:active={activeTab === 'cite'} onclick={() => (activeTab = 'cite')}>
      2. Method-Aware please_cite Codegen
    </button>
  </div>

  {#if activeTab === 'stats'}
    <div class="panel">
      <div class="pill-row">
        {#each presets as item}
          <button type="button" class="pill" class:selected={item.id === preset.id} onclick={() => (selectedPresetId = item.id)}>
            {item.name}
          </button>
        {/each}
      </div>

      <div class="split-grid">
        <div class="preview-card">
          <div class="card-head">
            <h3>{preset.name} · Adoption Snapshot</h3>
            <span class="badge-zero">0 bytes telemetry</span>
          </div>
          <p class="tagline">{preset.tagline}</p>

          <div class="kpi-row">
            <div class="kpi">
              <span class="kpi-val">{preset.downloads.toLocaleString()}</span>
              <span class="kpi-lbl">Tracked Downloads</span>
            </div>
            <div class="kpi">
              <span class="kpi-val">{preset.citations.toLocaleString()}</span>
              <span class="kpi-lbl">Scholarly Citations</span>
            </div>
            <div class="kpi">
              <span class="kpi-val">{preset.stars.toLocaleString()}</span>
              <span class="kpi-lbl">GitHub Stars</span>
            </div>
          </div>

          <div class="bars">
            {#each preset.channels as ch}
              <div class="bar-row">
                <div class="bar-meta">
                  <span>{ch.label}</span>
                  <strong>{ch.count.toLocaleString()}</strong>
                </div>
                <div class="bar-track">
                  <div class="bar-fill" style="width: {Math.max(6, Math.round((ch.count / maxChannel) * 100))}%; background: {ch.color};"></div>
                </div>
              </div>
            {/each}
          </div>
        </div>

        <div class="code-card">
          <div class="code-title">meerkat.toml</div>
          <pre><code>{preset.toml}</code></pre>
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
            <button type="button" class="pill lang" class:selected={selectedLang === id} onclick={() => (selectedLang = id as 'cpp' | 'rust' | 'python')}>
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
    flex: 1 1 16rem;
    padding: 0.95rem 1.25rem;
    border: none;
    background: transparent;
    color: var(--text-muted);
    font: 600 0.95rem inherit;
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
    font: 600 0.85rem inherit;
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
    color: #fff;
  }
  .pill:disabled { opacity: 0.85; cursor: default; }
  .split-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(19rem, 1fr)); gap: 1.25rem; align-items: stretch; }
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
  .badge-zero {
    font-size: 0.75rem;
    font-weight: 700;
    padding: 0.2rem 0.55rem;
    border-radius: 999px;
    background: color-mix(in srgb, var(--primary) 14%, transparent);
    color: var(--primary);
  }
  .tagline { margin: 0; font-size: 0.88rem; color: var(--text-muted); }
  .kpi-row { display: grid; grid-template-columns: repeat(3, 1fr); gap: 0.6rem; }
  .kpi {
    padding: 0.65rem;
    border-radius: 8px;
    background: var(--bg);
    border: 1px solid color-mix(in srgb, var(--text) 10%, transparent);
    text-align: center;
  }
  .kpi-val { display: block; font-size: 1.15rem; font-weight: 800; color: var(--heading); }
  .kpi-lbl { display: block; font-size: 0.72rem; color: var(--text-muted); }
  .bars { display: flex; flex-direction: column; gap: 0.55rem; }
  .bar-meta { display: flex; justify-content: space-between; font-size: 0.82rem; margin-bottom: 0.2rem; }
  .bar-track { height: 10px; border-radius: 999px; background: color-mix(in srgb, var(--text) 10%, transparent); overflow: hidden; }
  .bar-fill { height: 100%; border-radius: 999px; transition: width 0.25s ease; }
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
</style>
