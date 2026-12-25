//! What a project is made of, read from its lock files and manifests, as a CycloneDX 1.6 SBOM.
//!
//! The same files give the same document: there is no clock and no random number in it.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use yaml_rust2::{Yaml, YamlLoader};

use crate::http::{encode_component, encode_path};
use crate::standards::{known_license, sha256_hex};

/// What a package is for. The strongest of several uses counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scope {
    /// It builds, tests or documents the project.
    #[default]
    Excluded,
    /// A user can choose to install it.
    Optional,
    Required,
}

#[derive(Clone, Debug, Default)]
struct Package {
    name: String,
    /// Empty if the file does not pin one.
    version: String,
    hash: Option<(&'static str, String)>,
    /// The kind of an external reference, and its address.
    source: Option<(&'static str, String)>,
    properties: Vec<(&'static str, String)>,
    /// What it needs by package URL, or `None` if the file does not say.
    needs: Option<BTreeMap<String, Scope>>,
    scope: Scope,
}

/// The packages of one file by package URL, and those that the project itself asks for.
#[derive(Debug, Default)]
struct Listing {
    packages: BTreeMap<String, Package>,
    direct: BTreeMap<String, Scope>,
}

impl Listing {
    /// Add a package that the project asks for.
    fn ask(&mut self, purl: String, scope: Scope, package: Package) {
        want(&mut self.direct, purl.clone(), scope);
        self.packages.entry(purl).or_insert(package);
    }

    /// Give each package the strongest use that leads to it from the project.
    fn spread(mut self) -> Self {
        let mut reached: BTreeMap<String, Scope> = BTreeMap::new();
        let mut queue: Vec<(String, Scope)> = self.direct.clone().into_iter().collect();
        while let Some((purl, scope)) = queue.pop() {
            if reached.get(&purl).is_some_and(|had| *had >= scope) {
                continue;
            }
            if let Some(needs) = self.packages.get(&purl).and_then(|p| p.needs.as_ref()) {
                queue.extend(
                    needs
                        .iter()
                        .map(|(next, edge)| (next.clone(), scope.min(*edge))),
                );
            }
            reached.insert(purl, scope);
        }
        for (purl, package) in &mut self.packages {
            package.scope = reached.get(purl).copied().unwrap_or_default();
        }
        self
    }
}

fn want(edges: &mut BTreeMap<String, Scope>, purl: String, scope: Scope) {
    let had = edges.entry(purl).or_insert(scope);
    *had = scope.max(*had);
}

/// The files in `dir` with one of `extensions`, or none if there is no such directory.
fn files_ending(dir: &Path, extensions: &[&str]) -> Result<Vec<PathBuf>> {
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten() {
        let path = entry?.path();
        let extension = path.extension().and_then(|extension| extension.to_str());
        if path.is_file() && extension.is_some_and(|extension| extensions.contains(&extension)) {
            files.push(path.strip_prefix(".").unwrap_or(&path).to_path_buf());
        }
    }
    files.sort();
    Ok(files)
}

/// The packages of all files of a project.
#[derive(Debug, Default)]
pub struct Inventory(Listing);

impl Inventory {
    /// Read what goes into a release from `files`, and from `dev` what builds, tests and
    /// documents it.
    pub fn read(files: &[PathBuf], dev: &[PathBuf]) -> Result<Self> {
        let mut all = Listing::default();
        let release = files.iter().map(|path| (path, Scope::Required));
        for (path, most) in release.chain(dev.iter().map(|path| (path, Scope::Excluded))) {
            let shown = path.display();
            let text = fs::read_to_string(path).with_context(|| format!("reading {shown}"))?;
            let listing = read(path, &text).with_context(|| format!("parsing {shown}"))?;
            let listing = listing.spread();
            for (purl, scope) in listing.direct {
                want(&mut all.direct, purl, scope.min(most));
            }
            for (purl, mut package) in listing.packages {
                package.scope = package.scope.min(most);
                package
                    .properties
                    .push(("meerkat:lockfile", shown.to_string()));
                let Some(had) = all.packages.get_mut(&purl) else {
                    all.packages.insert(purl, package);
                    continue;
                };
                had.scope = had.scope.max(package.scope);
                had.hash = had.hash.take().or(package.hash);
                for property in package.properties {
                    if !had.properties.contains(&property) {
                        had.properties.push(property);
                    }
                }
                if let Some(needs) = package.needs {
                    let edges = had.needs.get_or_insert_default();
                    for (next, scope) in needs {
                        want(edges, next, scope);
                    }
                }
            }
        }
        Ok(Self(all))
    }

    /// The files in `dir` that can be read: what goes into a release, and what does not.
    pub fn files_in(dir: &Path) -> Result<(Vec<PathBuf>, Vec<PathBuf>)> {
        let there = |names: &[&str]| -> Vec<PathBuf> {
            let paths = names.iter().map(|name| dir.join(name));
            paths.filter(|path| path.is_file()).collect()
        };
        let mut release = there(&[
            "Cargo.lock",
            "package-lock.json",
            "bun.lock",
            "pnpm-lock.yaml",
            "build.zig.zon",
            "fpm.toml",
            "Project.toml",
            "DESCRIPTION",
            "Dockerfile",
            "Containerfile",
        ]);
        release.extend(there(&["uv.lock", "pyproject.toml"]).into_iter().take(1));
        release.extend(files_ending(dir, &["nimble", "gemspec"])?);
        for file in files_ending(dir, &["el"])? {
            if fs::read_to_string(&file)?.contains(EMACS_HEADER) {
                release.push(file);
            }
        }
        release.extend(files_ending(&dir.join("subprojects"), &["wrap"])?);
        Ok((release, there(&["pixi.lock", "flake.lock"])))
    }

    pub fn len(&self) -> usize {
        self.0.packages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.packages.is_empty()
    }

    fn components(&self) -> Vec<Value> {
        let mut packages: Vec<(&String, &Package)> = self.0.packages.iter().collect();
        packages.sort_by_key(|&(purl, package)| (&package.name, &package.version, purl));
        let component = |(purl, package): (&String, &Package)| {
            let mut out = json!({
                "type": "library",
                "bom-ref": purl,
                "name": package.name,
                "purl": purl,
            });
            if !package.version.is_empty() {
                out["version"] = json!(package.version);
            }
            match package.scope {
                Scope::Required => {}
                Scope::Optional => out["scope"] = json!("optional"),
                Scope::Excluded => out["scope"] = json!("excluded"),
            }
            if let Some((alg, content)) = &package.hash {
                out["hashes"] = json!([{ "alg": alg, "content": content }]);
            }
            if let Some((kind, url)) = &package.source {
                out["externalReferences"] = json!([{ "type": kind, "url": url }]);
            }
            let named = |(name, value): &(&str, String)| json!({ "name": name, "value": value });
            out["properties"] = package.properties.iter().map(named).collect();
            out
        };
        packages.into_iter().map(component).collect()
    }

    /// One entry for each package whose file says what it needs.
    fn dependencies(&self) -> impl Iterator<Item = Value> {
        self.0.packages.iter().filter_map(|(purl, package)| {
            let needs: Vec<&String> = package.needs.as_ref()?.keys().collect();
            Some(json!({ "ref": purl, "dependsOn": needs }))
        })
    }
}

pub struct SbomInput<'a> {
    pub app_name: &'a str,
    /// Empty if it is not known.
    pub version: &'a str,
    pub repo: &'a str,
    pub license: &'a str,
    pub binary_name: Option<&'a str>,
    pub binary_sha256: Option<&'a str>,
    pub target: Option<&'a str>,
    pub commit: Option<&'a str>,
    /// The compiler and its version, as in `rustc 1.94.0` or `zig 0.17.1`.
    pub toolchain: Option<&'a str>,
    pub inventory: &'a Inventory,
}

/// A CycloneDX 1.6 document that `actions/attest-sbom` takes.
pub fn export_cyclonedx_sbom(input: &SbomInput<'_>) -> Value {
    let tag = match input.version {
        "" => String::new(),
        version => format!("v{version}"),
    };
    let me = if input.repo.is_empty() {
        purl("generic", input.app_name, input.version, &[])
    } else {
        purl("github", input.repo, &tag, &[])
    };

    let mut component = json!({
        "type": "application",
        "bom-ref": me,
        "name": input.app_name,
        "purl": me,
    });
    if !input.version.is_empty() {
        component["version"] = json!(input.version);
    }
    if let Some(license) = known_license(input.license) {
        component["licenses"] = if license.contains(' ') {
            json!([{ "expression": license }])
        } else {
            json!([{ "license": { "id": license } }])
        };
    }
    if let Some(sha) = input.binary_sha256 {
        component["hashes"] = json!([{ "alg": "SHA-256", "content": sha }]);
    }
    if !input.repo.is_empty() {
        component["externalReferences"] =
            json!([{ "type": "vcs", "url": format!("https://github.com/{}", input.repo) }]);
    }
    let facts = [
        ("file", input.binary_name),
        ("target", input.target),
        ("commit", input.commit),
    ];
    let properties: Vec<Value> = facts
        .into_iter()
        .filter_map(|(name, value)| Some(json!({ "name": name, "value": value? })))
        .collect();
    if !properties.is_empty() {
        component["properties"] = json!(properties);
    }

    let mut tools = vec![json!({
        "type": "application",
        "name": "meerkat",
        "version": env!("CARGO_PKG_VERSION"),
        "externalReferences": [{ "type": "vcs", "url": "https://github.com/TurtleTech-ehf/meerkat" }],
    })];
    if let Some((name, version)) = input.toolchain.and_then(|text| text.split_once(' ')) {
        let mut tool = json!({ "type": "application", "name": name, "version": version });
        let site = match name {
            "rustc" => Some("https://www.rust-lang.org/"),
            "zig" => Some("https://ziglang.org/"),
            _ => None,
        };
        if let Some(site) = site {
            tool["externalReferences"] = json!([{ "type": "website", "url": site }]);
        }
        tools.push(tool);
    }

    let mut components = input.inventory.components();
    let mut direct: Vec<&str> = input
        .inventory
        .0
        .direct
        .keys()
        .map(String::as_str)
        .collect();
    if input.target.is_some_and(|target| target.contains("musl")) {
        let by = input.toolchain.unwrap_or("the toolchain");
        components.push(json!({
            "type": "library",
            "bom-ref": "musl-libc",
            "name": "musl",
            "description": format!("C library linked statically, as bundled with {by}"),
            "externalReferences": [{ "type": "website", "url": "https://musl.libc.org/" }],
            "licenses": [{ "license": { "id": "MIT" } }],
        }));
        direct.push("musl-libc");
    }
    let mut dependencies = vec![json!({ "ref": me, "dependsOn": direct })];
    dependencies.extend(input.inventory.dependencies());

    let phase = if input.binary_sha256.is_some() {
        "build"
    } else {
        "pre-build"
    };
    let mut bom = json!({
        "bomFormat": "CycloneDX",
        "specVersion": "1.6",
        "version": 1,
        "metadata": {
            "component": component,
            "lifecycles": [{ "phase": phase }],
            "tools": { "components": tools },
        },
        "components": components,
        "dependencies": dependencies,
    });
    bom["serialNumber"] = json!(urn_uuid(&bom.to_string()));
    bom
}

/// A UUID that stands for `content`.
fn urn_uuid(content: &str) -> String {
    let mut hex: Vec<char> = sha256_hex(content.as_bytes()).chars().take(32).collect();
    hex[12] = '8'; // RFC 9562: the bits are the maker's own
    hex[16] = '8';
    let part = |from: usize, to: usize| hex[from..to].iter().collect::<String>();
    format!(
        "urn:uuid:{}-{}-{}-{}-{}",
        part(0, 8),
        part(8, 12),
        part(12, 16),
        part(16, 20),
        part(20, 32)
    )
}

/// A package URL. The qualifiers have to come in the order of their names.
fn purl(kind: &str, name: &str, version: &str, qualifiers: &[(&str, &str)]) -> String {
    let encode = |text: &str| encode_component(text).replace("%3A", ":");
    let mut out = match kind {
        "github" | "gitlab" => format!("pkg:{kind}/{}", encode_path(&name.to_lowercase())),
        _ => format!("pkg:{kind}/{}", encode_path(name)),
    };
    if !version.is_empty() {
        out += &format!("@{}", encode(version));
    }
    for (index, (key, value)) in qualifiers.iter().enumerate() {
        let mark = if index == 0 { '?' } else { '&' };
        out += &format!("{mark}{key}={}", encode(value));
    }
    out
}

/// The package URL of one that `kind` has from a Git repository: `git+URL?query#COMMIT`.
fn from_git(kind: &str, name: &str, version: &str, source: &str) -> (String, String) {
    let (address, commit) = source.split_once('#').unwrap_or((source, ""));
    let address = address.split('?').next().unwrap_or(address);
    let address = format!("git+{}", address.trim_start_matches("git+"));
    let vcs = [address.as_str(), commit].join(if commit.is_empty() { "" } else { "@" });
    (purl(kind, name, version, &[("vcs_url", &vcs)]), address)
}

/// A version tag without its `v`; a commit or another name as it is.
fn plain(revision: &str) -> &str {
    match revision.strip_prefix('v') {
        Some(rest) if rest.starts_with(|c: char| c.is_ascii_digit()) => rest,
        _ => revision,
    }
}

/// A source tree by its address: a repository at `revision`, or an archive.
fn source_tree(name: &str, url: &str, revision: &str, hash: Option<String>) -> (String, Package) {
    let hosts = [
        ("github", "https://github.com/"),
        ("gitlab", "https://gitlab.com/"),
    ];
    let found = hosts.into_iter().find_map(|(kind, base)| {
        let path = url.trim_start_matches("git+").strip_prefix(base)?;
        let path = path.split(['?', '#']).next()?;
        let end = match kind {
            "gitlab" => path.find("/-/"),
            _ => path.match_indices('/').nth(1).map(|(at, _)| at),
        };
        let (project, file) = path.split_at(end.unwrap_or(path.len()));
        Some((
            kind,
            base,
            project.trim_end_matches('/').trim_end_matches(".git"),
            file,
        ))
    });
    let mut package = Package {
        name: name.to_string(),
        hash: hash.map(|hash| ("SHA-256", hash)),
        ..Package::default()
    };
    let Some((kind, base, project, file)) = found else {
        package.version = plain(revision).to_string();
        let (key, kind, value) = match revision {
            "" => ("download_url", "distribution", url.to_string()),
            _ if package.hash.is_some() => ("download_url", "distribution", url.to_string()),
            _ => ("vcs_url", "vcs", format!("git+{url}@{revision}")),
        };
        package.source = Some((kind, url.to_string()));
        return (
            purl("generic", name, &package.version, &[(key, &value)]),
            package,
        );
    };
    let steps = file.trim_start_matches("/-").trim_start_matches('/');
    let tagged = ["archive/refs/tags/", "archive/", "releases/download/"]
        .into_iter()
        .find_map(|start| steps.strip_prefix(start)?.split('/').next());
    let ends = [".tar.gz", ".tar.bz2", ".tar.xz", ".tgz", ".zip"];
    let archive = tagged.map(|tag| {
        ends.iter()
            .find_map(|end| tag.strip_suffix(end))
            .unwrap_or(tag)
    });
    let revision = archive.unwrap_or(revision);
    package.version = plain(revision).to_string();
    package.source = Some(match archive {
        Some(_) => ("distribution", url.to_string()),
        None => ("vcs", format!("{base}{project}")),
    });
    if package.hash.is_none() && revision.len() == 40 && is_hex(revision) {
        package.hash = Some(("SHA-1", revision.to_string()));
    }
    (purl(kind, project, revision, &[]), package)
}

fn is_hex(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn read(path: &Path, text: &str) -> Result<Listing> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    match name {
        "Cargo.lock" => cargo_lock(text),
        "uv.lock" => uv_lock(text),
        "pyproject.toml" => pyproject(text),
        "package-lock.json" => package_lock(text),
        "bun.lock" => bun_lock(text),
        "pnpm-lock.yaml" => pnpm_lock(text),
        "pixi.lock" => pixi_lock(text),
        "build.zig.zon" => build_zig_zon(text),
        "fpm.toml" => fpm(text),
        "Project.toml" => julia_project(text),
        "DESCRIPTION" => r_description(text),
        "flake.lock" => flake_lock(text),
        "Dockerfile" | "Containerfile" => container_file(text),
        _ => match name.rsplit_once('.') {
            Some((stem, "wrap")) => meson_wrap(stem, text),
            Some((_, "nimble")) => nimble(text),
            Some((_, "gemspec")) => gemspec(text),
            Some((_, "el")) => emacs_lisp(text),
            _ => bail!("there is no reader for a file of this name"),
        },
    }
}

/// A package that a manifest names without a pin, and the versions that the manifest accepts.
fn unpinned(name: &str, range: &str) -> Package {
    let range = (!range.is_empty()).then(|| ("meerkat:requirement", range.to_string()));
    Package {
        name: name.to_string(),
        properties: range.into_iter().collect(),
        ..Package::default()
    }
}

fn text_of<'a>(table: &'a toml::Value, key: &str) -> &'a str {
    table
        .get(key)
        .and_then(toml::Value::as_str)
        .unwrap_or_default()
}

