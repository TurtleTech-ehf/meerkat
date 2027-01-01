import styles from '@turtletech/ui/styles/fonts.css?raw';
import pins from '../../../../src/meerkat/sphinx_site/fonts.pin?raw';

export const prerender = true;
export const trailingSlash = 'never';

// The landing page and the manual share the same files. Keep the UI's
// family names and character ranges, and take the version from the pins.
export function GET() {
  const urls = new Map<string, string>();
  for (const line of pins.split('\n')) {
    const [, path] = line.trim().split(/\s+/);
    if (path?.endsWith('.woff2')) {
      urls.set(path.slice(path.lastIndexOf('/') + 1), '/docs/_static/fonts/' + path);
    }
  }

  const css = styles.replace(/url\(\.\/fonts\/([^)]+)\)/g, (_, name) => {
    const url = urls.get(name);
    if (!url) throw new Error('Missing manual font: ' + name);
    return 'url(' + url + ')';
  });
  return new Response(css, { headers: { 'Content-Type': 'text/css' } });
}
