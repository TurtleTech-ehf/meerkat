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
    --accent: #c7622b;
    --heading: #114232;
    --surface-warm: #f6efe2;
    --surface-warm-light: #faf6ea;
    --bg: #fdfbf6;
  }
  :global([data-theme="dark"]) {
    --primary: #4db698;
    --primary-light: #74cbb2;
    --accent: #e89660;
    --heading: #b4e2cf;
    --surface-warm: #1a2820;
    --surface-warm-light: #14201a;
    --bg: #0d1611;
  }
</style>