fn rows<'a>(table: &'a toml::Value, key: &str) -> &'a [toml::Value] {
    let found = table.get(key).and_then(toml::Value::as_array);
    found.map(Vec::as_slice).unwrap_or_default()
}

fn entries<'a>(
    table: &'a toml::Value,
    key: &str,
) -> impl Iterator<Item = (&'a String, &'a toml::Value)> {
    table
        .get(key)
        .and_then(toml::Value::as_table)
        .into_iter()
        .flatten()
}

fn cargo_lock(text: &str) -> Result<Listing> {
    let doc: toml::Value = toml::from_str(text)?;
    let packages: Vec<(String, &toml::Value)> = rows(&doc, "package")
        .iter()
        .map(|row| {
            let (name, version) = (text_of(row, "name"), text_of(row, "version"));
            let source = text_of(row, "source");
            let purl = if source.starts_with("git+") {
                from_git("cargo", name, version, source).0
            } else {
                purl("cargo", name, version, &[])
            };
            (purl, row)
        })
        .collect();
    let find = |need: &str| {
        let mut words = need.splitn(3, ' ');
        let name = words.next()?;
        let (version, source) = (words.next(), words.next().unwrap_or_default());
        let source = source.trim_matches(['(', ')']);
        let same = |(_, row): &&(String, &toml::Value)| {
            text_of(row, "name") == name && version.is_none_or(|v| v == text_of(row, "version"))
        };
        let exact = |hit: &&(String, &toml::Value)| {
            same(hit) && text_of(hit.1, "source").starts_with(source)
        };
        let hit = packages
            .iter()
            .find(exact)
            .or_else(|| packages.iter().find(same));
        hit.map(|(purl, _)| purl.clone())
    };

    let mut out = Listing::default();
    for (purl, row) in &packages {
        let source = text_of(row, "source");
        if source.is_empty() {
            out.direct.insert(purl.clone(), Scope::Required);
        }
        let needs = rows(row, "dependencies")
            .iter()
            .filter_map(toml::Value::as_str);
        let checksum = row.get("checksum").and_then(toml::Value::as_str);
        out.packages.insert(
            purl.clone(),
            Package {
                name: text_of(row, "name").to_string(),
                version: text_of(row, "version").to_string(),
                hash: checksum.map(|sum| ("SHA-256", sum.to_string())),
                source: (!source.is_empty()).then(|| ("distribution", source.to_string())),
                needs: Some(
                    needs
                        .filter_map(find)
                        .map(|need| (need, Scope::Required))
                        .collect(),
                ),
                ..Package::default()
            },
        );
    }
    Ok(out)
}

