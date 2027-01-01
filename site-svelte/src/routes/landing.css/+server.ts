import styles from '@turtletech/ui/styles/landing.css?raw';

export const prerender = true;
export const trailingSlash = 'never';

// Keep the relative import of fonts.css. Bundling it would copy each font
// into the application in addition to the manual.
export function GET() {
  return new Response(styles, { headers: { 'Content-Type': 'text/css' } });
}
