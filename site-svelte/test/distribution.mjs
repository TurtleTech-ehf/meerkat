import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";

const root = new URL("../../dist/", import.meta.url);
const read = (path) => readFileSync(new URL(path, root), "utf8");
const { version } = JSON.parse(read("../site-svelte/package.json"));

for (const path of ["index.html", "community/index.html", "404.html"]) {
  test(path + " loads the local font sheet", () => {
    const page = read(path);
    assert.doesNotMatch(page, /fonts\.(googleapis|gstatic)\.com/);
    assert.match(page, /<link\b[^>]*href="\/fonts\.css"/);
  });

  if (path !== "404.html") {
    test(path + " names the release in its application data", () => {
      const data = read(path).match(/<script type="application\/ld\+json">([\s\S]*?)<\/script>/);
      assert.ok(data, "missing JSON-LD");
      const app = JSON.parse(data[1]);
      assert.equal(app["@type"], "SoftwareApplication");
      assert.equal(app.softwareVersion, version);
    });
  }
}

test("the landing page uses both typefaces from the manual", () => {
  const sheet = read("fonts.css");
  assert.match(sheet, /font-family: 'Atkinson Hyperlegible Next'/);
  assert.match(sheet, /font-family: 'JetBrains Mono'/);
  const sources = [...sheet.matchAll(/url\(([^)]+)\)/g)];
  assert.ok(sources.length > 0);
  for (const [, path] of sources) {
    assert.match(path, /^\/docs\/_static\/fonts\/.+\.woff2$/);
    const font = readFileSync(new URL("." + path, root));
    assert.equal(font.toString("ascii", 0, 4), "wOF2", path);
  }
});

test("the UI imports the local sheet without bundling another copy of the fonts", () => {
  assert.match(read("landing.css"), /@import ['"]\.\/fonts\.css['"]/);
  const files = readdirSync(new URL("_app/", root), { recursive: true });
  assert.deepEqual(
    files.filter((file) => /(?:atkinson-hyperlegible-next|jetbrains-mono).*\.woff2$/.test(file)),
    [],
  );
});

test("the manual prints an en dash in the copyright range", () => {
  assert.match(read("docs/index.html"), /2026(?:\u2013|&ndash;|&#8211;)present/);
});