/// The name of a Python package as an index writes it.
fn pypi_name(name: &str) -> String {
    let words = name.split(['-', '_', '.']).filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join("-").to_lowercase()
}

fn uv_lock(text: &str) -> Result<Listing> {
    let doc: toml::Value = toml::from_str(text)?;
    let own = |row: &toml::Value| {
        let source = row.get("source").and_then(toml::Value::as_table);
        let here = ["editable", "virtual", "directory", "path"];
        source.is_some_and(|source| here.iter().any(|key| source.contains_key(*key)))
    };
    let packages: Vec<(String, &toml::Value)> = rows(&doc, "package")
        .iter()
        .filter(|row| !own(row))
        .map(|row| {
            let (name, version) = (pypi_name(text_of(row, "name")), text_of(row, "version"));
            let git = row
                .get("source")
                .map(|source| text_of(source, "git"))
                .unwrap_or_default();
            let purl = if git.is_empty() {
                purl("pypi", &name, version, &[])
            } else {
                from_git("pypi", &name, version, git).0
            };
            (purl, row)
        })
        .collect();
    let find = |need: &toml::Value| {
        let version = text_of(need, "version");
        let hit = packages.iter().find(|(_, row)| {
            text_of(row, "name") == text_of(need, "name")
                && (version.is_empty() || version == text_of(row, "version"))
        });
        hit.map(|(purl, _)| purl.clone())
    };
    let groups = |row: &toml::Value, key: &str| -> Vec<String> {
        let needs = entries(row, key).flat_map(|(_, group)| group.as_array().into_iter().flatten());
        needs.filter_map(find).collect()
    };

    let mut out = Listing::default();
    for row in rows(&doc, "package").iter().filter(|row| own(row)) {
        for purl in rows(row, "dependencies").iter().filter_map(find) {
            want(&mut out.direct, purl, Scope::Required);
        }
        for (key, scope) in [
            ("optional-dependencies", Scope::Optional),
            ("dev-dependencies", Scope::Excluded),
        ] {
            for purl in groups(row, key) {
                want(&mut out.direct, purl, scope);
            }
        }
    }
    for (purl, row) in &packages {
        let needs = rows(row, "dependencies").iter().filter_map(find);
        let needs = needs.chain(groups(row, "optional-dependencies"));
        let file = row.get("sdist").or_else(|| rows(row, "wheels").first());
        let hash = file.and_then(|file| text_of(file, "hash").strip_prefix("sha256:"));
        let url = file
            .map(|file| text_of(file, "url"))
            .filter(|url| !url.is_empty());
        out.packages.insert(
            purl.clone(),
            Package {
                name: text_of(row, "name").to_string(),
                version: text_of(row, "version").to_string(),
                hash: hash.map(|sum| ("SHA-256", sum.to_string())),
                source: url.map(|url| ("distribution", url.to_string())),
                needs: Some(needs.map(|need| (need, Scope::Required)).collect()),
                ..Package::default()
            },
        );
    }
    Ok(out)
}

fn pyproject(text: &str) -> Result<Listing> {
    let doc: toml::Value = toml::from_str(text)?;
    let empty = toml::Value::Table(toml::Table::new());
    let table = |key: &str| doc.get(key).unwrap_or(&empty);
    let project = table("project");
    let me = pypi_name(text_of(project, "name"));

    let mut asked: Vec<(&toml::Value, Scope)> = Vec::new();
    asked.extend(
        rows(project, "dependencies")
            .iter()
            .map(|row| (row, Scope::Required)),
    );
    for (_, extra) in entries(project, "optional-dependencies") {
        asked.extend(
            extra
                .as_array()
                .into_iter()
                .flatten()
                .map(|row| (row, Scope::Optional)),
        );
    }
    for (_, group) in entries(&doc, "dependency-groups") {
        asked.extend(
            group
                .as_array()
                .into_iter()
                .flatten()
                .map(|row| (row, Scope::Excluded)),
        );
    }
    let build = rows(table("build-system"), "requires");
    asked.extend(build.iter().map(|row| (row, Scope::Excluded)));

    let mut out = Listing::default();
    for (row, scope) in asked {
        let Some(requirement) = row.as_str() else {
            continue;
        };
        let end = requirement.find(|c: char| !(c.is_ascii_alphanumeric() || "-_.".contains(c)));
        let name = pypi_name(&requirement[..end.unwrap_or(requirement.len())]);
        if name.is_empty() || name == me {
            continue;
        }
        let package = unpinned(&name, requirement);
        out.ask(purl("pypi", &name, "", &[]), scope, package);
    }
    Ok(out)
}

/// The bytes of `text` in base 64 as hexadecimal digits.
fn hex_of_base64(text: &str) -> Option<String> {
    let (mut out, mut bits, mut count) = (String::new(), 0u32, 0);
    for byte in text.trim_end_matches('=').bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out += &format!("{:02x}", (bits >> count) & 0xff);
        }
    }
    Some(out)
}

/// A package of the npm registry with its subresource integrity.
fn npm(name: &str, version: &str, integrity: &str) -> (String, Package) {
    let kinds = [
        ("sha512-", "SHA-512"),
        ("sha256-", "SHA-256"),
        ("sha1-", "SHA-1"),
    ];
    let hash = kinds.into_iter().find_map(|(start, alg)| {
        let sum = integrity
            .split_whitespace()
            .find_map(|sum| sum.strip_prefix(start))?;
        Some((alg, hex_of_base64(sum)?))
    });
    let package = Package {
        name: name.to_string(),
        version: version.to_string(),
        hash,
        needs: Some(BTreeMap::new()),
        ..Package::default()
    };
    (purl("npm", name, version, &[]), package)
}

