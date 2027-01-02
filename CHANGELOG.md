# Changelog

All notable changes to `TurtleTech-ehf/meerkat` are documented here.

- - -
## [v0.14.0](https://github.com/TurtleTech-ehf/meerkat/compare/v0.13.6..v0.14.0) - 2027-01-02
#### Features
- (**sphinx**) Add post-build SHA-384 subresource integrity hashes on local static scripts and replace unsafe-inline in script-src with exact SHA-256 digests of executable inline scripts. - ([8062e2d](https://github.com/TurtleTech-ehf/meerkat/commit/8062e2d))
#### CI & Automation
- (**docs**) Keep the assembled site of each build. - ([f7744bb](https://github.com/TurtleTech-ehf/meerkat/commit/f7744bb))

- - -
## [v0.13.6](https://github.com/TurtleTech-ehf/meerkat/compare/v0.13.5..v0.13.6) - 2027-01-02
#### Bug Fixes
- (**sphinx**) Give the address of a manual a final slash, and ask for sphinx-sitemap 2.9.1. Each address in the map of a site now leads to its page. - ([8f864d3](https://github.com/TurtleTech-ehf/meerkat/commit/8f864d3))
- (**sphinx**) Give a Mermaid diagram the height of its drawing, up to 32rem. - ([d57e254](https://github.com/TurtleTech-ehf/meerkat/commit/d57e254))
- (**sphinx**) Leave out the script of doxyrest that needs jQuery. The style sheet lights up the declaration that a link leads to. - ([c05b83e](https://github.com/TurtleTech-ehf/meerkat/commit/c05b83e))
- (**site**) Send a content security policy with each page of the site. - ([67890e2](https://github.com/TurtleTech-ehf/meerkat/commit/67890e2))

- - -
## [v0.13.5](https://github.com/TurtleTech-ehf/meerkat/compare/v0.13.4..v0.13.5) - 2027-01-02
#### Bug Fixes
- (**sphinx**) Keep the proportions of a picture that gives one side. The logo of a manual keeps its shape at the height that the theme gives it. - ([37e3490](https://github.com/TurtleTech-ehf/meerkat/commit/37e3490))

- - -
## [v0.13.4](https://github.com/TurtleTech-ehf/meerkat/compare/v0.13.3..v0.13.4) - 2027-01-02
#### Bug Fixes
- (**cf-pages**) Allow the worker of MathJax and its tables in the content policy of a manual with formulas. A manual without MathJax keeps its narrow policy. - ([a21dba7](https://github.com/TurtleTech-ehf/meerkat/commit/a21dba7))

- - -
## [v0.13.3](https://github.com/TurtleTech-ehf/meerkat/compare/v0.13.2..v0.13.3) - 2027-01-02
#### Bug Fixes
- (**sphinx**) Draw the signs of a manual from a file of the site. The box beside the text names the repository, and no page asks an icon server or the GitHub interface. - ([f886cca](https://github.com/TurtleTech-ehf/meerkat/commit/f886cca))
- (**cf-pages**) Allow the address that serves the formatter of the reading switch in the content policy. - ([3925f41](https://github.com/TurtleTech-ehf/meerkat/commit/3925f41))

- - -
## [v0.13.2](https://github.com/TurtleTech-ehf/meerkat/compare/v0.13.1..v0.13.2) - 2027-01-02
#### Performance
- (**codegen-cite**) Read the citation mask before setting the bit in generated C++ and Rust citation registries so repeated calls skip exclusive cache-line writes. - ([9991e4c](https://github.com/TurtleTech-ehf/meerkat/commit/9991e4c))
#### Security
- (**site**) Upgrade to SvelteKit 3.7.0 and Vite 8. - ([107174d](https://github.com/TurtleTech-ehf/meerkat/commit/107174d))
#### Bug Fixes
- (**site**) Declare PUBLIC_MEERKAT_VERSION via defineEnvVars for SvelteKit 3. - ([afc5705](https://github.com/TurtleTech-ehf/meerkat/commit/afc5705))
#### CI & Automation
- (**macos**) Drop develop from push branches to avoid duplicate PR runs. - ([ec5e915](https://github.com/TurtleTech-ehf/meerkat/commit/ec5e915))

- - -
## [v0.13.1](https://github.com/TurtleTech-ehf/meerkat/compare/v0.13.0..v0.13.1) - 2027-01-01
#### Bug Fixes
- (**site**) Serve the same local fonts on the landing page and in the manual. Each font is fetched once. - ([f98544e](https://github.com/TurtleTech-ehf/meerkat/commit/f98544e))
- (**site**) Read the version from the release and show the copyright range on the landing page and the 404 page. - ([27dde75](https://github.com/TurtleTech-ehf/meerkat/commit/27dde75))

- - -
## [v0.13.0](https://github.com/TurtleTech-ehf/meerkat/compare/v0.12.1..v0.13.0) - 2026-12-31
#### Features
- (**sphinx**) add Agent Skills v0.2.0, security.txt, WebMCP, CF Pages output, and image dimensions - ([0fe437a](https://github.com/TurtleTech-ehf/meerkat/commit/0fe437a)) - [@HaoZeke](https://github.com/HaoZeke)
#### Bug Fixes
- (**site**) scope CF Pages _routes.json and sign security.txt - ([4d60454](https://github.com/TurtleTech-ehf/meerkat/commit/4d60454)) - [@HaoZeke](https://github.com/HaoZeke)
#### Documentation
- (**sphinx**) tighten prose and sentence-case headings across reference guides - ([3f17813](https://github.com/TurtleTech-ehf/meerkat/commit/3f17813)) - [@HaoZeke](https://github.com/HaoZeke)

- - -
## [v0.12.1](https://github.com/TurtleTech-ehf/meerkat/compare/v0.12.0..v0.12.1) - 2026-12-31
#### Bug Fixes
- (**web**) preserve HTTP 304 on /.well-known/* edge revalidation - ([d2bf6e6](https://github.com/TurtleTech-ehf/meerkat/commit/d2bf6e6)) - [@HaoZeke](https://github.com/HaoZeke)

- - -
## [v0.12.0](https://github.com/TurtleTech-ehf/meerkat/compare/v0.11.2..v0.12.0) - 2026-12-31
#### Features
- (**seo**) add 2026 discovery manifests, security.txt, and markdown negotiation - ([5a22ee4](https://github.com/TurtleTech-ehf/meerkat/commit/5a22ee4)) - [@HaoZeke](https://github.com/HaoZeke)

- - -
## [v0.11.2](https://github.com/TurtleTech-ehf/meerkat/compare/v0.11.1..v0.11.2) - 2026-12-30
#### Bug Fixes
- (**discoverability**) support dirhtml canonical URLs and preserve foreign or query sitemap entries - ([105a7e9](https://github.com/TurtleTech-ehf/meerkat/commit/105a7e94d20665da8bfa2ad89af6171ccb4b6f55)) - [@HaoZeke](https://github.com/HaoZeke)
#### Build & Packaging
- (**site**) track site-svelte package-lock.json for pinned ttech-ui - ([5d890cf](https://github.com/TurtleTech-ehf/meerkat/commit/5d890cfca8da884c5dbd20755d9cba1d258ce50f)) - [@HaoZeke](https://github.com/HaoZeke)

- - -
## [v0.11.1](https://github.com/TurtleTech-ehf/meerkat/compare/v0.11.0..v0.11.1) - 2026-12-30
#### CI & Automation
- (**site**) pin ttech-ui and capnp-ts revisions and enforce lock check - ([d37544f](https://github.com/TurtleTech-ehf/meerkat/commit/d37544feb1b86dc093a8f153f45b6a4551797ce5)) - [@HaoZeke](https://github.com/HaoZeke)

- - -
## [v0.11.0](https://github.com/TurtleTech-ehf/meerkat/compare/v0.10.4..v0.11.0) - 2026-12-30
#### Features
- (**site**) turn the visit count off from the footer - ([af60b7d](https://github.com/TurtleTech-ehf/meerkat/commit/af60b7d7b93385369cc5033e128f5c6d462f671e)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx-site**) show the badge for the switch in every manual that counts - ([8c23043](https://github.com/TurtleTech-ehf/meerkat/commit/8c230438260263bd086803f541ed58be3fb2d4f0)) - [@HaoZeke](https://github.com/HaoZeke)

- - -

## [v0.10.4](https://github.com/TurtleTech-ehf/meerkat/compare/5c2c7da5647ba7468ee365517cf48c1e9f6c1790..v0.10.4) - 2026-12-29
#### Bug Fixes
- (**site**) carry desktop menu dropdown fix into develop - ([da71ece](https://github.com/TurtleTech-ehf/meerkat/commit/da71ececdf7b6b6f386d913a3c8913f8540cd5e1)) - [@HaoZeke](https://github.com/HaoZeke)
- (**site**) widen tablet header row to 1200 px and unclip desktop menus - ([9f2f1c7](https://github.com/TurtleTech-ehf/meerkat/commit/9f2f1c740ea014b72aeeead4698ed337e78110f0)) - [@HaoZeke](https://github.com/HaoZeke)

- - -

## [v0.10.3](https://github.com/TurtleTech-ehf/meerkat/compare/eaacaa66e7dd2c9a3b40467a3e3f7ce477bd4720..v0.10.3) - 2026-12-26
#### Bug Fixes
- (**site**) carry manual menu and tablet fixes into develop - ([33b46b2](https://github.com/TurtleTech-ehf/meerkat/commit/33b46b2666bf4ad88fa5e04e724c8da3907f0258)) - [@HaoZeke](https://github.com/HaoZeke)
- (**site**) fit tablet links and open late menus toward the page - ([fc93d35](https://github.com/TurtleTech-ehf/meerkat/commit/fc93d3509a5ac153966e415828e661e0b474e7f2)) - [@HaoZeke](https://github.com/HaoZeke)
- (**site**) keep one link per configured manual section - ([309f5aa](https://github.com/TurtleTech-ehf/meerkat/commit/309f5aab63d0403a23f796431f1e6bf7420e91ae)) - [@HaoZeke](https://github.com/HaoZeke)

- - -

## [v0.10.2](https://github.com/TurtleTech-ehf/meerkat/compare/283454d831b77445f1d5fc8e30962f8d247ed863..v0.10.2) - 2026-12-26
#### Bug Fixes
- (**sphinx-site**) keep project metadata and links on repeated builds - ([78c4d85](https://github.com/TurtleTech-ehf/meerkat/commit/78c4d8501f6d31045ed9ba2ffdc0be2c203efb20)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx-site**) link to the generated member and return type pages - ([6d8de2a](https://github.com/TurtleTech-ehf/meerkat/commit/6d8de2a10f8f7228768dff648f4845dae925be69)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx-site**) keep the project settings when OokCite copies the citation - ([9b6db58](https://github.com/TurtleTech-ehf/meerkat/commit/9b6db582ea83a9e5fc27c681be85f492bab4d701)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx-site**) keep reader scripts off the Doxygen crawl index - ([1c43dcf](https://github.com/TurtleTech-ehf/meerkat/commit/1c43dcfe85f9aa74843b254537da8212fda40db5)) - [@HaoZeke](https://github.com/HaoZeke)
#### Tests
- (**sphinx-site**) isolate both builds of the same manual - ([5f54015](https://github.com/TurtleTech-ehf/meerkat/commit/5f5401559d17905ebade13ff670a951e6874b0b0)) - [@HaoZeke](https://github.com/HaoZeke)

- - -

## [v0.10.1](https://github.com/TurtleTech-ehf/meerkat/compare/v0.10.0..v0.10.1) - 2026-12-25
The Org exporter and changelog renderer in `meerkat.sphinx_site` handle percent tokens in source blocks and bare version brackets in headings without mangling output or triggering MyST cross-reference warnings.

#### Bug Fixes
- (**sphinx-site**) preserve percent tokens in Org source blocks and escape bare changelog version brackets - ([2583efb](https://github.com/TurtleTech-ehf/meerkat/commit/2583efbc48e30cc47556af82654573796c2fc2d4)) - [@HaoZeke](https://github.com/HaoZeke)

- - -

## [v0.10.0](https://github.com/TurtleTech-ehf/meerkat/compare/v0.9.0..v0.10.0) - 2026-12-25
The Sphinx set-up `meerkat.sphinx_site` writes more of a manual by itself.

- The changelog of the project is a page of the manual.
- Graphviz draws the dot blocks of Org pages.
- The directive `hero` writes the title block of a front page.
- A file `docs/NAME.pin` lists files on another server with their checksums. The build fetches them.
- A page can print the numbers of `meerkat fetch`, such as `|github.release_count|`.
- The typefaces and the script for diagrams come from the site itself. No page asks another server for them.
- Org citations work with sphinxcontrib-bibtex. The generators of Rust and Doxygen pages are found.
- An Org page has no contents list at its top. The theme shows the headings beside the page.

Install the extra `site` again, because it needs `myst-parser` now.

#### Features
- (**sphinx-site**) serve pinned files and print the statistics - ([89533aa](https://github.com/TurtleTech-ehf/meerkat/commit/89533aa0b89298ed3ef3d9bb00d246d81da1c1c7)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx-site**) show the preview picture that a page names - ([2195cc5](https://github.com/TurtleTech-ehf/meerkat/commit/2195cc534d393cd4a9deada963fc027480d1e96a)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx-site**) draw the dot blocks of Org pages - ([504b65e](https://github.com/TurtleTech-ehf/meerkat/commit/504b65ef31c34ef29ef8bdc939786a8acccb660b)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx-site**) write the citations of Org pages for sphinxcontrib-bibtex - ([289e5dc](https://github.com/TurtleTech-ehf/meerkat/commit/289e5dc020ceda585af5b5e78513587dc21a18ae)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx-site**) find the generators of Rust and Doxygen pages - ([14a5066](https://github.com/TurtleTech-ehf/meerkat/commit/14a50667e565111e922574e8a1d6cf4805bd9c41)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx-site**) add the title block of a front page - ([fe13567](https://github.com/TurtleTech-ehf/meerkat/commit/fe13567e4107721118e8da3adbb2d2439ec8e4f3)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx-site**) show the changelog, pinned pictures and the brand fonts - ([59cc09f](https://github.com/TurtleTech-ehf/meerkat/commit/59cc09f93d37a68c9e034df5cfcf93bbdc5524ac)) - [@HaoZeke](https://github.com/HaoZeke)
#### Bug Fixes
- (**sphinx-site**) wait longer for a busy server - ([ce9b46c](https://github.com/TurtleTech-ehf/meerkat/commit/ce9b46c6286bf4c57abb0768fbb2efd744ed370b)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx-site**) draw a figure without a ground of its own - ([557588a](https://github.com/TurtleTech-ehf/meerkat/commit/557588a290ff86913d5bb296717c011a88e5a9e2)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx-site**) print no contents list when a page asks for one - ([aa0923f](https://github.com/TurtleTech-ehf/meerkat/commit/aa0923fd7490f33a7c422b63da4ca6ae2e46d8a8)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx-site**) keep the link of a picture that has a twin - ([cd0f974](https://github.com/TurtleTech-ehf/meerkat/commit/cd0f97428b4bf60f292b8e719e7c4429f806c3d9)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx-site**) give the citation extension a copy of the citation - ([d1601d3](https://github.com/TurtleTech-ehf/meerkat/commit/d1601d39331b73e0791266e9a4f8094f31a2961b)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx-site**) build a manual that has no address of its own - ([21cc904](https://github.com/TurtleTech-ehf/meerkat/commit/21cc9044454784892b44ec54202fb68f4d706426)) - [@HaoZeke](https://github.com/HaoZeke)
#### Documentation
- (**sphinx-site**) say plainly what cargo doc leaves out - ([c7ca1e2](https://github.com/TurtleTech-ehf/meerkat/commit/c7ca1e2fd1ce51fa383450f3f7f2144c36988f89)) - [@HaoZeke](https://github.com/HaoZeke)

- - -
## [v0.9.0](https://github.com/TurtleTech-ehf/meerkat/compare/v0.8.1..v0.9.0) - 2026-12-25
The command `meerkat export-sbom` reads the manifests of more projects: R packages, Nim, Ruby, Emacs Lisp, Nix
flakes and container files. The bill of materials then lists what these manifests ask for.

A `meerkat.toml` without the table `[project]` is enough for it.

#### Features
- (**sbom**) read the manifests of R, Nim, Ruby, Emacs Lisp, Nix and containers - ([35e0b26](https://github.com/TurtleTech-ehf/meerkat/commit/35e0b266ebe3da52ebb943ba2cf35c4287fe76d4)) - [@HaoZeke](https://github.com/HaoZeke)
#### Bug Fixes
- (**sbom**) read a manifest that has no project table - ([cb4a4eb](https://github.com/TurtleTech-ehf/meerkat/commit/cb4a4eb134962ebf22a43ce17fc356faf386073b)) - [@HaoZeke](https://github.com/HaoZeke)

- - -
## [v0.8.1](https://github.com/TurtleTech-ehf/meerkat/compare/v0.8.0..v0.8.1) - 2026-12-25
The action `TurtleTech-ehf/meerkat/setup` works on macOS too. The action of 0.8.0 stops there, so take 0.8.1.

A release has one bill of materials for all its files, `meerkat-0.8.1.cdx.json`. Older releases have one for each
program.

#### Bug Fixes
- (**setup**) read the version with the tools of macOS too - ([da7dd7e](https://github.com/TurtleTech-ehf/meerkat/commit/da7dd7e2357848b2980b5cf46295f6d7bfccb37d)) - [@HaoZeke](https://github.com/HaoZeke)
#### Documentation
- put a full stop or a colon where a dash stood - ([3d6cbd4](https://github.com/TurtleTech-ehf/meerkat/commit/3d6cbd422caf5b5db5192f58e4a4e4d6f697abcc)) - [@HaoZeke](https://github.com/HaoZeke)
#### Build & Packaging
- (**release**) set the version with the shared script - ([6227b2e](https://github.com/TurtleTech-ehf/meerkat/commit/6227b2e1969c28469ac946b57253546be8945140)) - [@HaoZeke](https://github.com/HaoZeke)
#### CI & Automation
- (**release**) check, sign and publish with the shared steps - ([f23bf5a](https://github.com/TurtleTech-ehf/meerkat/commit/f23bf5a2e1f90e209c86041b4283cbe14d3a7d6a)) - [@HaoZeke](https://github.com/HaoZeke)

- - -
## [v0.8.0](https://github.com/TurtleTech-ehf/meerkat/compare/v0.7.4..v0.8.0) - 2026-12-25
`meerkat export-sbom` reads every lock file and manifest of a project: Rust, Python, JavaScript, conda, Zig, Fortran,
Julia and Meson. Without options it describes the project in the current directory. Older versions read one
`Cargo.lock`, and without options they gave the document the name and the repository of meerkat.

- A package without a version or a source is an error, because the document would hide it.
- The action `TurtleTech-ehf/meerkat/setup` puts the program of a release on the `PATH` of a workflow, after a check of
  where it was built.
- The workflow `stats.yml` refreshes the statistics of a repository each week and commits them, or opens a pull request.
- `extensions = ["meerkat.sphinx_site"]` sets up a whole Sphinx manual from `CITATION.cff` and `meerkat.toml`. Install it
  with the extra `site`.

#### Features
- (**ci**) refresh the statistics of any repository with one workflow - ([37193f9](https://github.com/TurtleTech-ehf/meerkat/commit/37193f9ad54400a58d5f0fdaee585cc4fc0f87b1)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sbom**) take the lock files from meerkat.toml, and install the program in a workflow - ([8bac32c](https://github.com/TurtleTech-ehf/meerkat/commit/8bac32c69b9cadf88481dfbc45a61c9973723b0c)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sbom**) read every lock file and manifest of a project - ([b5600f0](https://github.com/TurtleTech-ehf/meerkat/commit/b5600f0e9b2e5eff0464fd0347bd3366dc37fa0b)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx**) bring the pages of cargo doc, Zig and Doxygen into a manual - ([a121641](https://github.com/TurtleTech-ehf/meerkat/commit/a121641124569385b8e9e78a6d772b76b43c6352)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx**) print the icons for phones and the size of the shared picture - ([937d655](https://github.com/TurtleTech-ehf/meerkat/commit/937d655831283235897f875318fff9607c54be93)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx**) let a manual add its own entries to the navigation - ([e85bcb3](https://github.com/TurtleTech-ehf/meerkat/commit/e85bcb3259f7b1f07423d4dcb18f1c5d5ff0958c)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx**) set up a documentation site from the files of its project - ([b72a0fa](https://github.com/TurtleTech-ehf/meerkat/commit/b72a0fa77ba76d19cb2e036e520290c1ba6df631)) - [@HaoZeke](https://github.com/HaoZeke)
#### Bug Fixes
- (**deps**) read the clock with jiff - ([262e958](https://github.com/TurtleTech-ehf/meerkat/commit/262e958ace9cad77cf456e7c66b20604a2c4864f)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx**) lead the menu to the first page of a part - ([53160ac](https://github.com/TurtleTech-ehf/meerkat/commit/53160acc40bf92a65e04652fdcfbe310574b8b2e)) - [@HaoZeke](https://github.com/HaoZeke)
#### Documentation
- set up the manual with meerkat.sphinx_site - ([6b5f86b](https://github.com/TurtleTech-ehf/meerkat/commit/6b5f86b52ba22f915b43b3f6539f297e082ef970)) - [@HaoZeke](https://github.com/HaoZeke)
#### Build & Packaging
- (**deps**) add yaml-rust2 to read the YAML lock files - ([b301a6e](https://github.com/TurtleTech-ehf/meerkat/commit/b301a6edd03cf88e29257f5a5f5b718415340b68)) - [@HaoZeke](https://github.com/HaoZeke)
#### CI & Automation
- (**docs**) build the manual on each push, with warnings as errors - ([7d87a7f](https://github.com/TurtleTech-ehf/meerkat/commit/7d87a7fc6d0b00e6a372b698e5c8b315bf042db2)) - [@HaoZeke](https://github.com/HaoZeke)
- mark the repository as public - ([d1673a3](https://github.com/TurtleTech-ehf/meerkat/commit/d1673a3f5c48599dc25a50b1fd57f545e3656fd9)) - [@HaoZeke](https://github.com/HaoZeke)
- follow the shared policy for repositories - ([6c417b6](https://github.com/TurtleTech-ehf/meerkat/commit/6c417b678d2ac803d261db6dc34e9bcfe0edb7b4)) - [@HaoZeke](https://github.com/HaoZeke)
#### Refactoring
- (**sphinx**) read meerkat.toml in one place - ([d81b1eb](https://github.com/TurtleTech-ehf/meerkat/commit/d81b1eb31925b3ac9eb96514bd196bbf94e61b12)) - [@HaoZeke](https://github.com/HaoZeke)
- say in names and docstrings what comments said - ([fdf1720](https://github.com/TurtleTech-ehf/meerkat/commit/fdf1720fb4785edf38bc452f2d8f7871155c92cd)) - [@HaoZeke](https://github.com/HaoZeke)

- - -
## [v0.7.4](https://github.com/TurtleTech-ehf/meerkat/compare/v0.7.3..v0.7.4) - 2026-12-23
The binaries for Linux and macOS are attached to this release. 0.7.2 and 0.7.3 have none, because their release
workflow failed. The program and the action are the same as in 0.7.3.

#### Tests
- (**http**) keep the test server up when a client hangs up - ([27898e5](https://github.com/TurtleTech-ehf/meerkat/commit/27898e58c054afc779faba57991b180f100e2a10)) - [@HaoZeke](https://github.com/HaoZeke)
#### CI & Automation
- (**release**) build the Apple silicon binary on an Intel runner - ([dc23e58](https://github.com/TurtleTech-ehf/meerkat/commit/dc23e5807c09c9f8ac22e423832fe6162d98ebad)) - [@HaoZeke](https://github.com/HaoZeke)
- (**release**) build the binaries with the whole history - ([98f3f8c](https://github.com/TurtleTech-ehf/meerkat/commit/98f3f8c149c40d2ccb9e319fcb7fc4a9e838b95e)) - [@HaoZeke](https://github.com/HaoZeke)
- run the Rust tests on macOS before a release - ([c4962ef](https://github.com/TurtleTech-ehf/meerkat/commit/c4962ef98d3b08775d74a0fb5d2a3e13c0039f62)) - [@HaoZeke](https://github.com/HaoZeke)

- - -
## [v0.7.3](https://github.com/TurtleTech-ehf/meerkat/compare/v0.7.2..v0.7.3) - 2026-12-23
A documentation build with the extension `meerkat.sphinx_discoverability` changes only the addresses in
`sitemap.xml` and adds missing dates. 0.7.2 and older wrote the file anew: links to other languages and images came out
empty, and a sitemap index lost all its entries. Build such a site again.

- A sitemap that cannot be read, or that has a document type, stays as it is. The build goes on, and a warning names the file.
- The documentation said to use the action as `@v1`, and that tag is v0.4.3. Name the release instead:
  `uses: TurtleTech-ehf/meerkat@v0.7.3`.

#### Bug Fixes
- (**sitemap**) change only addresses and missing dates - ([fada5e8](https://github.com/TurtleTech-ehf/meerkat/commit/fada5e89041e1ef456e02451aba0a8faa0f61d69)) - [@HaoZeke](https://github.com/HaoZeke)
#### Documentation
- recommend the current release instead of v1 - ([3dba974](https://github.com/TurtleTech-ehf/meerkat/commit/3dba974017c9877c82cb91d6cf15a8918116da60)) - [@HaoZeke](https://github.com/HaoZeke)
#### CI & Automation
- audit history for files at or above 1M - ([bc5dddf](https://github.com/TurtleTech-ehf/meerkat/commit/bc5dddf04dbd7e43293f0ad178a64286b623afe5)) - [@HaoZeke](https://github.com/HaoZeke)

- - -
## [v0.7.2](https://github.com/TurtleTech-ehf/meerkat/compare/v0.7.1..v0.7.2) - 2026-12-23
A report leaves out a figure that could not be measured, or shows `n/a`. Older versions showed 0 or a wrong number.

- `actions/checkout` fetches only the last commit. Set `fetch-depth: 0` in that step to get the figures about commits,
  authors and tags, the bus factor and the new contributors.
- The age of the dependencies counts all of them, and the versions come from the index of crates.io. When the index does not
  answer, the last total stays with its date and the command ends with exit code 3.

#### Bug Fixes
- (**codebase**) leave out the history of a shallow clone - ([804bd96](https://github.com/TurtleTech-ehf/meerkat/commit/804bd9645d0431cc89418ac882a5c46bdaf061ad)) - [@HaoZeke](https://github.com/HaoZeke)
- (**http**) name the version of the package in every request - ([ddbdcd1](https://github.com/TurtleTech-ehf/meerkat/commit/ddbdcd10c3bdeadf757734a2ae7d8972fbbd3e2f)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sustainability**) show only figures that were measured - ([8b9380f](https://github.com/TurtleTech-ehf/meerkat/commit/8b9380fc6cee1502a50a20849bc449e99f6d1b5e)) - [@HaoZeke](https://github.com/HaoZeke)

- - -
## [v0.7.1](https://github.com/TurtleTech-ehf/meerkat/compare/v0.7.0..v0.7.1) - 2026-12-23
For workflows and scripts:

- `fetch`, `rollup` and `contributions` end with exit code 3 when a source did not answer. All files are written, and the
  last figures stay with their date. The action turns this into a warning and sets its output `complete` to `false`;
  with `fail-on-incomplete: true` it fails. A script that calls the program under `set -e` has to allow the code 3.
- A redirect is followed only within the same site or to a host that the manifest names. A project report that moved to
  another domain needs the new address in `stats_json_url` or `docs_url`. Until then its last figures stay.
- A source that never answered shows `n/a` instead of 0.

A repository that is private, or that GitHub does not confirm as public, is taken off all pages by the first run of this
version. The history of the published site still holds the older pages.

A license that is not recognized is left out of the exported metadata. Before, it became MIT, and the LGPL became the GPL:
export files that were made with an older version again.

#### Security
- (**http**) follow a redirect only to a host that is expected - ([2d36470](https://github.com/TurtleTech-ehf/meerkat/commit/2d364705bfb790457aefa721972715b757b27d5b)) - [@HaoZeke](https://github.com/HaoZeke)
#### Bug Fixes
- (**citations**) keep every text inside its literal or field - ([33e15a7](https://github.com/TurtleTech-ehf/meerkat/commit/33e15a75a48411f34117b64de5bf18038065adef)) - [@HaoZeke](https://github.com/HaoZeke)
- (**conda-forge**) count packages with a very long file list - ([8af6483](https://github.com/TurtleTech-ehf/meerkat/commit/8af6483638e067cc8b17177172eb97257884936f)) - [@HaoZeke](https://github.com/HaoZeke)
- (**config**) refuse an output path that names no file - ([20284ee](https://github.com/TurtleTech-ehf/meerkat/commit/20284eeef1cadbc1078694f13f4d8a0f192ff511)) - [@HaoZeke](https://github.com/HaoZeke)
- (**contributions**) keep good numbers when a search comes back empty - ([beb6bc6](https://github.com/TurtleTech-ehf/meerkat/commit/beb6bc6d004fa246043eb734901dac2b84d0fc6e)) - [@HaoZeke](https://github.com/HaoZeke)
- (**contributions**) take names off the page that are not known to be public - ([8d320cc](https://github.com/TurtleTech-ehf/meerkat/commit/8d320cc5ced038061d8b75c3b7816f0674fe8d47)) - [@HaoZeke](https://github.com/HaoZeke)
- (**cv**) keep the HTML component readable inside a dark page - ([8b2d126](https://github.com/TurtleTech-ehf/meerkat/commit/8b2d126c50363c8990bd7590762384bd4d5756fe)) - [@HaoZeke](https://github.com/HaoZeke)
- (**docs**) make notice titles, signatures and marked code lines readable - ([92dffe0](https://github.com/TurtleTech-ehf/meerkat/commit/92dffe049ea2d78db5755a5d70ea202bf53d9853)) - [@HaoZeke](https://github.com/HaoZeke)
- (**docs**) make the search hint, list numbers and heading links readable - ([e7202cf](https://github.com/TurtleTech-ehf/meerkat/commit/e7202cfa1de37880b13a00c9a1d089ae957e6056)) - [@HaoZeke](https://github.com/HaoZeke)
- (**http**) keep repository names out of the log - ([c701221](https://github.com/TurtleTech-ehf/meerkat/commit/c701221d5f5cac5376c934b3ad732f849b645f8a)) - [@HaoZeke](https://github.com/HaoZeke)
- (**metadata**) export a license only when it is known - ([a0deb76](https://github.com/TurtleTech-ehf/meerkat/commit/a0deb7668991d383caf0bd88b3d0362b185b3be5)) - [@HaoZeke](https://github.com/HaoZeke)
- (**pypi**) show the version of a project with very many files - ([a228a2c](https://github.com/TurtleTech-ehf/meerkat/commit/a228a2c2677acbf9e92010f2ae32b841da10e9ef)) - [@HaoZeke](https://github.com/HaoZeke)
- (**rollup**) keep the figures of projects with the same slug apart - ([00badb8](https://github.com/TurtleTech-ehf/meerkat/commit/00badb82d30002cf50f662d32cb71b01a2454a57)) - [@HaoZeke](https://github.com/HaoZeke)
- (**site**) make the filter hint and footer separators readable - ([a521e18](https://github.com/TurtleTech-ehf/meerkat/commit/a521e1850b327c5aba5895c4d49e1f0793b3ec72)) - [@HaoZeke](https://github.com/HaoZeke)
- (**sphinx**) put the head tags on pages of every theme - ([5a755b7](https://github.com/TurtleTech-ehf/meerkat/commit/5a755b71e89fd11c7e3f08b309ec951630b85b59)) - [@HaoZeke](https://github.com/HaoZeke)
- (**stats**) show and report a source that did not answer - ([bbf16c3](https://github.com/TurtleTech-ehf/meerkat/commit/bbf16c38680900b762af385d2d9ae1db1e66ace4)) - [@HaoZeke](https://github.com/HaoZeke)
#### Documentation
- (**cv**) correct the render-cv commands - ([960be5f](https://github.com/TurtleTech-ehf/meerkat/commit/960be5f5e867e65e364bdb39e928a4389693f8d6)) - [@HaoZeke](https://github.com/HaoZeke)

- - -
## [v0.7.0](https://github.com/TurtleTech-ehf/meerkat/compare/v0.6.0..v0.7.0) - 2026-12-22
Numbers that were measured once no longer drop to zero: a source, a repository or a project report that does not
answer keeps its last figures and is marked `cached`.

Refused now, with a message that names the entry:

- a URL with a user name or password in it, a redirect to plain http, and a `repo` that is not `owner/name`. Nothing is
  requested, and the last numbers stay.
- a manifest that reads or writes outside its own directory, and a `widget_url` that is not the widget page of the
  configured Antics host.
- in `codegen-cite`, a namespace or key that is no identifier and a `bibtex_filename` with a path.

In the Rust crate `generate_cpp_header` and `generate_python_module` return a `Result`, and `RollupProject` has the new
field `citations_by_doi`.

#### Security
- (**action**) pass the inputs as environment variables - ([02cbebe](https://github.com/TurtleTech-ehf/meerkat/commit/02cbebe7c593a42b3dacb0b232066b0e10fe79f1)) - [@HaoZeke](https://github.com/HaoZeke)
- (**antics**) accept only the widget page in Python manifests - ([e177142](https://github.com/TurtleTech-ehf/meerkat/commit/e1771428ae43dd841fd5c765c755f7be13ab28f6)) - [@HaoZeke](https://github.com/HaoZeke)
- (**antics**) accept only the widget page of a dashboard - ([e4a9e6e](https://github.com/TurtleTech-ehf/meerkat/commit/e4a9e6ec91387d6a15ac6f8782f5c663cd5e0ba7)) - [@HaoZeke](https://github.com/HaoZeke)
- (**antics**) keep requests on the configured aggregate route - ([05335e4](https://github.com/TurtleTech-ehf/meerkat/commit/05335e41036cb8a8b66adaf60902ca1f138a08b2)) - [@HaoZeke](https://github.com/HaoZeke)
- (**citations**) generate code from plain names only in Python - ([8e039ba](https://github.com/TurtleTech-ehf/meerkat/commit/8e039baf1565ad4bcb422da2b79d32a85599e9a6)) - [@HaoZeke](https://github.com/HaoZeke)
- (**citations**) generate code from plain names only - ([49d4e3e](https://github.com/TurtleTech-ehf/meerkat/commit/49d4e3e0e26dd2151d5312482f67fef80b984082)) - [@HaoZeke](https://github.com/HaoZeke)
- (**codebase**) read only the start of a regular license file - ([5d8797e](https://github.com/TurtleTech-ehf/meerkat/commit/5d8797efeae4abaca44d69e251dd2ef93a984422)) - [@HaoZeke](https://github.com/HaoZeke)
- (**collectors**) keep Python requests on the intended routes - ([d23be58](https://github.com/TurtleTech-ehf/meerkat/commit/d23be584111afa082056b6be4d205c6b4d7a7f5c)) - [@HaoZeke](https://github.com/HaoZeke)
- (**config**) keep Python manifests to files of their own project - ([2905dfa](https://github.com/TurtleTech-ehf/meerkat/commit/2905dfa8a939e847a537cea31ec6a1199b26ac9c)) - [@HaoZeke](https://github.com/HaoZeke)
- (**config**) keep manifests to files of their own project - ([cfeb255](https://github.com/TurtleTech-ehf/meerkat/commit/cfeb2552708cc4918f998d2526f3f822d5371c7d)) - [@HaoZeke](https://github.com/HaoZeke)
- (**contributions**) publish only public repositories from Python - ([07624aa](https://github.com/TurtleTech-ehf/meerkat/commit/07624aa1b1d0a0f5a27b8ab514aa1c47c143d011)) - [@HaoZeke](https://github.com/HaoZeke)
- (**contributions**) publish public repositories only - ([8d9695c](https://github.com/TurtleTech-ehf/meerkat/commit/8d9695c068a9dd69fa3ccd121ca92c60bb1803f4)) - [@HaoZeke](https://github.com/HaoZeke)
- (**cv**) keep snapshot values from becoming code in Python CV files - ([ee0dbc3](https://github.com/TurtleTech-ehf/meerkat/commit/ee0dbc3c2883b14f223cf4163edf192466919126)) - [@HaoZeke](https://github.com/HaoZeke)
- (**cv**) keep snapshot values from becoming code in CV files - ([aecd720](https://github.com/TurtleTech-ehf/meerkat/commit/aecd72003b840ff4680df179811975aa832d0b28)) - [@HaoZeke](https://github.com/HaoZeke)
- (**github**) ask only about owner/name repositories - ([114fe85](https://github.com/TurtleTech-ehf/meerkat/commit/114fe85c5d006eb4e03a9f0ee39c013aeb0c2eb5)) - [@HaoZeke](https://github.com/HaoZeke)
- (**http**) bring the Python client under the same URL policy - ([26fdf6a](https://github.com/TurtleTech-ehf/meerkat/commit/26fdf6a3074649900ac53f1fcffba3efa866c4d2)) - [@HaoZeke](https://github.com/HaoZeke)
- (**http**) hold every redirect hop to the URL policy - ([1b735d4](https://github.com/TurtleTech-ehf/meerkat/commit/1b735d4e3efd31cd375b460ad559f9f0c2b331e0)) - [@HaoZeke](https://github.com/HaoZeke)
- (**render**) keep outside values out of Python page markup - ([afad9b9](https://github.com/TurtleTech-ehf/meerkat/commit/afad9b97bff7e3f009c15e21a492b63bedaa52df)) - [@HaoZeke](https://github.com/HaoZeke)
- (**render**) keep outside values from becoming page markup - ([49e9f38](https://github.com/TurtleTech-ehf/meerkat/commit/49e9f384c272b7db35fd2215f2e8a3b4bd830c8d)) - [@HaoZeke](https://github.com/HaoZeke)
#### Bug Fixes
- (**antics**) read panels without traffic in the Python client too - ([c232633](https://github.com/TurtleTech-ehf/meerkat/commit/c23263348238c3c62975a60ee03715a2e823fcde)) - [@HaoZeke](https://github.com/HaoZeke)
- (**antics**) read a dashboard that is shared without its traffic - ([e9c173a](https://github.com/TurtleTech-ehf/meerkat/commit/e9c173ab5b7df884c75cd80d5ff1186104f2857e)) - [@HaoZeke](https://github.com/HaoZeke)
- (**badges**) keep the whole name inside the Meerkat badge - ([a94731b](https://github.com/TurtleTech-ehf/meerkat/commit/a94731b6eeba6fbcecfd397abfdf22dda9aa9338)) - [@HaoZeke](https://github.com/HaoZeke)
- (**citations**) ask DataCite from the Python client too - ([0f77247](https://github.com/TurtleTech-ehf/meerkat/commit/0f7724788841ee6b3112abfc5c984cba1e1d359c)) - [@HaoZeke](https://github.com/HaoZeke)
- (**citations**) keep the C++ mask within 64 bits - ([cea08d2](https://github.com/TurtleTech-ehf/meerkat/commit/cea08d2e102e225ce41ff10cdd65913a453fe2cc)) - [@HaoZeke](https://github.com/HaoZeke)
- (**citations**) look up a DOI with all of its characters - ([0adb166](https://github.com/TurtleTech-ehf/meerkat/commit/0adb1661e580d59f348234efc181d3329749665c)) - [@HaoZeke](https://github.com/HaoZeke)
- (**collectors**) keep measured counters in the Python client - ([5c6f7be](https://github.com/TurtleTech-ehf/meerkat/commit/5c6f7bede7b9fccdab45f4e550a957756366cf45)) - [@HaoZeke](https://github.com/HaoZeke)
- (**collectors**) keep the last counter a reply does not carry - ([4c8d5a0](https://github.com/TurtleTech-ehf/meerkat/commit/4c8d5a014f7298ba3b6f9f00f4a8d26ce37dc164)) - [@HaoZeke](https://github.com/HaoZeke)
- (**config**) refuse list entries that are not text - ([0b6a050](https://github.com/TurtleTech-ehf/meerkat/commit/0b6a0508cf90f55e26df6b1ca541e6d24ea04e1e)) - [@HaoZeke](https://github.com/HaoZeke)
- (**contributions**) mark a project with nothing to look up as skipped - ([8a28442](https://github.com/TurtleTech-ehf/meerkat/commit/8a2844212085b9db37dcc6f0d866f249a2e34dd9)) - [@HaoZeke](https://github.com/HaoZeke)
- (**contributions**) follow a renamed repository in the Python client - ([5dea725](https://github.com/TurtleTech-ehf/meerkat/commit/5dea725858096fb65f4237025a7a3ce5b3f7089d)) - [@HaoZeke](https://github.com/HaoZeke)
- (**contributions**) follow a renamed repository to its current name - ([da4017a](https://github.com/TurtleTech-ehf/meerkat/commit/da4017aa9775ca4ae9a7f55999cadeafc3f0cf7d)) - [@HaoZeke](https://github.com/HaoZeke)
- (**contributions**) distrust a reply that GitHub cut short - ([0f96dd9](https://github.com/TurtleTech-ehf/meerkat/commit/0f96dd9e3142e3d3515d9f64e973f7f11cf1d789)) - [@HaoZeke](https://github.com/HaoZeke)
- (**contributions**) keep projects a Python discovery could not see - ([d6b5aff](https://github.com/TurtleTech-ehf/meerkat/commit/d6b5aff1499b4aa52c18b84e1321f27782b807ef)) - [@HaoZeke](https://github.com/HaoZeke)
- (**contributions**) read the Python committer rank past page one - ([ca7b99e](https://github.com/TurtleTech-ehf/meerkat/commit/ca7b99e9dde54c3cbd2ee5fa0e756d6e7fe9df84)) - [@HaoZeke](https://github.com/HaoZeke)
- (**contributions**) leave other forges alone in the Python client - ([9fdc166](https://github.com/TurtleTech-ehf/meerkat/commit/9fdc166b3a196847741dcfc76da4fd53b51745b7)) - [@HaoZeke](https://github.com/HaoZeke)
- (**contributions**) keep measured numbers in the Python client - ([a70b708](https://github.com/TurtleTech-ehf/meerkat/commit/a70b70865d3be48048024fd43d4918dff8788af0)) - [@HaoZeke](https://github.com/HaoZeke)
- (**contributions**) let monthly download counts go down - ([31b1062](https://github.com/TurtleTech-ehf/meerkat/commit/31b10626a9cc0f7543add8fcefa45a205b0a71ac)) - [@HaoZeke](https://github.com/HaoZeke)
- (**contributions**) do not panic on a date before GitHub existed - ([ff77a9a](https://github.com/TurtleTech-ehf/meerkat/commit/ff77a9adda421066a6e348349575e420cfeb7900)) - [@HaoZeke](https://github.com/HaoZeke)
- (**contributions**) keep projects that a discovery could not see - ([79c24df](https://github.com/TurtleTech-ehf/meerkat/commit/79c24dfc114a819ca108b251f7d124b7002afc37)) - [@HaoZeke](https://github.com/HaoZeke)
- (**contributions**) read the committer rank past the first page - ([a776e01](https://github.com/TurtleTech-ehf/meerkat/commit/a776e018ff6631faf5d5ab162557bcc0495c9d5b)) - [@HaoZeke](https://github.com/HaoZeke)
- (**contributions**) keep the last numbers of an incomplete reply - ([6f48f7d](https://github.com/TurtleTech-ehf/meerkat/commit/6f48f7dec9d9b896cc98ca54e3bd57bf21747af4)) - [@HaoZeke](https://github.com/HaoZeke)
- (**cv**) count only projects that pass the minimum in Python headlines - ([b0176d0](https://github.com/TurtleTech-ehf/meerkat/commit/b0176d003bcdce15061fa6099ef9e439b8bfe92e)) - [@HaoZeke](https://github.com/HaoZeke)
- (**cv**) count only projects that pass the minimum in the headline - ([2f6ee92](https://github.com/TurtleTech-ehf/meerkat/commit/2f6ee92f2c3dce3414faa9858c253970cc9b2a57)) - [@HaoZeke](https://github.com/HaoZeke)
- (**fetch**) publish the npm and CRAN totals from Python too - ([1ad1d09](https://github.com/TurtleTech-ehf/meerkat/commit/1ad1d09f34ac94b967e91fefe959d2cd05e51f8e)) - [@HaoZeke](https://github.com/HaoZeke)
- (**fetch**) replace published files in one step - ([fc01300](https://github.com/TurtleTech-ehf/meerkat/commit/fc01300e1695086d5c8167f9f7a3bce1b29c5630)) - [@HaoZeke](https://github.com/HaoZeke)
- (**fetch**) continue from the newest published copy - ([f1ceccc](https://github.com/TurtleTech-ehf/meerkat/commit/f1ceccc0811858f2be7bf1923e1e091bd8d58ca9)) - [@HaoZeke](https://github.com/HaoZeke)
- (**github**) count the releases past page one in the Python client - ([2b710ff](https://github.com/TurtleTech-ehf/meerkat/commit/2b710ff6c59bee9ab0f88c5072161a6bf7975e8b)) - [@HaoZeke](https://github.com/HaoZeke)
- (**github**) count the releases past the first page - ([93548c0](https://github.com/TurtleTech-ehf/meerkat/commit/93548c0607ddcdbb2e3420f64dabdff71d8384b1)) - [@HaoZeke](https://github.com/HaoZeke)
- (**http**) keep a fetched body when a parallel request misses - ([38a1631](https://github.com/TurtleTech-ehf/meerkat/commit/38a1631e85aa71cf00c48e58f1e323829b51ff1f)) - [@HaoZeke](https://github.com/HaoZeke)
- (**output**) replace contribution and rollup files in one step - ([3d78f78](https://github.com/TurtleTech-ehf/meerkat/commit/3d78f7874a0e661ba626fd0a8c4634da40bc19e1)) - [@HaoZeke](https://github.com/HaoZeke)
- (**rollup**) keep the last report in the Python rollup too - ([88729fe](https://github.com/TurtleTech-ehf/meerkat/commit/88729feedb00ce191d5d8360b6f4e120c8894da0)) - [@HaoZeke](https://github.com/HaoZeke)
- (**rollup**) keep the last report of a project that does not answer - ([3c1a0f6](https://github.com/TurtleTech-ehf/meerkat/commit/3c1a0f61381b89c92bd7fae97140a73cc425e533)) - [@HaoZeke](https://github.com/HaoZeke)
- (**totals**) saturate sums of published counters - ([8075e60](https://github.com/TurtleTech-ehf/meerkat/commit/8075e6000993ec2f98080b73571798f0459f8a9b)) - [@HaoZeke](https://github.com/HaoZeke)
- (**wire**) keep absent and zero contribution totals apart - ([c035ffd](https://github.com/TurtleTech-ehf/meerkat/commit/c035ffd685cb1f946cc7513a560209e15e7c6a64)) - [@HaoZeke](https://github.com/HaoZeke)
#### Documentation
- (**action**) say that the job has to commit the files - ([6ee63c1](https://github.com/TurtleTech-ehf/meerkat/commit/6ee63c10e3b6c6d64a2917d8102e14d6bec83375)) - [@HaoZeke](https://github.com/HaoZeke)
- name the current release in the quickstart and citation files - ([426512d](https://github.com/TurtleTech-ehf/meerkat/commit/426512dcf1dac9c851baa8dd3c0503537a503364)) - [@HaoZeke](https://github.com/HaoZeke)
#### Tests
- (**rollup**) continue contributions from the newest copy - ([d46bbd0](https://github.com/TurtleTech-ehf/meerkat/commit/d46bbd00deaa5a11f6731b4cfa71bd14b4356cd3)) - [@HaoZeke](https://github.com/HaoZeke)
#### Build & Packaging
- (**release**) set the version in every file that names it - ([c302188](https://github.com/TurtleTech-ehf/meerkat/commit/c302188b11ec5a338e30681700f936e333972197)) - [@HaoZeke](https://github.com/HaoZeke)
#### CI & Automation
- (**commit-lint**) run the commit check in this repository - ([6482c5d](https://github.com/TurtleTech-ehf/meerkat/commit/6482c5d03a2b3a98cb16c0c2ed7b913b59fcd46a)) - [@HaoZeke](https://github.com/HaoZeke)
- (**release**) find the notes of a version in the changelog - ([1f6b842](https://github.com/TurtleTech-ehf/meerkat/commit/1f6b842c913e6138cef2fca466c867e1c257acdd)) - [@HaoZeke](https://github.com/HaoZeke)
- (**stats**) commit the weekly snapshot - ([8b3fbe4](https://github.com/TurtleTech-ehf/meerkat/commit/8b3fbe45935f9a4ee8232269bbc870989a56115c)) - [@HaoZeke](https://github.com/HaoZeke)
#### Refactoring
- (**citations**) compile the citation patterns once - ([559556b](https://github.com/TurtleTech-ehf/meerkat/commit/559556b8dfbb9df73435aec25e65abd8de832c79)) - [@HaoZeke](https://github.com/HaoZeke)
- (**cv**) set the optional resume field in place - ([ce3ea4d](https://github.com/TurtleTech-ehf/meerkat/commit/ce3ea4df3f1be665c4983fdc704e29f838de688a)) - [@HaoZeke](https://github.com/HaoZeke)
- (**fair**) match on the archive identifier itself - ([bc0798f](https://github.com/TurtleTech-ehf/meerkat/commit/bc0798f9d291eea0fca20daa3c570936adc5067c)) - [@HaoZeke](https://github.com/HaoZeke)
- (**standards**) set the optional export fields in place - ([3592e21](https://github.com/TurtleTech-ehf/meerkat/commit/3592e2144090b9a0c013bf8dcf231b3afb661e46)) - [@HaoZeke](https://github.com/HaoZeke)

- - -
## [v0.6.0](https://github.com/TurtleTech-ehf/meerkat/compare/cb49a79507947fb6a3983b5b3de17855f439b73e..v0.6.0) - 2026-12-18
#### Features
- (**sphinx**) add Antics, Snapper, and expanded ecosystem discoverability - ([cb49a79](https://github.com/TurtleTech-ehf/meerkat/commit/cb49a79507947fb6a3983b5b3de17855f439b73e)) - [@HaoZeke](https://github.com/HaoZeke)

- - -

## [v0.5.0](https://github.com/TurtleTech-ehf/meerkat/compare/6c42b8f833bedfc86825c36135bbb10c1cbadae2..v0.5.0) - 2026-12-17
#### Features
- (**sphinx**) add reusable sphinx_discoverability extension and test suite - ([0963623](https://github.com/TurtleTech-ehf/meerkat/commit/0963623e8f2371829f1fff3cfbe81ea313786e5d)) - [@HaoZeke](https://github.com/HaoZeke)
#### Documentation
- (**changelog**) add Cocogitto release delimiter - ([d289f6e](https://github.com/TurtleTech-ehf/meerkat/commit/d289f6e49b8093c71cd15c342eacba5868dfe8a6)) - [@HaoZeke](https://github.com/HaoZeke)

- - -


## 0.4.2 - 2026-12-14

### Performance & Hardening

- **Single-pass Git & parallel codebase analytics**: collapsed `collect_git_health` into a single `git log` pass overlapped via `rayon::join` with `git tag` and `tokei::Languages::get_statistics` (eliminating upfront `git rev-parse` overhead on normal repos). Local `meerkat code-stats --path .` median latency dropped from **2,655.0 ms → 465.3 ms** (**5.71x faster**).
- **Release binary optimization**: thin-LTO, single codegen unit, symbol stripping, and `panic = "abort"` reduced the `x86_64-unknown-linux-gnu` release binary from **14.21 MB (13.55 MiB) → 9.90 MB (9.44 MiB)** (**30.3% smaller**).
- **Cross-stack HTTP & wire security hardening**:
  - Rust (`rust/src/http.rs`) & Python (`src/meerkat/http.py`) parity for `validate_remote_url` (HTTPS-only remote guard with loopback exception for tests; blocks `file://`, `ftp://`, plaintext remote HTTP, control/CRLF injection, and oversized URLs), 16 MiB response body cap, bounded `429`/`5xx` retries respecting `Retry-After`, and in-memory URL dedup cache in Rust.
  - Explicit Cap'n Proto `ReaderOptions` DoS limits (`traversal_limit_in_words`, `nesting_limit`) + 32 MiB `MAX_WIRE_BYTES` guard before buffer allocation across all 5 decoders (`rust/src/wire.rs`).
  - Atomic sibling-temp write-then-rename (`atomic_write`) across CLI/fetch/rollup artifact writers.
- **Multi-year GraphQL contribution discovery & batched verification**: Rust + Python parity for multi-year GitHub GraphQL auto-discovery, batched repository PR/review verification, selective committer-rank fetching, and rich CV / Svelte `<ContributionsCard />` updates.
- **Adversarial verification**: added Rust integration test (`hardening_url_validation_wire_dos_guards_atomic_write_and_git_parsers`) and Python test (`test_http_url_validation_and_rejection`); zero warnings under `cargo clippy --locked --all-targets -- -D warnings`.

## 0.4.1 - 2026-12-14

### Added

- **Upstream open-source contributions & CV components (full cross-stack parity)**:
  - Rust & Python parity for `meerkat contributions --manifest <path>` and `meerkat render-cv --in <json|capnp.bin> --format <latex|typst|org|markdown|json-resume|html|prose>`, plus embedded `"Contributions to Other Projects"` sections inside `meerkat rollup` that keep upstream project stars and package downloads strictly separate from owned-project totals.
  - Self-reviews explicitly excluded (`reviewed-by:{handle} -author:{handle}`), clickable GitHub provenance links, committer rank (`#N committer`), attached upstream package reach (`crates`, `pypi`, `conda_forge`, `npm`, `cran`), grouped dual-bar SVG chart, and resilient cached fallback.
  - Interactive Svelte 5 `<ContributionsCard />` component and `"Upstream & CV"` demo tab in `site-svelte`, plus `decodeContributionsSnapshotPacked()` in `@haozeke/capnp` with 3-way Rust / C++ `capnp` / TypeScript wire parity (`site-svelte/static/contributions.capnp.bin`).
  - `meerkat convert` and `meerkat inspect` auto-discrimination for `StatsSnapshot`, `ContributionsSnapshot`, and `PortfolioRollup`, plus `mode: contributions` in `action.yml`, `examples/contributions.toml`, and `docs/source/contributions.rst`.

### Changed & Hardened

- **Hardened pooled HTTP client & parallel collection**: single persistent `ureq::Agent` with connection pooling and TLS reuse, `rayon` parallel fetching, and size-optimized release profile (`lto = "thin"`, `strip = "symbols"`, `panic = "abort"`).
- **CI & linting**: SHA-pinned GitHub Actions across `ci.yml`, `ci_docs.yml`, and `update_stats.yml`, and zero-warning `cargo clippy --locked --all-targets -- -D warnings`.

## 0.4.0 - 2026-12-14

### Added

- **Downstream dependency impact** (`ecosyste.ms` + `deps.dev`): `dependent_packages`, `dependent_repos`, and `direct_dependents` collected for crates.io, PyPI, and npm and aggregated into `SnapshotTotals` and `PortfolioRollup`.
- **FAIR4RS standards interop** (`meerkat export-metadata`): export CFF 1.2.0 (`CITATION.cff`), CodeMeta v3.1 JSON-LD (`codemeta.json`), BibLaTeX `@software`, and Software Heritage archival snapshot `SWHID` (`archive.softwareheritage.org`).
- **CHAOSS sustainability & supply-chain security** (`SustainabilityMetrics`): local Git Bus Factor (50% commit share), new contributors (90d / 365d), OpenSSF Scorecard (`api.securityscorecards.dev`), and Cargo dependency freshness in Libyears.
- **Automated FAIR4RS readiness checklist** (`meerkat fair-check`): 8 transparent FAIR-IMPACT FRSM-01..FRSM-08 checks encoded directly in `FairnessReport` (`stats.capnp.bin` & `stats.json`).
- **Interdisciplinary scholarly impact**: DataCite software DOI citation counts (`api.datacite.org`) merged with Crossref & OpenAlex, plus OpenAlex citing-work research fields and FAIRSECO-style pure-SVG field radar (`*_fields.svg`).
- **RO-Crate 1.1 & deterministic CycloneDX 1.6 SBOMs** (`meerkat export-rocrate`, `meerkat export-sbom`): export W3C RO-Crate 1.1 JSON-LD bundles and reproducible CycloneDX 1.6 SBOMs (`Cargo.lock` PURLs + binary SHA-256 + `actions/attest-sbom` compatibility, modelled on `stackhands/eb-local`).
- **Upstream open-source contributions & academic CV generator** (`meerkat contributions`, `meerkat cv`): track merged/reviewed PRs and committer rank on external repos without polluting owned-project download totals, and export LaTeX, Typst, Org-mode, Markdown, or JSON CV sections.
- **Hardened cross-platform release workflow** (`.github/workflows/release.yml`): SHA-pinned actions, `origin/main` ancestry guard, `x86_64-unknown-linux-gnu` / `aarch64-unknown-linux-gnu` / `aarch64-apple-darwin` release binaries, `SHA256SUMS`, SLSA build provenance (`actions/attest-build-provenance`), and per-binary CycloneDX 1.6 SBOM attestations (`actions/attest-sbom`).
- **Wire-compatible Cap'n Proto v0.4.0 schema extension** (`schemas/meerkat.capnp`) + regenerated `@haozeke/capnpc-ts` browser decoder (`site-svelte`) displaying live CHAOSS Bus Factor, OpenSSF Scorecard, Libyears, SWHID, and FAIR4RS score from `/stats.capnp.bin`.

## 0.3.0 - 2026-12-13

### Added

- Native Rust CLI & library (`meerkat-stats`) with embedded `tokei` codebase analytics, Git repository health, packed Cap'n Proto binary snapshots (`stats.capnp.bin`), and pure-TypeScript `@haozeke/capnp` live browser decoding in `site-svelte`.
