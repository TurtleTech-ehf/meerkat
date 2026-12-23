<script>
  import '@turtletech/ui/colors/css/snapper.css';
  import '@turtletech/ui/colors/css/tokens.css';
  import '@turtletech/ui/styles/landing.css';
  let { children } = $props();
</script>

{@render children()}

<style>
  :global(:root) {
    --primary: #114232;
    --primary-light: #1e6049;
    --accent: #a14a1c;
    --text-muted: #4a6054;
    --heading: #114232;
    --surface-warm: #f6efe2;
    --surface-warm-light: #faf6ea;
    --bg: #fdfbf6;
  }
  :global(html:root[data-theme="dark"]) {
    --primary: #4db698;
    --primary-light: #74cbb2;
    --accent: #f1ae7c;
    --text-muted: #bbd0c3;
    --heading: #b4e2cf;
    --surface-warm: #1a2820;
    --surface-warm-light: #14201a;
    --bg: #0d1611;
  }
  @media (prefers-color-scheme: dark) {
    :global(html:root:not([data-theme])) {
      --primary: #4db698;
      --primary-light: #74cbb2;
      --accent: #f1ae7c;
      --text-muted: #bbd0c3;
      --heading: #b4e2cf;
      --surface-warm: #1a2820;
      --surface-warm-light: #14201a;
      --bg: #0d1611;
    }
  }
  :global(::placeholder) { color: var(--text-muted); opacity: 1; }
  :global(footer.product-footer .sep) { opacity: 1; }
  @media (prefers-reduced-motion: reduce) {
    :global(html) { scroll-behavior: auto; }
  }
</style>