/// What `at` needs: `find` gives the package URL for a name, as the tool would resolve it.
fn npm_needs(at: &Value, of_project: bool, find: impl Fn(&str) -> Option<String>) -> Edges {
    let mut out = Edges::new();
    for (key, scope) in [
        ("dependencies", Scope::Required),
        ("peerDependencies", Scope::Required),
        ("optionalDependencies", Scope::Optional),
        ("devDependencies", Scope::Excluded),
    ] {
        if key == "devDependencies" && !of_project {
            continue;
        }
        let names = at[key]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(name, _)| name);
        for purl in names.filter_map(|name| find(name)) {
            want(&mut out, purl, scope);
        }
    }
    out
}

type Edges = BTreeMap<String, Scope>;

fn package_lock(text: &str) -> Result<Listing> {
    let doc: Value = serde_json::from_str(text)?;
    let all = doc["packages"]
        .as_object()
        .context("there is no `packages`; npm 7 writes it")?;
    let split = |path: &str| {
        path.rfind("node_modules/")
            .map(|at| at + "node_modules/".len())
    };
    let purls: BTreeMap<&str, (String, Package)> = all
        .iter()
        .filter(|(_, row)| row["link"] != true)
        .filter_map(|(path, row)| {
            let name = row["name"].as_str().unwrap_or(&path[split(path)?..]);
            let text = |key: &str| row[key].as_str().unwrap_or_default();
            Some((path.as_str(), npm(name, text("version"), text("integrity"))))
        })
        .collect();
    let find = |from: &str, name: &str| {
        let mut base = from;
        loop {
            let folder = if base.is_empty() {
                String::new()
            } else {
                format!("{base}/")
            };
            if let Some((purl, _)) = purls.get(format!("{folder}node_modules/{name}").as_str()) {
                return Some(purl.clone());
            }
            if base.is_empty() {
                return None;
            }
            base = base.rfind("/node_modules/").map_or("", |at| &base[..at]);
        }
    };

    let mut out = Listing::default();
    for (path, row) in all {
        let needs = npm_needs(row, !purls.contains_key(path.as_str()), |name| {
            find(path, name)
        });
        match purls.get(path.as_str()) {
            Some((purl, package)) => {
                let had = out
                    .packages
                    .entry(purl.clone())
                    .or_insert_with(|| package.clone());
                had.needs.get_or_insert_default().extend(needs);
            }
            None => needs
                .into_iter()
                .for_each(|(purl, s)| want(&mut out.direct, purl, s)),
        }
    }
    Ok(out)
}

/// `bun.lock` is JSON with commas behind the last entries, which YAML allows.
fn bun_lock(text: &str) -> Result<Listing> {
    let doc = to_json(&first_document(text)?);
    let all = doc["packages"]
        .as_object()
        .context("there is no `packages`")?;
    let purls: BTreeMap<&str, (String, Package)> = all
        .iter()
        .filter_map(|(key, row)| {
            let (name, version) = row[0].as_str()?.rsplit_once('@')?;
            let integrity = row.as_array()?.last()?.as_str().unwrap_or_default();
            (!version.starts_with("workspace:"))
                .then(|| (key.as_str(), npm(name, version, integrity)))
        })
        .collect();
    let find = |from: &str, name: &str| {
        let mut base = from;
        while !base.is_empty() {
            if let Some((purl, _)) = purls.get(format!("{base}/{name}").as_str()) {
                return Some(purl.clone());
            }
            base = base.rfind('/').map_or("", |at| &base[..at]);
        }
        purls.get(name).map(|(purl, _)| purl.clone())
    };

    let mut out = Listing::default();
    for (_, row) in doc["workspaces"].as_object().into_iter().flatten() {
        for (purl, scope) in npm_needs(row, true, |name| find("", name)) {
            want(&mut out.direct, purl, scope);
        }
    }
    for (key, (purl, package)) in &purls {
        let about = all[*key]
            .as_array()
            .into_iter()
            .flatten()
            .find(|item| item.is_object());
        let needs = about.map(|about| npm_needs(about, false, |name| find(key, name)));
        let had = out
            .packages
            .entry(purl.clone())
            .or_insert_with(|| package.clone());
        had.needs
            .get_or_insert_default()
            .extend(needs.unwrap_or_default());
    }
    Ok(out)
}

fn pnpm_lock(text: &str) -> Result<Listing> {
    let doc = to_json(&first_document(text)?);
    let all = doc["packages"]
        .as_object()
        .context("there is no `packages`")?;
    let key = |name: &str, version: &str| {
        let version = version.split('(').next().unwrap_or_default();
        if version.get(1..).is_some_and(|rest| rest.contains('@')) {
            version.to_string()
        } else {
            format!("{name}@{version}")
        }
    };
    let mut out = Listing::default();
    let mut purls: BTreeMap<&str, String> = BTreeMap::new();
    for (id, row) in all {
        let (name, version) = id
            .rsplit_once('@')
            .with_context(|| format!("{id} has no version"))?;
        let integrity = row["resolution"]["integrity"].as_str().unwrap_or_default();
        let (purl, package) = npm(name, version, integrity);
        purls.insert(id, purl.clone());
        out.packages.insert(purl, package);
    }
    let needs = |row: &Value, of_project: bool| {
        npm_needs(row, of_project, |name| {
            let version = ["dependencies", "optionalDependencies", "devDependencies"]
                .iter()
                .find_map(|kind| row[*kind].get(name))?;
            let version = version.as_str().or_else(|| version["version"].as_str())?;
            purls.get(key(name, version).as_str()).cloned()
        })
    };
    for (_, row) in doc["importers"].as_object().into_iter().flatten() {
        for (purl, scope) in needs(row, true) {
            want(&mut out.direct, purl, scope);
        }
    }
    for (id, row) in doc["snapshots"].as_object().into_iter().flatten() {
        let purl = purls.get(id.split('(').next().unwrap_or_default());
        if let Some(package) = purl.and_then(|purl| out.packages.get_mut(purl)) {
            package
                .needs
                .get_or_insert_default()
                .extend(needs(row, false));
        }
    }
    Ok(out)
}

fn first_document(text: &str) -> Result<Yaml> {
    let documents = YamlLoader::load_from_str(text)?;
    documents.into_iter().next().context("the file is empty")
}

fn to_json(yaml: &Yaml) -> Value {
    match yaml {
        Yaml::Hash(hash) => {
            let entry = |(key, value): (&Yaml, &Yaml)| Some((key.as_str()?.into(), to_json(value)));
            Value::Object(hash.iter().filter_map(entry).collect())
        }
        Yaml::Array(items) => items.iter().map(to_json).collect(),
        Yaml::String(text) | Yaml::Real(text) => json!(text),
        Yaml::Integer(number) => json!(number.to_string()),
        Yaml::Boolean(value) => json!(value),
        _ => Value::Null,
    }
}

fn pixi_lock(text: &str) -> Result<Listing> {
    let doc = to_json(&first_document(text)?);
    let format = doc["version"].as_str().unwrap_or_default();
    if !matches!(format, "6" | "7") {
        bail!("this is version {format} of the format; `pixi lock` writes a newer one");
    }
    let mut out = Listing::default();
    for row in doc["packages"].as_array().into_iter().flatten() {
        let hash = row["sha256"]
            .as_str()
            .map(|sum| ("SHA-256", sum.to_string()));
        let (purl, mut package) = if let Some(url) = row["conda"].as_str() {
            conda(url).ok_or_else(|| anyhow!("{url} does not name a conda package"))?
        } else if let Some(url) = row["pypi"].as_str() {
            let (Some(name), Some(version)) = (row["name"].as_str(), row["version"].as_str())
            else {
                continue;
            };
            let name = pypi_name(name);
            let (purl, url) = if url.starts_with("git+") {
                from_git("pypi", &name, version, url)
            } else {
                (purl("pypi", &name, version, &[]), url.to_string())
            };
            let source = Some(("distribution", url));
            let version = version.to_string();
            (
                purl,
                Package {
                    name,
                    version,
                    source,
                    ..Package::default()
                },
            )
        } else {
            bail!("a package is neither from conda nor from PyPI: {row}");
        };
        package.hash = hash;
        out.ask(purl, Scope::Required, package);
    }
    Ok(out)
}

