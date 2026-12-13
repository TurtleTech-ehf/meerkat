<script lang="ts">
  import DarkModeToggle from '@turtletech/ui/src/lib/components/DarkModeToggle/DarkModeToggle.svelte';

  let { current }: {
    current: 'home' | 'community';
  } = $props();
</script>

<header class="masthead">
  <nav aria-label="Meerkat">
    <a class="brand" aria-current={current === 'home' ? 'page' : undefined} href="/">
      <img src="/apple-touch-icon.png" alt="" width="34" height="34" />meerkat
    </a>
    <div class="links">
      <a href="/community/" aria-current={current === 'community' ? 'page' : undefined}>Community</a>
      <a data-sveltekit-reload href="/docs/">Docs</a>
      <a href="https://antics.turtletech.us/">Antics</a>
      <a href="https://ookcite.turtletech.us/">OokCite</a>
    </div>
    <div class="settings">
      <DarkModeToggle storageKey="meerkat-theme" />
    </div>
  </nav>
</header>

<style>
  .masthead { background: var(--bg); border-bottom: 1px solid color-mix(in srgb, var(--text) 17%, transparent); position: relative; z-index: 5; }
  nav, .links, .settings, a { display: flex; align-items: center; }
  nav { width: min(66rem, 92%); margin: auto; gap: clamp(1rem, 4vw, 3rem); padding: .8rem 0; }
  .links { gap: clamp(.8rem, 3.5vw, 2rem); }
  .settings { margin-left: auto; gap: .6rem; }
  .settings :global(.theme-toggle) { position: static; width: 44px; height: 44px; }
  .settings :global(.theme-toggle:hover) { color: var(--on-primary); }
  a { color: var(--text); font-weight: 600; min-height: 44px; text-decoration: none; }
  .brand { font-size: 1.36rem; letter-spacing: -.04em; font-weight: 800; gap: .55rem; color: var(--primary); }
  img { border-radius: 50%; }
  .links a[aria-current], a:hover { color: var(--primary); text-decoration: underline; text-decoration-thickness: 2px; text-underline-offset: .4em; }
  a:focus-visible { outline: 3px solid var(--accent); outline-offset: 3px; }
  @media (max-width: 46rem) {
    nav { flex-wrap: wrap; gap: .2rem; padding: .5rem 0 .1rem; }
    .links { order: 1; width: 100%; justify-content: space-between; gap: .3rem; flex-wrap: wrap; }
  }
  @media (min-width: 46.01rem) and (min-height: 34rem) {
    .masthead { position: sticky; top: 0; }
    :global(html) { scroll-padding-top: 5.5rem; }
  }
</style>
