//! Research software standards interoperability exporters:
//! - CITATION.cff (CFF v1.2.0) — GitHub native citation widget + Software Heritage
//! - codemeta.json (CodeMeta v3.1 / Schema.org JSON-LD) — Zenodo/DataCite/SciCodes
//! - BibLaTeX `@software` / `@softwareversion` (Di Cosmo 2020 / arXiv:2610.00528)
//! - RO-Crate 1.1 (`ro-crate-metadata.json` JSON-LD) — archival research objects

use serde_json::{Value, json};

use crate::config::ProjectConfig;
use crate::model::{
    CitationManifest, CodebaseMetrics, GitHealthMetrics, StatsSnapshot,
};

fn yaml_quote(s: &str) -> String {
    let escaped = s.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}

/// Generate a valid CITATION.cff (cff-version 1.2.0) from `meerkat.toml`,
/// optional `citations.toml`, and local Git/version metadata.
pub fn export_citation_cff(
    cfg: &ProjectConfig,
    citations: Option<&CitationManifest>,
    git_health: Option<&GitHealthMetrics>,
    version: &str,
) -> String {
    let repo_url = if !cfg.repo.is_empty() {
        format!("https://github.com/{}", cfg.repo)
    } else {
        String::new()
    };
    let license = git_health
        .map(|g| g.license.as_str())
        .filter(|s| !s.is_empty() && *s != "Custom")
        .unwrap_or("MIT");
    let author = if !cfg.output.author.is_empty() {
        cfg.output.author.as_str()
    } else {
        cfg.name.as_str()
    };

    let mut lines = vec![
        "cff-version: 1.2.0".to_string(),
        format!(
            "message: {}",
            yaml_quote(&format!(
                "If you use {}, please cite it using the metadata from this file.",
                cfg.name
            ))
        ),
        "type: software".to_string(),
        format!("title: {}", yaml_quote(&cfg.name)),
        format!("version: {}", yaml_quote(version)),
        format!("license: {}", yaml_quote(license)),
        "authors:".to_string(),
        format!("  - name: {}", yaml_quote(author)),
    ];

    if !repo_url.is_empty() {
        lines.push(format!("repository-code: {}", yaml_quote(&repo_url)));
    }
    if !cfg.docs_url.is_empty() {
        lines.push(format!("url: {}", yaml_quote(&cfg.docs_url)));
    }

    let mut identifiers: Vec<(String, String, String)> = Vec::new();
    if let Some(gh) = git_health {
        if !gh.swhid.is_empty() {
            identifiers.push((
                "swh".into(),
                gh.swhid.clone(),
                "Software Heritage archival snapshot".into(),
            ));
        }
    }
    for d in &cfg.dois {
        if d.own && !d.doi.is_empty() {
            identifiers.push(("doi".into(), d.doi.clone(), d.label.clone()));
        }
    }
    if !identifiers.is_empty() {
        lines.push("identifiers:".into());
        for (kind, val, desc) in identifiers {
            lines.push(format!("  - type: {kind}"));
            lines.push(format!("    value: {}", yaml_quote(&val)));
            if !desc.is_empty() {
                lines.push(format!("    description: {}", yaml_quote(&desc)));
            }
        }
    }

    if let Some(man) = citations {
        if let Some(base) = man
            .entries
            .iter()
            .find(|e| e.always)
            .or_else(|| man.entries.first())
        {
            lines.push("preferred-citation:".into());
            lines.push("  type: article".into());
            lines.push(format!("  title: {}", yaml_quote(&base.label)));
            lines.push("  authors:".into());
            lines.push(format!("    - name: {}", yaml_quote(author)));
            if !base.doi.is_empty() {
                lines.push(format!("  doi: {}", yaml_quote(&base.doi)));
            }
            lines.push(format!("  notes: {}", yaml_quote(&base.citation)));
        }
    }

    lines.join("\n") + "\n"
}