/// `https://host/channel/subdir/name-version-build.conda`
fn conda(url: &str) -> Option<(String, Package)> {
    let mut steps = url.rsplitn(4, '/');
    let (file, subdir, channel) = (steps.next()?, steps.next()?, steps.next()?);
    let kind = ["conda", "tar.bz2"]
        .into_iter()
        .find(|kind| file.ends_with(kind))?;
    let mut words = file
        .strip_suffix(kind)?
        .trim_end_matches('.')
        .rsplitn(3, '-');
    let (build, version, name) = (words.next()?, words.next()?, words.next()?);
    let qualifiers = [
        ("build", build),
        ("channel", channel),
        ("subdir", subdir),
        ("type", kind),
    ];
    let package = Package {
        name: name.to_string(),
        version: version.to_string(),
        source: Some(("distribution", url.to_string())),
        ..Package::default()
    };
    Some((purl("conda", name, version, &qualifiers), package))
}

fn build_zig_zon(text: &str) -> Result<Listing> {
    let clean = without_comments(text);
    let mut out = Listing::default();
    let found = clean
        .split_once(".dependencies")
        .and_then(|(_, rest)| enclosed(rest, '{', '}'));
    let mut rest = found.map(|(_, body, _)| body).unwrap_or_default();
    while let Some((before, entry, after)) = enclosed(rest, '{', '}') {
        let field = |name: &str| {
            let value = entry.split_once(&format!(".{name}"))?.1.split_once('"')?.1;
            value.split('"').next()
        };
        if let Some(url) = field("url") {
            let (address, commit) = url.rsplit_once('#').unwrap_or((url, ""));
            let tag = address.split_once("?ref=").map(|(_, tag)| tag);
            let name = before.rsplit('.').nth(1).unwrap_or_default();
            let name = name.trim_matches(|c: char| !(c.is_alphanumeric() || c == '_'));
            let (purl, mut package) = source_tree(name, url, commit, None);
            for (key, value) in [("zig:package-hash", field("hash")), ("git:tag", tag)] {
                package
                    .properties
                    .extend(value.map(|value| (key, value.to_string())));
            }
            out.ask(purl, Scope::Required, package);
        }
        rest = after;
    }
    Ok(out)
}

/// ZON text without the comments, which can hold braces and quotes.
fn without_comments(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let mut quoted = false;
        let mut chars = line.char_indices().peekable();
        let mut end = line.len();
        while let Some((at, c)) = chars.next() {
            match c {
                '\\' if quoted => drop(chars.next()),
                '"' => quoted = !quoted,
                '/' if !quoted && chars.peek().is_some_and(|next| next.1 == '/') => {
                    end = at;
                    break;
                }
                _ => {}
            }
        }
        out += &line[..end];
        out.push('\n');
    }
    out
}

/// What stands before, in and after the first pair of `open` and `close` in `text`.
fn enclosed(text: &str, open: char, close: char) -> Option<(&str, &str, &str)> {
    let (mut depth, mut start, mut quoted) = (0, 0, false);
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        if quoted && c == '\\' {
            chars.next();
        } else if c == '"' {
            quoted = !quoted;
        } else if !quoted && c == open {
            depth += 1;
            if depth == 1 {
                start = at;
            }
        } else if !quoted && c == close {
            depth -= 1;
            if depth < 0 {
                return None;
            }
            if depth == 0 {
                return Some((&text[..start], &text[start + 1..at], &text[at + 1..]));
            }
        }
    }
    None
}

fn fpm(text: &str) -> Result<Listing> {
    let doc: toml::Value = toml::from_str(text)?;
    let mut out = Listing::default();
    for (key, scope) in [
        ("dependencies", Scope::Required),
        ("dev-dependencies", Scope::Excluded),
    ] {
        for (name, about) in entries(&doc, key) {
            let git = text_of(about, "git");
            if !git.is_empty() {
                let pins = ["rev", "tag", "branch"].map(|key| text_of(about, key));
                let pin = pins
                    .into_iter()
                    .find(|pin| !pin.is_empty())
                    .unwrap_or_default();
                let (purl, package) = source_tree(name, git, pin, None);
                out.ask(purl, scope, package);
            } else if about.get("path").is_none() {
                let requirement = about
                    .as_str()
                    .map_or_else(|| about.to_string(), str::to_string);
                let package = unpinned(name, &requirement);
                out.ask(purl("generic", name, "", &[]), scope, package);
            }
        }
    }
    Ok(out)
}

fn julia_project(text: &str) -> Result<Listing> {
    let doc: toml::Value = toml::from_str(text)?;
    let mut out = Listing::default();
    for (key, scope) in [
        ("deps", Scope::Required),
        ("weakdeps", Scope::Optional),
        ("extras", Scope::Excluded),
    ] {
        for (name, uuid) in entries(&doc, key) {
            let uuid = uuid
                .as_str()
                .with_context(|| format!("{name} has no UUID"))?;
            let range = doc
                .get("compat")
                .and_then(|compat| compat.get(name)?.as_str());
            let package = unpinned(name, range.unwrap_or_default());
            out.ask(purl("julia", name, "", &[("uuid", uuid)]), scope, package);
        }
    }
    Ok(out)
}

/// The packages in the fields of an R `DESCRIPTION`, without those that come with R.
fn r_description(text: &str) -> Result<Listing> {
    const WITH_R: [&str; 15] = [
        "R",
        "base",
        "compiler",
        "datasets",
        "grDevices",
        "graphics",
        "grid",
        "methods",
        "parallel",
        "splines",
        "stats",
        "stats4",
        "tcltk",
        "tools",
        "utils",
    ];
    let mut fields: BTreeMap<&str, String> = BTreeMap::new();
    let mut key = "";
    for line in text.lines() {
        let mut value = line;
        if !line.starts_with(char::is_whitespace)
            && let Some(field) = line.split_once(':')
        {
            (key, value) = field;
        }
        *fields.entry(key).or_default() += value;
    }
    let mut out = Listing::default();
    for (key, scope) in [
        ("Depends", Scope::Required),
        ("Imports", Scope::Required),
        ("LinkingTo", Scope::Required),
        ("Suggests", Scope::Optional),
    ] {
        let field = fields.get(key).map(String::as_str).unwrap_or_default();
        for row in field.split(',').map(str::trim) {
            let (name, range) = row.split_once(['(', ' ']).unwrap_or((row, ""));
            if !name.is_empty() && !WITH_R.contains(&name) {
                let range = range.trim_matches(['(', ')', ' ']);
                out.ask(purl("cran", name, "", &[]), scope, unpinned(name, range));
            }
        }
    }
    Ok(out)
}

/// The strings in a line of Nim or Ruby, up to a comment.
fn strings(line: &str) -> Vec<&str> {
    let (mut found, mut open) = (Vec::new(), None);
    for (at, c) in line.char_indices() {
        match open {
            Some((start, mark)) if c == mark => {
                found.push(&line[start..at]);
                open = None;
            }
            Some(_) => {}
            None if c == '#' => break,
            None if c == '"' || c == '\'' => open = Some((at + 1, c)),
            None => {}
        }
    }
    found
}

/// What the lines `requires` of a Nimble file ask for.
fn nimble(text: &str) -> Result<Listing> {
    let mut out = Listing::default();
    let lines = text.lines().map(str::trim_start);
    for requirement in lines
        .filter_map(|line| line.strip_prefix("requires"))
        .flat_map(strings)
    {
        let end = requirement.find([' ', '<', '>', '=', '^', '~', '#', '@']);
        let (name, range) = requirement.split_at(end.unwrap_or(requirement.len()));
        let package = unpinned(name, range.trim());
        out.ask(purl("generic", name, "", &[]), Scope::Required, package);
    }
    Ok(out)
}

/// What the calls `add_dependency` and `add_development_dependency` of a gem ask for.
fn gemspec(text: &str) -> Result<Listing> {
    let mut out = Listing::default();
    let lines = text.lines().map(str::trim_start);
    for line in lines.filter(|line| !line.starts_with('#')) {
        let call = line.split_once(".add_").map(|(_, call)| call);
        let scope = match call.and_then(|call| call.split(['(', ' ']).next()) {
            Some("dependency" | "runtime_dependency") => Scope::Required,
            Some("development_dependency") => Scope::Excluded,
            _ => continue,
        };
        let words = strings(line);
        let (name, range) = words.split_first().context("a dependency has no name")?;
        let package = unpinned(name, &range.join(", "));
        out.ask(purl("gem", name, "", &[]), scope, package);
    }
    Ok(out)
}

const EMACS_HEADER: &str = "Package-Requires:";

/// The header of an Emacs Lisp package, a list of names and versions.
fn emacs_lisp(text: &str) -> Result<Listing> {
    let mut out = Listing::default();
    let header = text.split_once(EMACS_HEADER);
    let list = header.and_then(|(_, rest)| enclosed(rest, '(', ')'));
    let mut rest = list.map(|(_, list, _)| list).unwrap_or_default();
    while let Some((_, pair, after)) = enclosed(rest, '(', ')') {
        let (name, version) = pair.split_once(char::is_whitespace).unwrap_or((pair, ""));
        let package = unpinned(name, version.trim().trim_matches('"'));
        out.ask(purl("generic", name, "", &[]), Scope::Required, package);
        rest = after;
    }
    Ok(out)
}

/// The inputs that a Nix flake pins.
fn flake_lock(text: &str) -> Result<Listing> {
    let doc: Value = serde_json::from_str(text)?;
    let mut out = Listing::default();
    for (name, node) in doc["nodes"].as_object().into_iter().flatten() {
        let Some(locked) = node.get("locked") else {
            continue;
        };
        let field = |key: &str| locked[key].as_str().unwrap_or_default();
        let url = match field("type") {
            "path" => continue,
            kind @ ("github" | "gitlab") => {
                format!("https://{kind}.com/{}/{}", field("owner"), field("repo"))
            }
            _ => field("url").to_string(),
        };
        if url.is_empty() {
            bail!("{name} names no source");
        }
        let (purl, mut package) = source_tree(name, &url, field("rev"), None);
        let hash = field("narHash").to_string();
        package.properties.push(("nix:nar-hash", hash));
        out.ask(purl, Scope::Required, package);
    }
    Ok(out)
}

/// The images that the stages of a container file start from.
fn container_file(text: &str) -> Result<Listing> {
    let mut out = Listing::default();
    let mut stages = vec!["scratch"];
    for line in text.lines() {
        let mut words = line.split_whitespace();
        if !words
            .next()
            .is_some_and(|word| word.eq_ignore_ascii_case("from"))
        {
            continue;
        }
        let mut words = words.filter(|word| !word.starts_with("--"));
        let image = words.next().context("FROM names no image")?;
        if image.contains('$') {
            bail!("a variable names the image {image}");
        }
        if !stages.contains(&image) {
            let (place, digest) = image.split_once('@').unwrap_or((image, ""));
            let tagged = place.rsplit_once(':').filter(|(_, tag)| !tag.contains('/'));
            let (place, tag) = tagged.unwrap_or((place, ""));
            let hosted = place
                .split_once('/')
                .filter(|(host, _)| host.contains(['.', ':']));
            let (host, name) = hosted.unwrap_or(("", place));
            let host = Some(("repository_url", host)).filter(|(_, host)| !host.is_empty());
            let version = if digest.is_empty() { tag } else { digest };
            let package = Package {
                name: name.to_string(),
                version: version.to_string(),
                properties: match tag {
                    "" => Vec::new(),
                    _ => vec![("docker:tag", tag.to_string())],
                },
                ..Package::default()
            };
            let purl = purl("docker", name, version, host.as_slice());
            out.ask(purl, Scope::Required, package);
        }
        if words
            .next()
            .is_some_and(|word| word.eq_ignore_ascii_case("as"))
        {
            stages.extend(words.next());
        }
    }
    Ok(out)
}

fn meson_wrap(name: &str, text: &str) -> Result<Listing> {
    let mut fields: BTreeMap<&str, &str> = BTreeMap::new();
    for line in text
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
    {
        if let Some((key, value)) = line.split_once('=') {
            fields.entry(key.trim()).or_insert(value.trim());
        }
    }
    let field = |key: &str| fields.get(key).copied();
    let mut out = Listing::default();
    let Some(url) = field("url").or(field("source_url")) else {
        bail!("it names no source");
    };
    let hash = field("source_hash").map(str::to_string);
    let version = field("directory").and_then(|directory| directory.strip_prefix(name));
    let version = version
        .map(|rest| rest.trim_start_matches('-'))
        .unwrap_or_default();
    let revision = field("revision").unwrap_or(version);
    let (purl, package) = source_tree(name, url, revision, hash);
    out.ask(purl, Scope::Required, package);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use tempfile::TempDir;

    use super::*;

    fn inventory(files: &[(&str, &str)], dev: &[(&str, &str)]) -> Result<Inventory> {
        let dir = TempDir::new().unwrap();
        let write = |(name, text): &(&str, &str)| {
            let path = dir.path().join(name);
            fs::write(&path, text).unwrap();
            path
        };
        let files: Vec<PathBuf> = files.iter().map(write).collect();
        let dev: Vec<PathBuf> = dev.iter().map(write).collect();
        Inventory::read(&files, &dev)
    }

    /// Each package of a file: its URL, its scope, and what it needs if the file says so.
    fn packages(name: &str, text: &str) -> Vec<String> {
        let Inventory(listing) = inventory(&[(name, text)], &[]).unwrap();
        let line = |(purl, package): (&String, &Package)| {
            let needs = package.needs.iter().flat_map(BTreeMap::keys);
            let needs: Vec<&str> = needs.map(String::as_str).collect();
            let line = format!("{purl} {:?} {}", package.scope, needs.join(" "));
            line.trim_end().to_string()
        };
        listing.packages.iter().map(line).collect()
    }

    fn document(inventory: &Inventory, target: Option<&str>) -> Value {
        export_cyclonedx_sbom(&SbomInput {
            app_name: "widgets",
            version: "1.2.0",
            repo: "Acme/Widgets",
            license: "MIT OR Apache-2.0",
            binary_name: None,
            binary_sha256: None,
            target,
            commit: Some("abcdef0"),
            toolchain: Some("zig 0.17.1"),
            inventory,
        })
    }

    const CARGO: &str = r#"
version = 4

[[package]]
name = "widgets"
version = "1.2.0"
dependencies = [
 "forked",
 "syn 2.0.1",
]

[[package]]
name = "forked"
version = "0.3.0"
source = "git+https://github.com/acme/forked?rev=0123456#0123456789012345678901234567890123456789"
dependencies = [
 "syn 1.0.9",
]

[[package]]
name = "syn"
version = "1.0.9"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "1111111111111111111111111111111111111111111111111111111111111111"

[[package]]
name = "syn"
version = "2.0.1"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "2222222222222222222222222222222222222222222222222222222222222222"
"#;
    const FORKED: &str = "pkg:cargo/forked@0.3.0?vcs_url=git%2Bhttps:%2F%2Fgithub.com%2Facme%2Fforked\
                          %400123456789012345678901234567890123456789";

    #[test]
    fn a_cargo_lock_gives_the_graph_between_the_crates() {
        assert_eq!(
            packages("Cargo.lock", CARGO),
            [
                format!("{FORKED} Required pkg:cargo/syn@1.0.9"),
                "pkg:cargo/syn@1.0.9 Required".into(),
                "pkg:cargo/syn@2.0.1 Required".into(),
                format!("pkg:cargo/widgets@1.2.0 Required {FORKED} pkg:cargo/syn@2.0.1"),
            ]
        );
    }

    #[test]
    fn python_packages_have_the_scope_of_the_group_that_asks_for_them() {
        let lock = r#"
version = 1

[[package]]
name = "widgets"
source = { editable = "." }
dependencies = [{ name = "numpy", version = "2.5.4", source = { registry = "https://pypi.org/simple" } }]

[package.optional-dependencies]
plot = [{ name = "matplotlib" }]

[package.dev-dependencies]
test = [{ name = "pytest" }, { name = "numpy", version = "2.4.6" }]

[[package]]
name = "matplotlib"
version = "3.10.0"
source = { registry = "https://pypi.org/simple" }
dependencies = [{ name = "numpy", version = "2.5.4" }]
sdist = { url = "https://files.example/matplotlib.tar.gz", hash = "sha256:3333333333333333333333333333333333333333333333333333333333333333" }

[[package]]
name = "numpy"
version = "2.4.6"
source = { registry = "https://pypi.org/simple" }

[[package]]
name = "numpy"
version = "2.5.4"
source = { registry = "https://pypi.org/simple" }

[[package]]
name = "pytest"
version = "8.4.0"
source = { git = "https://github.com/pytest-dev/pytest.git?rev=8.4.0#89abcdef" }
"#;
        assert_eq!(
            packages("uv.lock", lock),
            [
                "pkg:pypi/matplotlib@3.10.0 Optional pkg:pypi/numpy@2.5.4",
                "pkg:pypi/numpy@2.4.6 Excluded",
                "pkg:pypi/numpy@2.5.4 Required",
                "pkg:pypi/pytest@8.4.0?vcs_url=git%2Bhttps:%2F%2Fgithub.com%2Fpytest-dev%2Fpytest.git\
                 %4089abcdef Excluded",
            ]
        );

        let manifest = r#"
[build-system]
requires = ["maturin>=1.7,<2"]

[project]
name = "Widgets"
dependencies = ["ruamel.yaml ; python_version < '3.13'", "numpy>=1.26"]
optional-dependencies.all = ["widgets[plot]", "Typing_Extensions"]

[dependency-groups]
test = ["pytest", { include-group = "docs" }]
"#;
        assert_eq!(
            packages("pyproject.toml", manifest),
            [
                "pkg:pypi/maturin Excluded",
                "pkg:pypi/numpy Required",
                "pkg:pypi/pytest Excluded",
                "pkg:pypi/ruamel-yaml Required",
                "pkg:pypi/typing-extensions Optional",
            ]
        );
    }

    #[test]
    fn a_package_of_npm_needs_the_copy_that_node_finds() {
        let npm = r#"{ "lockfileVersion": 3, "packages": {
            "": { "dependencies": { "@acme/a": "^1", "b": "^2", "local": "*" }, "devDependencies": { "c": "*" } },
            "local": { "optionalDependencies": { "d": "*" } },
            "node_modules/@acme/a": { "version": "1.0.0", "integrity": "sha512-/w==", "dependencies": { "b": "^1" }, "devDependencies": { "c": "*" } },
            "node_modules/@acme/a/node_modules/b": { "version": "1.5.0", "dependencies": { "c": "*" } },
            "node_modules/b": { "version": "2.0.0" },
            "node_modules/c": { "version": "3.0.0" },
            "node_modules/d": { "version": "4.0.0" },
            "node_modules/local": { "resolved": "local", "link": true }
        } }"#;
        let bun = r#"{ "lockfileVersion": 1,
            "workspaces": {
                "": { "dependencies": { "@acme/a": "^1", "b": "^2", }, "devDependencies": { "c": "*" }, },
                "local": { "optionalDependencies": { "d": "*" }, },
            },
            "packages": {
                "@acme/a": ["@acme/a@1.0.0", "", { "dependencies": { "b": "^1" } }, "sha512-/w=="],
                "@acme/a/b": ["b@1.5.0", "", { "dependencies": { "c": "*" } }, ""],
                "b": ["b@2.0.0", "", {}, ""],
                "c": ["c@3.0.0", "", {}, ""],
                "d": ["d@4.0.0", "", {}, ""],
                "local": ["local@workspace:local"],
            },
        }"#;
        let pnpm = "\
lockfileVersion: '9.0'
importers:
  .:
    dependencies:
      '@acme/a':
        specifier: ^1
        version: 1.0.0(c@3.0.0)
      b:
        specifier: ^2
        version: 2.0.0
    devDependencies:
      c:
        specifier: '*'
        version: 3.0.0
  local:
    optionalDependencies:
      alias:
        specifier: npm:d@*
        version: d@4.0.0