/// Generate a CodeMeta v3.1 / Schema.org JSON-LD `codemeta.json`.
pub fn export_codemeta_json(
    cfg: &ProjectConfig,
    citations: Option<&CitationManifest>,
    git_health: Option<&GitHealthMetrics>,
    codebase: Option<&CodebaseMetrics>,
    version: &str,
) -> Value {
    let repo_url = if !cfg.repo.is_empty() {
        format!("https://github.com/{}", cfg.repo)
    } else {
        String::new()
    };
    let license_spdx = git_health
        .map(|g| g.license.as_str())
        .filter(|s| !s.is_empty() && *s != "Custom")
        .unwrap_or("MIT");

    let langs: Vec<String> = codebase
        .map(|cb| {
            cb.languages
                .iter()
                .filter(|l| l.code > 0)
                .take(6)
                .map(|l| l.name.clone())
                .collect()
        })
        .unwrap_or_default();

    let mut identifiers: Vec<String> = Vec::new();
    for d in &cfg.dois {
        if d.own && !d.doi.is_empty() {
            identifiers.push(format!("https://doi.org/{}", d.doi));
        }
    }
    if let Some(gh) = git_health {
        if !gh.swhid.is_empty() {
            identifiers.push(gh.swhid.clone());
        }
    }

    let ref_pub: Vec<Value> = citations
        .map(|m| {
            m.entries
                .iter()
                .filter(|e| e.own && !e.doi.is_empty())
                .map(|e| {
                    json!({
                        "@type": "ScholarlyArticle",
                        "name": e.label,
                        "identifier": format!("https://doi.org/{}", e.doi),
                        "description": e.citation,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let mut obj = json!({
        "@context": "https://w3id.org/codemeta/3.0",
        "@type": "SoftwareSourceCode",
        "name": cfg.name,
        "version": version,
        "license": format!("https://spdx.org/licenses/{license_spdx}"),
    });

    let map = obj.as_object_mut().unwrap();
    if !repo_url.is_empty() {
        map.insert("codeRepository".into(), json!(repo_url));
        map.insert("issueTracker".into(), json!(format!("{repo_url}/issues")));
    }
    if !cfg.docs_url.is_empty() {
        map.insert("url".into(), json!(cfg.docs_url));
    }
    if !cfg.output.author.is_empty() {
        map.insert(
            "author".into(),
            json!([{ "@type": "Organization", "name": cfg.output.author }]),
        );
    }
    if !langs.is_empty() {
        map.insert("programmingLanguage".into(), json!(langs));
    }
    if !identifiers.is_empty() {
        map.insert("identifier".into(), json!(identifiers));
    }
    if !ref_pub.is_empty() {
        map.insert("referencePublication".into(), json!(ref_pub));
    }

    obj
}

/// Format a BibLaTeX `@software` / `@softwareversion` entry (Di Cosmo 2020 /
/// arXiv:2610.00528), carrying version, repository URL, DOI, and SWHID.
pub fn format_biblatex_software(
    cfg: &ProjectConfig,
    git_health: Option<&GitHealthMetrics>,
    version: &str,
    year: &str,
) -> String {
    let key = format!("{}{}", cfg.slug.replace('-', "_"), year);
    let author = if !cfg.output.author.is_empty() {
        cfg.output.author.as_str()
    } else {
        cfg.name.as_str()
    };
    let repo_url = if !cfg.repo.is_empty() {
        format!("https://github.com/{}", cfg.repo)
    } else {
        cfg.docs_url.clone()
    };

    let mut lines = vec![
        format!("@software{{{key},"),
        format!("  title        = {{{}}},", cfg.name),
        format!("  author       = {{{{{author}}}}},"),
        format!("  version      = {{{version}}},"),
        format!("  year         = {{{year}}},"),
    ];
    if !repo_url.is_empty() {
        lines.push(format!("  repository   = {{{repo_url}}},"));
    }
    if !cfg.docs_url.is_empty() {
        lines.push(format!("  url          = {{{}}},", cfg.docs_url));
    }
    if let Some(own_doi) = cfg.dois.iter().find(|d| d.own && !d.doi.is_empty()) {
        lines.push(format!("  doi          = {{{}}},", own_doi.doi));
    }
    if let Some(gh) = git_health {
        if !gh.swhid.is_empty() {
            lines.push(format!("  swhid        = {{{}}},", gh.swhid));
        }
        if !gh.license.is_empty() && gh.license != "Custom" {
            lines.push(format!("  license      = {{{}}},", gh.license));
        }
    }
    lines.push("}".into());
    lines.join("\n") + "\n"
}

/// Export an RO-Crate 1.1 (`ro-crate-metadata.json`) JSON-LD research object
/// describing the software project, adoption snapshot artifacts, and FAIR4RS state.
pub fn export_rocrate_jsonld(
    snap: &StatsSnapshot,
    citations: Option<&CitationManifest>,
) -> Value {
    let repo_url = if !snap.project.repo.is_empty() {
        format!("https://github.com/{}", snap.project.repo)
    } else {
        String::new()
    };
    let license = snap
        .git_health
        .as_ref()
        .map(|g| g.license.as_str())
        .filter(|s| !s.is_empty() && *s != "Custom")
        .unwrap_or("MIT");

    let mut has_part = vec![
        json!({ "@id": "stats.capnp.bin" }),
        json!({ "@id": "stats.json" }),
    ];
    let mut graph = vec![
        json!({
            "@type": "CreativeWork",
            "@id": "ro-crate-metadata.json",
            "conformsTo": { "@id": "https://w3id.org/ro/crate/1.1" },
            "about": { "@id": "./" }
        }),
        json!({
            "@id": "stats.capnp.bin",
            "@type": "File",
            "name": "Packed Cap'n Proto adoption & codebase snapshot",
            "encodingFormat": "application/vnd.capnproto.packed",
            "dateModified": snap.updated_utc,
        }),
        json!({
            "@id": "stats.json",
            "@type": "File",
            "name": "JSON adoption & codebase snapshot",
            "encodingFormat": "application/json",
            "dateModified": snap.updated_utc,
        }),
    ];

    if let Some(man) = citations {
        for e in &man.entries {
            if !e.doi.is_empty() {
                let doi_url = format!("https://doi.org/{}", e.doi);
                has_part.push(json!({ "@id": doi_url }));
                graph.push(json!({
                    "@id": doi_url,
                    "@type": "ScholarlyArticle",
                    "name": e.label,
                    "identifier": doi_url,
                    "description": e.citation,
                }));
            }
        }
    }

    let mut root_dataset = json!({
        "@id": "./",
        "@type": ["Dataset", "SoftwareSourceCode"],
        "name": snap.project.name,
        "datePublished": snap.updated_utc,
        "license": format!("https://spdx.org/licenses/{license}"),
        "hasPart": has_part,
        "interactionStatistic": [
            {
                "@type": "InteractionCounter",
                "interactionType": "https://schema.org/DownloadAction",
                "userInteractionCount": snap.totals.all_downloads,
            },
            {
                "@type": "InteractionCounter",
                "interactionType": "https://schema.org/CiteAction",
                "userInteractionCount": snap.totals.citations,
            }
        ]
    });
    if !repo_url.is_empty() {
        root_dataset
            .as_object_mut()
            .unwrap()
            .insert("codeRepository".into(), json!(repo_url));
    }
    if let Some(ref gh) = snap.git_health {
        if !gh.swhid.is_empty() {
            root_dataset
                .as_object_mut()
                .unwrap()
                .insert("identifier".into(), json!(gh.swhid));
        }
    }

    // Insert root dataset at index 1 (conventional RO-Crate order)
    graph.insert(1, root_dataset);

    json!({
        "@context": "https://w3id.org/ro/crate/1.1/context",
        "@graph": graph
    })
}

/// Pure-Rust FIPS 180-4 SHA-256 (zero extra dependencies) used for deterministic
/// CycloneDX 1.6 SBOM binary digests and reproducible serial numbers.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, val) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(val);
        }
    }
    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

/// Deterministic RFC-4122-shaped UUID derived from SHA-256 (zero clock/RNG drift,
/// matching stackhands/eb-local's reproducible SBOM contract).
fn deterministic_urn_uuid(seed: &str) -> String {
    let hex = sha256_hex(seed.as_bytes());
    let mut bytes = [0u8; 16];
    for i in 0..16 {
        bytes[i] = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap_or(0);
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x50; // version 5 marker
    bytes[8] = (bytes[8] & 0x3f) | 0x80; // RFC 4122 variant
    format!(
        "urn:uuid:{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

pub struct SbomInput<'a> {
    pub app_name: &'a str,
    pub version: &'a str,
    pub repo: &'a str,
    pub license: &'a str,
    pub binary_name: Option<&'a str>,
    pub binary_sha256: Option<&'a str>,
    pub target: Option<&'a str>,
    pub commit: Option<&'a str>,
    pub toolchain_version: Option<&'a str>,
    pub cargo_lock_text: Option<&'a str>,
}

/// Export a deterministic CycloneDX 1.6 SBOM JSON document from `Cargo.lock` and
/// optional release binary metadata, modelled on `stackhands/eb-local`'s
/// `actions/attest-sbom`-compatible SBOM format.
pub fn export_cyclonedx_sbom(input: &SbomInput<'_>) -> Value {
    let me_purl = if !input.repo.is_empty() {
        format!("pkg:github/{}@v{}", input.repo, input.version)
    } else {
        format!("pkg:cargo/{}@{}", input.app_name, input.version)
    };

    let mut components: Vec<Value> = Vec::new();
    let mut direct_refs: Vec<String> = Vec::new();
    let mut seen_refs = std::collections::BTreeSet::new();

    if let Some(lock_text) = input.cargo_lock_text {
        if let Ok(doc) = toml::from_str::<toml::Value>(lock_text) {
            if let Some(pkgs) = doc.get("package").and_then(|v| v.as_array()) {
                let mut rows: Vec<(String, String, Option<String>, Option<String>)> = pkgs
                    .iter()
                    .filter_map(|p| {
                        let name = p.get("name")?.as_str()?.to_string();
                        let ver = p.get("version")?.as_str()?.to_string();
                        let source = p.get("source").and_then(|s| s.as_str()).map(str::to_string);
                        let checksum = p.get("checksum").and_then(|s| s.as_str()).map(str::to_string);
                        // Skip the root package itself (no registry source)
                        if source.is_none() && (name == input.app_name || name == "meerkat-stats") {
                            return None;
                        }
                        Some((name, ver, source, checksum))
                    })
                    .collect();
                rows.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
                for (name, ver, source, checksum) in rows {
                    let purl = format!("pkg:cargo/{name}@{ver}");
                    if !seen_refs.insert(purl.clone()) {
                        continue;
                    }
                    direct_refs.push(purl.clone());
                    let mut comp = json!({
                        "type": "library",
                        "bom-ref": purl,
                        "name": name,
                        "version": ver,
                        "purl": purl,
                    });
                    if let Some(chk) = checksum {
                        comp.as_object_mut().unwrap().insert(
                            "hashes".into(),
                            json!([{ "alg": "SHA-256", "content": chk }]),
                        );
                    }
                    if let Some(src) = source {
                        comp.as_object_mut().unwrap().insert(
                            "externalReferences".into(),
                            json!([{ "type": "distribution", "url": src }]),
                        );
                    }
                    components.push(comp);
                }
            }
        }
    }

    let mut props: Vec<Value> = Vec::new();
    if let Some(bn) = input.binary_name {
        props.push(json!({ "name": "file", "value": bn }));
    }
    if let Some(t) = input.target {
        props.push(json!({ "name": "target", "value": t }));
    }
    if let Some(c) = input.commit {
        props.push(json!({ "name": "commit", "value": c }));
    }

    let mut main_comp = json!({
        "type": "application",
        "bom-ref": me_purl,
        "name": input.app_name,
        "version": input.version,
        "purl": me_purl,
        "licenses": [{ "license": { "id": input.license } }],
    });
    if let Some(sha) = input.binary_sha256 {
        main_comp.as_object_mut().unwrap().insert(
            "hashes".into(),
            json!([{ "alg": "SHA-256", "content": sha }]),
        );
    }
    if !input.repo.is_empty() {
        main_comp.as_object_mut().unwrap().insert(
            "externalReferences".into(),
            json!([{ "type": "vcs", "url": format!("https://github.com/{}", input.repo) }]),
        );
    }
    if !props.is_empty() {
        main_comp
            .as_object_mut()
            .unwrap()
            .insert("properties".into(), json!(props));
    }

    let mut tool_components = vec![json!({
        "type": "application",
        "name": "meerkat",
        "version": env!("CARGO_PKG_VERSION"),
        "externalReferences": [{ "type": "vcs", "url": "https://github.com/TurtleTech-ehf/meerkat" }],
    })];
    if let Some(tc) = input.toolchain_version {
        tool_components.push(json!({
            "type": "application",
            "name": "rustc",
            "version": tc,
            "externalReferences": [{ "type": "website", "url": "https://www.rust-lang.org/" }],
        }));
    }

    let seed = format!(
        "{}#{}",
        me_purl,
        input.binary_sha256.unwrap_or(input.commit.unwrap_or("source"))
    );

    json!({
        "bomFormat": "CycloneDX",
        "specVersion": "1.6",
        "serialNumber": deterministic_urn_uuid(&seed),
        "version": 1,
        "metadata": {
            "component": main_comp,
            "tools": { "components": tool_components },
        },
        "components": components,
        "dependencies": [
            { "ref": me_purl, "dependsOn": direct_refs }
        ]
    })
}