packages:
  '@acme/a@1.0.0':
    resolution: {integrity: sha512-/w==}
  b@1.5.0:
    resolution: {integrity: sha512-/w==}
  b@2.0.0:
    resolution: {integrity: sha512-/w==}
  c@3.0.0:
    resolution: {integrity: sha512-/w==}
  d@4.0.0:
    resolution: {integrity: sha512-/w==}
snapshots:
  '@acme/a@1.0.0(c@3.0.0)':
    dependencies:
      b: 1.5.0
  b@1.5.0:
    dependencies:
      c: 3.0.0
  b@2.0.0: {}
";
        for (name, text) in [
            ("package-lock.json", npm),
            ("bun.lock", bun),
            ("pnpm-lock.yaml", pnpm),
        ] {
            assert_eq!(
                packages(name, text),
                [
                    "pkg:npm/%40acme/a@1.0.0 Required pkg:npm/b@1.5.0",
                    "pkg:npm/b@1.5.0 Required pkg:npm/c@3.0.0",
                    "pkg:npm/b@2.0.0 Required",
                    "pkg:npm/c@3.0.0 Required",
                    "pkg:npm/d@4.0.0 Optional",
                ],
                "{name}"
            );
        }
        let integrity = "sha512-ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0=";
        assert_eq!(
            npm_hash(integrity),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    fn npm_hash(integrity: &str) -> String {
        npm("abc", "1.0.0", integrity).1.hash.unwrap().1
    }

    #[test]
    fn a_pixi_lock_names_packages_of_conda_and_of_pypi() {
        let lock = "\
version: 7
packages:
- conda: https://conda.anaconda.org/conda-forge/linux-64/_openmp_mutex-4.5-20_gnu.conda
  sha256: 4444444444444444444444444444444444444444444444444444444444444444
- conda: https://conda.anaconda.org/conda-forge/noarch/ca-certificates-2026.1.4-hbd8a1cb_0.tar.bz2
- pypi: https://files.example/Sphinx_Design-0.6.1-py3-none-any.whl
  name: Sphinx_Design
  version: 0.6.1
- pypi: ./
  name: widgets
";
        assert_eq!(
            packages("pixi.lock", lock),
            [
                "pkg:conda/_openmp_mutex@4.5?build=20_gnu&channel=conda-forge&subdir=linux-64\
                 &type=conda Required",
                "pkg:conda/ca-certificates@2026.1.4?build=hbd8a1cb_0&channel=conda-forge\
                 &subdir=noarch&type=tar.bz2 Required",
                "pkg:pypi/sphinx-design@0.6.1 Required",
            ]
        );
        let old = inventory(&[("pixi.lock", "version: 1\npackage: []\n")], &[]);
        assert!(format!("{:#}", old.unwrap_err()).contains("version 1 of the format"));
    }

    #[test]
    fn source_trees_are_named_by_the_place_they_come_from() {
        let zon = r#".{
            .name = .widgets, // not } a brace, nor "a quote
            .dependencies = .{
                // .old = .{ .url = "git+https://github.com/acme/old#1", .hash = "x" },
                .zig_common = .{
                    .url = "git+https://github.com/Stackhands/zig-common?ref=v0.22.3#da2cd2fd0a26c4051c07e7b37418ee8d3417ae89",
                    .hash = "zig_common-0.22.3-x}",
                },
                .local = .{ .path = "lib" },
                .tarball = .{ .url = "https://example.org/tarball-1.tar.gz", .hash = "y" },
            },
            .paths = .{ "src" },
        }"#;
        assert_eq!(
            packages("build.zig.zon", zon),
            [
                "pkg:generic/tarball?download_url=https:%2F%2Fexample.org%2Ftarball-1.tar.gz Required",
                "pkg:github/stackhands/zig-common@da2cd2fd0a26c4051c07e7b37418ee8d3417ae89 Required",
            ]
        );
        assert_eq!(packages("build.zig.zon", ".{ .name = .widgets }"), [""; 0]);

        let hash = "source_hash = 5555555555555555555555555555555555555555555555555555555555555555";
        for (name, wrap, purl) in [
            (
                "linkcell",
                "[wrap-git]\nurl = https://github.com/d-SEAMS/linkcell.git\nrevision = v0.7.0\n"
                    .into(),
                "pkg:github/d-seams/linkcell@v0.7.0",
            ),
            (
                "artn",
                "[wrap-git]\nurl=https://gitlab.com/mammasmias/artn-plugin.git\nrevision=d5eacb\n"
                    .into(),
                "pkg:gitlab/mammasmias/artn-plugin@d5eacb",
            ),
            (
                "eigen",
                format!(
                    "[wrap-file]\ndirectory = eigen-3.4.0\nsource_url = https://gitlab.com/libeigen/eigen/-/archive/3.4.0/eigen-3.4.0.tar.bz2\n{hash}\n"
                ),
                "pkg:gitlab/libeigen/eigen@3.4.0",
            ),
            (
                "nanobind",
                format!(
                    "[wrap-file]\nsource_url = https://github.com/wjakob/nanobind/archive/refs/tags/v2.14.0.tar.gz\n{hash}\n"
                ),
                "pkg:github/wjakob/nanobind@v2.14.0",
            ),
            (
                "nlohmann_json",
                format!(
                    "[wrap-file]\nsource_url = https://github.com/nlohmann/json/releases/download/v3.12.0/include.zip\n{hash}\n"
                ),
                "pkg:github/nlohmann/json@v3.12.0",
            ),
            (
                "lua",
                format!(
                    "[wrap-file]\ndirectory = lua-5.4.4\nsource_url = https://www.lua.org/ftp/lua-5.4.4.tar.gz\n{hash}\n"
                ),
                "pkg:generic/lua@5.4.4?download_url=https:%2F%2Fwww.lua.org%2Fftp%2Flua-5.4.4.tar.gz",
            ),
        ] {
            let found: String = packages(&format!("{name}.wrap"), &wrap).concat();
            assert_eq!(found, format!("{purl} Required"));
        }
        assert!(inventory(&[("empty.wrap", "[wrap-file]\ndirectory = x\n")], &[]).is_err());
    }

    #[test]
    fn a_manifest_without_versions_names_the_packages() {
        let fpm = r#"
name = "widgets"
[dependencies]
stdlib = "*"
[dev-dependencies]
test-drive = { git = "https://github.com/fortran-lang/test-drive.git", tag = "v0.6.1" }
helper = { path = "helper" }
"#;
        assert_eq!(
            packages("fpm.toml", fpm),
            [
                "pkg:generic/stdlib Required",
                "pkg:github/fortran-lang/test-drive@v0.6.1 Excluded",
            ]
        );
        let julia = r#"
name = "Widgets"
[deps]
CEnum = "fa961155-64e5-5f13-b03f-caf6b980ea82"
[extras]
Test = "8dfed614-e22c-5e08-85e1-65c5234f0b40"
[compat]
CEnum = "0.5"
"#;
        assert_eq!(
            packages("Project.toml", julia),
            [
                "pkg:julia/CEnum?uuid=fa961155-64e5-5f13-b03f-caf6b980ea82 Required",
                "pkg:julia/Test?uuid=8dfed614-e22c-5e08-85e1-65c5234f0b40 Excluded",
            ]
        );
    }

    #[test]
    fn the_manifest_of_each_language_names_the_packages() {
        let description = "Package: widgets\nDepends:\n    R (>= 4.2.0)\nImports: cli,\n    rlang (>= 1.1.0),\n    stats\n\
                           LinkingTo:\n    cpp11\nSuggests:\n    knitr (>= 1.45)\nURL: https://example.org/a,b\n";
        let nim = "version = \"1.2.0\"\nrequires \"nim >= 2.0.0\"  # it's needed\nrequires \"cligen\", \"checksums>=0.2.0\"\n";
        let gem = "Gem::Specification.new do |spec|\n  # spec.add_dependency 'old'\n  spec.add_dependency 'rb_sys', '~> 0.9'\n\
                   \x20 spec.add_development_dependency(\"rake\", \">= 13\", \"< 15\")\nend\n";
        let lisp = ";;; widgets.el --- Widgets -*- lexical-binding: t; -*-\n\
                    ;; Package-Requires: ((emacs \"29.1\")\n;;   (org \"9.5\"))\n(defun widgets () (message \"(x)\"))\n";
        let flake = r#"{"root": "root", "nodes": {
            "nixpkgs": {"locked": {"type": "github", "owner": "NixOS", "repo": "nixpkgs", "narHash": "sha256-x",
                                   "rev": "50ab793786d9de88ee30ec4e4c24fb4236fc2674"}},
            "here": {"locked": {"type": "path", "path": "/src"}},
            "root": {"inputs": {"nixpkgs": "nixpkgs"}}}}"#;
        let container = "ARG X=1\nFROM --platform=linux/amd64 rust:1.89.0-slim AS build\nRUN echo from\nFROM build AS test\n\
                         FROM ghcr.io/acme/base:3@sha256:00ff\nFROM scratch\n";
        for (name, text, found) in [
            (
                "DESCRIPTION",
                description,
                vec![
                    "pkg:cran/cli Required",
                    "pkg:cran/cpp11 Required",
                    "pkg:cran/knitr Optional",
                    "pkg:cran/rlang Required",
                ],
            ),
            (
                "widgets.nimble",
                nim,
                vec![
                    "pkg:generic/checksums Required",
                    "pkg:generic/cligen Required",
                    "pkg:generic/nim Required",
                ],
            ),
            (
                "widgets.gemspec",
                gem,
                vec!["pkg:gem/rake Excluded", "pkg:gem/rb_sys Required"],
            ),
            (
                "widgets.el",
                lisp,
                vec!["pkg:generic/emacs Required", "pkg:generic/org Required"],
            ),
            (
                "flake.lock",
                flake,
                vec!["pkg:github/nixos/nixpkgs@50ab793786d9de88ee30ec4e4c24fb4236fc2674 Required"],
            ),
            (
                "Dockerfile",
                container,
                vec![
                    "pkg:docker/acme/base@sha256:00ff?repository_url=ghcr.io Required",
                    "pkg:docker/rust@1.89.0-slim Required",
                ],
            ),
        ] {
            assert_eq!(packages(name, text), found, "{name}");
        }

        let Inventory(listing) = inventory(&[("widgets.gemspec", gem)], &[]).unwrap();
        let range = ("meerkat:requirement", ">= 13, < 15".to_string());
        assert!(listing.packages["pkg:gem/rake"].properties.contains(&range));

        let variable = inventory(&[("Dockerfile", "FROM alpine:${VERSION}\n")], &[]).unwrap_err();
        assert!(format!("{variable:#}").contains("alpine:${VERSION}"));
    }

    #[test]
    fn the_files_of_a_project_are_found_by_their_names() {
        let dir = TempDir::new().unwrap();
        fs::create_dir(dir.path().join("subprojects")).unwrap();
        for (name, text) in [
            ("widgets.el", ";; Package-Requires: ((emacs \"29.1\"))\n"),
            ("other.el", "(provide 'other)\n"),
            ("widgets.nimble", ""),
            ("uv.lock", ""),
            ("pyproject.toml", ""),
            ("flake.lock", ""),
            ("subprojects/lua.wrap", ""),
        ] {
            fs::write(dir.path().join(name), text).unwrap();
        }
        let (release, dev) = Inventory::files_in(dir.path()).unwrap();
        let expected = [
            "uv.lock",
            "widgets.nimble",
            "widgets.el",
            "subprojects/lua.wrap",
        ];
        assert_eq!(release, expected.map(|name| dir.path().join(name)));
        assert_eq!(dev, [dir.path().join("flake.lock")]);
    }

    #[test]
    fn every_reference_of_a_document_leads_to_one_of_its_components() {
        let requirements = "[project]\nname = 'widgets'\ndependencies = ['syn', 'numpy>=2']\n";
        let pixi = "\
version: 6
packages:
- pypi: https://files.example/numpy-2.5.4.whl
  name: numpy
  version: 2.5.4
";
        let files = [("Cargo.lock", CARGO), ("pyproject.toml", requirements)];
        let all = inventory(&files, &[("pixi.lock", pixi)]).unwrap();
        let bom = document(&all, Some("x86_64-linux-musl"));
        let me = "pkg:github/acme/widgets@v1.2.0";
        assert_eq!(bom["metadata"]["component"]["purl"], me);
        assert_eq!(
            bom["metadata"]["component"]["licenses"],
            json!([{ "expression": "MIT OR Apache-2.0" }])
        );
        assert_eq!(bom["metadata"]["tools"]["components"][1]["name"], "zig");

        let components = bom["components"].as_array().unwrap();
        let text = |value: &Value| value.as_str().unwrap().to_string();
        let mut refs: BTreeSet<String> = components.iter().map(|c| text(&c["bom-ref"])).collect();
        assert_eq!(refs.len(), components.len());
        refs.insert(me.into());
        for entry in bom["dependencies"].as_array().unwrap() {
            assert!(refs.contains(&text(&entry["ref"])), "{entry}");
            for need in entry["dependsOn"].as_array().unwrap() {
                assert!(refs.contains(&text(need)), "{entry}");
            }
        }
        let named = |name: &str| components.iter().filter(|c| c["name"] == name).count();
        assert_eq!((named("syn"), named("numpy"), named("musl")), (3, 2, 1));
        let excluded: Vec<&Value> = components
            .iter()
            .filter(|c| c["scope"] == "excluded")
            .collect();
        assert_eq!(excluded.len(), 1);
        assert_eq!(excluded[0]["purl"], "pkg:pypi/numpy@2.5.4");

        assert_eq!(bom, document(&all, Some("x86_64-linux-musl")));
        let other = document(&all, None);
        assert_ne!(bom["serialNumber"], other["serialNumber"]);
        let uuid = text(&other["serialNumber"]);
        assert_eq!((uuid.len(), uuid.matches('-').count()), (45, 4));
    }

    #[test]
    fn a_file_that_two_lists_name_counts_for_the_release() {
        let all = inventory(&[("Cargo.lock", CARGO)], &[("Cargo.lock", CARGO)]).unwrap();
        assert!(
            all.0
                .packages
                .values()
                .all(|package| package.scope == Scope::Required)
        );
        assert!(inventory(&[("notes.txt", "")], &[]).is_err());
        assert!(Inventory::read(&[PathBuf::from("missing/Cargo.lock")], &[]).is_err());
    }
}
