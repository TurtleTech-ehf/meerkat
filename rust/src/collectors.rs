//! Public aggregate API collectors (zero runtime telemetry) with cached fallback.

use rayon::prelude::*;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::env;

use crate::config::{AnticsConfig, DoiSpec, ZenodoSpec};
use crate::http::HttpFetcher;
use crate::model::{
    AnticsBreakdownRow, AnticsMetrics, CitationField, CollectorStatus, GitHubMetrics,
    PackageMetrics, ScholarlyMetrics, ScholarlyWork, ZenodoRecord, saturating_sum,
};

fn status_for(ok: bool, had_prev: bool) -> CollectorStatus {
    if ok {
        CollectorStatus::Ok
    } else if had_prev {
        CollectorStatus::Cached
    } else {
        CollectorStatus::Error
    }
}

fn val_u64(v: Option<&Value>) -> u64 {
    v.and_then(|x| x.as_u64().or_else(|| x.as_i64().map(|n| n.max(0) as u64)))
        .unwrap_or(0)
}

fn val_str(v: Option<&Value>) -> Option<String> {
    v.and_then(|x| x.as_str()).map(|s| s.to_string())
}

/// Enrich a PackageMetrics entry with downstream dependency impact via
/// `packages.ecosyste.ms` (dependent_packages_count / dependent_repos_count)
/// and `api.deps.dev` (`:dependents` direct count). Fails soft and preserves
/// cached counts when offline or rate-limited.
pub fn enrich_downstream_impact(
    ecosystems_reg: &str,
    deps_dev_sys: Option<&str>,
    pkg_name: &str,
    out: &mut PackageMetrics,
    fetcher: &dyn HttpFetcher,
) {
    let eco_url = format!(
        "https://packages.ecosyste.ms/api/v1/registries/{ecosystems_reg}/packages/{pkg_name}"
    );
    let dd_url = deps_dev_sys
        .filter(|_| !out.latest_version.is_empty() && out.latest_version != "n/a")
        .map(|sys| {
            format!(
                "https://api.deps.dev/v3alpha/systems/{sys}/packages/{pkg_name}/versions/{}:dependents",
                out.latest_version
            )
        });
    let (eco_data, dd_data) = rayon::join(
        || fetcher.get_json(&eco_url, None),
        || dd_url.as_deref().and_then(|u| fetcher.get_json(u, None)),
    );
    if let Some(data) = eco_data {
        let dp = val_u64(data.get("dependent_packages_count"));
        let dr = val_u64(data.get("dependent_repos_count"));
        if dp > 0 {
            out.dependent_packages = dp;
        }
        if dr > 0 {
            out.dependent_repos = dr;
        }
    }
    if let Some(dd) = dd_data {
        let direct = val_u64(dd.get("directDependentCount"));
        let total = val_u64(dd.get("dependentCount"));
        if direct > 0 {
            out.direct_dependents = direct;
        }
        if total > out.dependent_packages {
            out.dependent_packages = total;
        }
    }
}

/// Query Software Heritage for the latest archived snapshot SWHID of a GitHub repo.
pub fn collect_swhid(repo: &str, prev_swhid: &str, fetcher: &dyn HttpFetcher) -> String {
    if repo.is_empty() {
        return prev_swhid.to_string();
    }
    let url = format!(
        "https://archive.softwareheritage.org/api/1/origin/https://github.com/{repo}/visit/latest/"
    );
    if let Some(data) = fetcher.get_json(&url, None)
        && let Some(snap_id) = val_str(data.get("snapshot"))
        && !snap_id.is_empty()
    {
        return format!("swh:1:snp:{snap_id}");
    }
    prev_swhid.to_string()
}

pub fn collect_crate(
    name: &str,
    prev: Option<&PackageMetrics>,
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> PackageMetrics {
    let url = format!("https://crates.io/api/v1/crates/{name}");
    let web_url = format!("https://crates.io/crates/{name}");
    if let Some(data) = fetcher.get_json(&url, None)
        && let Some(c) = data.get("crate")
    {
        let latest = val_str(c.get("max_stable_version"))
            .or_else(|| val_str(c.get("newest_version")))
            .or_else(|| prev.map(|p| p.latest_version.clone()))
            .unwrap_or_else(|| "n/a".into());
        let versions = data
            .get("versions")
            .and_then(|v| v.as_array())
            .map(|a| a.len() as u32)
            .unwrap_or(0);
        let mut pm = PackageMetrics {
            name: name.into(),
            url: web_url,
            latest_version: latest,
            downloads: val_u64(c.get("downloads")),
            recent_downloads: val_u64(c.get("recent_downloads")),
            versions,
            status: CollectorStatus::Ok,
            fetched_at: now.into(),
            dependent_packages: prev.map(|p| p.dependent_packages).unwrap_or(0),
            dependent_repos: prev.map(|p| p.dependent_repos).unwrap_or(0),
            direct_dependents: prev.map(|p| p.direct_dependents).unwrap_or(0),
            ..Default::default()
        };
        enrich_downstream_impact("crates.io", Some("CARGO"), name, &mut pm, fetcher);
        return pm;
    }
    let mut out = prev.cloned().unwrap_or_default();
    out.name = name.into();
    if out.url.is_empty() {
        out.url = web_url;
    }
    if out.latest_version.is_empty() {
        out.latest_version = "n/a".into();
    }
    out.status = status_for(false, prev.is_some());
    if out.fetched_at.is_empty() {
        out.fetched_at = now.into();
    }
    out
}

pub fn collect_pypi(
    pkg: &str,
    prev: Option<&PackageMetrics>,
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> PackageMetrics {
    let (meta, (recent, overall)) = rayon::join(
        || fetcher.get_json(&format!("https://pypi.org/pypi/{pkg}/json"), None),
        || {
            rayon::join(
                || {
                    fetcher.get_json(
                        &format!("https://pypistats.org/api/packages/{pkg}/recent"),
                        None,
                    )
                },
                || {
                    fetcher.get_json(
                        &format!("https://pypistats.org/api/packages/{pkg}/overall?mirrors=false"),
                        None,
                    )
                },
            )
        },
    );

    let mut out = prev.cloned().unwrap_or_default();
    out.name = pkg.into();
    out.url = format!("https://pypi.org/project/{pkg}/");
    let mut any_ok = false;

    if let Some(m) = meta.as_ref()
        && let Some(info) = m.get("info")
    {
        any_ok = true;
        if let Some(v) = val_str(info.get("version")) {
            out.latest_version = v;
        }
        if let Some(rels) = m.get("releases").and_then(|r| r.as_object()) {
            out.releases = rels.len() as u32;
        }
    }
    if let Some(r) = recent.as_ref().and_then(|x| x.get("data")) {
        any_ok = true;
        out.last_day = val_u64(r.get("last_day"));
        out.last_week = val_u64(r.get("last_week"));
        out.last_month = val_u64(r.get("last_month"));
    }
    if let Some(arr) = overall
        .as_ref()
        .and_then(|x| x.get("data"))
        .and_then(|d| d.as_array())
    {
        any_ok = true;
        out.downloads = saturating_sum(
            arr.iter()
                .filter(|row| {
                    row.get("category").and_then(|c| c.as_str()) == Some("without_mirrors")
                })
                .map(|row| val_u64(row.get("downloads"))),
        );
    }

    if out.latest_version.is_empty() {
        out.latest_version = "n/a".into();
    }
    enrich_downstream_impact("pypi.org", Some("PYPI"), pkg, &mut out, fetcher);
    out.status = status_for(any_ok, prev.is_some());
    if any_ok || out.fetched_at.is_empty() {
        out.fetched_at = now.into();
    }
    out
}

pub fn collect_conda_forge(
    pkg: &str,
    prev: Option<&PackageMetrics>,
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> PackageMetrics {
    let data = fetcher.get_json(
        &format!("https://api.anaconda.org/package/conda-forge/{pkg}"),
        None,
    );
    let mut out = prev.cloned().unwrap_or_default();
    out.name = pkg.into();
    out.url = format!("https://anaconda.org/conda-forge/{pkg}");

    if let Some(d) = data.as_ref()
        && (d.get("files").is_some() || d.get("latest_version").is_some())
    {
        let files = d.get("files").and_then(|v| v.as_array());
        let mut ndownloads = saturating_sum(
            files
                .into_iter()
                .flatten()
                .map(|f| val_u64(f.get("ndownloads"))),
        );
        if ndownloads == 0 {
            ndownloads = val_u64(d.get("ndownloads"));
        }
        out.downloads = ndownloads;
        if let Some(v) = val_str(d.get("latest_version")) {
            out.latest_version = v;
        }
        if let Some(vers) = d.get("versions").and_then(|v| v.as_array()) {
            out.versions = vers.len() as u32;
        }
        if let Some(arr) = files {
            let mut plats = BTreeSet::new();
            for f in arr {
                if let Some(s) = f
                    .get("attrs")
                    .and_then(|a| a.get("subdir"))
                    .and_then(|s| s.as_str())
                    && !s.is_empty()
                {
                    plats.insert(s.to_string());
                }
            }
            out.platforms = plats.into_iter().collect();
        }
        out.status = CollectorStatus::Ok;
        out.fetched_at = now.into();
        return out;
    }

    if out.latest_version.is_empty() {
        out.latest_version = "n/a".into();
    }
    out.status = status_for(false, prev.is_some());
    if out.fetched_at.is_empty() {
        out.fetched_at = now.into();
    }
    out
}

pub fn collect_npm(
    pkg: &str,
    prev: Option<&PackageMetrics>,
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> PackageMetrics {
    let (meta, dl) = rayon::join(
        || fetcher.get_json(&format!("https://registry.npmjs.org/{pkg}/latest"), None),
        || {
            fetcher.get_json(
                &format!("https://api.npmjs.org/downloads/point/last-month/{pkg}"),
                None,
            )
        },
    );
    let mut out = prev.cloned().unwrap_or_default();
    out.name = pkg.into();
    out.url = format!("https://www.npmjs.com/package/{pkg}");
    let mut any_ok = false;

    if let Some(v) = meta.as_ref().and_then(|m| val_str(m.get("version"))) {
        any_ok = true;
        out.latest_version = v;
    }
    if let Some(d) = dl.as_ref()
        && d.get("downloads").is_some()
    {
        any_ok = true;
        let lm = val_u64(d.get("downloads"));
        out.last_month = lm;
        out.downloads = out.downloads.max(lm);
    }
    if out.latest_version.is_empty() {
        out.latest_version = "n/a".into();
    }
    enrich_downstream_impact("npmjs.org", Some("NPM"), pkg, &mut out, fetcher);
    out.status = status_for(any_ok, prev.is_some());
    if any_ok || out.fetched_at.is_empty() {
        out.fetched_at = now.into();
    }
    out
}

pub fn collect_cran(
    pkg: &str,
    prev: Option<&PackageMetrics>,
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> PackageMetrics {
    let month = fetcher.get_json(
        &format!("https://cranlogs.r-pkg.org/downloads/total/last-month/{pkg}"),
        None,
    );
    let mut out = prev.cloned().unwrap_or_default();
    out.name = pkg.into();
    out.url = format!("https://cran.r-project.org/package={pkg}");
    let mut any_ok = false;

    if let Some(first) = month
        .as_ref()
        .and_then(|m| m.as_array())
        .and_then(|a| a.first())
    {
        any_ok = true;
        let lm = val_u64(first.get("downloads"));
        out.last_month = lm;
        out.downloads = out.downloads.max(lm);
    }
    if out.latest_version.is_empty() {
        out.latest_version = "n/a".into();
    }
    out.status = status_for(any_ok, prev.is_some());
    if any_ok || out.fetched_at.is_empty() {
        out.fetched_at = now.into();
    }
    out
}

pub fn collect_github(
    repo: &str,
    prev: Option<&GitHubMetrics>,
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> GitHubMetrics {
    let token = env::var("GITHUB_TOKEN")
        .or_else(|_| env::var("GH_TOKEN"))
        .ok()
        .filter(|s| !s.is_empty());
    let tok = token.as_deref();

    let (meta, (releases, contributors)) = rayon::join(
        || fetcher.get_json(&format!("https://api.github.com/repos/{repo}"), tok),
        || {
            rayon::join(
                || {
                    fetcher.get_json(
                        &format!("https://api.github.com/repos/{repo}/releases?per_page=100"),
                        tok,
                    )
                },
                || {
                    fetcher.get_json(
                        &format!("https://api.github.com/repos/{repo}/contributors?per_page=100"),
                        tok,
                    )
                },
            )
        },
    );

    let mut out = prev.cloned().unwrap_or_default();
    out.repo = repo.into();
    out.url = format!("https://github.com/{repo}");
    let mut any_ok = false;

    if let Some(m) = meta.as_ref()
        && m.get("stargazers_count").is_some()
    {
        any_ok = true;
        out.stars = val_u64(m.get("stargazers_count"));
        out.forks = val_u64(m.get("forks_count"));
        out.watchers = val_u64(m.get("subscribers_count"));
        out.open_issues = val_u64(m.get("open_issues_count")) as u32;
    }
    if let Some(rels) = releases.as_ref().and_then(|r| r.as_array()) {
        any_ok = true;
        out.release_count = rels.len() as u32;
        out.latest_tag = rels
            .first()
            .and_then(|r| val_str(r.get("tag_name")))
            .unwrap_or_else(|| "n/a".into());
        out.release_downloads = saturating_sum(
            rels.iter()
                .filter_map(|r| r.get("assets").and_then(|a| a.as_array()))
                .flatten()
                .map(|a| val_u64(a.get("download_count"))),
        );
    }
    if let Some(contribs) = contributors.as_ref().and_then(|c| c.as_array()) {
        any_ok = true;
        out.contributors = contribs.len() as u32;
    }

    if out.latest_tag.is_empty() {
        out.latest_tag = "n/a".into();
    }
    out.status = status_for(any_ok, prev.is_some());
    if any_ok || out.fetched_at.is_empty() {
        out.fetched_at = now.into();
    }
    out
}

pub fn collect_scholarly(
    dois: &[DoiSpec],
    zenodo_specs: &[ZenodoSpec],
    prev: Option<&ScholarlyMetrics>,
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> ScholarlyMetrics {
    let prev_works: HashMap<&str, &ScholarlyWork> = prev
        .map(|p| p.works.iter().map(|w| (w.doi.as_str(), w)).collect())
        .unwrap_or_default();
    let prev_zen: HashMap<&str, &ZenodoRecord> = prev
        .map(|p| p.zenodo.iter().map(|z| (z.record_id.as_str(), z)).collect())
        .unwrap_or_default();

    type DoiResult = (ScholarlyWork, bool, Vec<(String, u64)>);
    let (work_results, zenodo_results): (Vec<DoiResult>, Vec<(ZenodoRecord, bool)>) = rayon::join(
        || {
            dois.par_iter()
                .map(|spec| {
                    let pw = prev_works.get(spec.doi.as_str()).copied();
                    let (crossref, (openalex, datacite)) = rayon::join(
                        || {
                            fetcher.get_json(
                                &format!("https://api.crossref.org/works/{}", spec.doi),
                                None,
                            )
                        },
                        || {
                            rayon::join(
                                || {
                                    fetcher.get_json(
                                        &format!(
                                            "https://api.openalex.org/works/https://doi.org/{}",
                                            spec.doi
                                        ),
                                        None,
                                    )
                                },
                                || {
                                    fetcher.get_json(
                                        &format!("https://api.datacite.org/dois/{}", spec.doi),
                                        None,
                                    )
                                },
                            )
                        },
                    );

                    let mut cr = pw.map(|p| p.crossref_citations).unwrap_or(0);
                    let mut oa = pw.map(|p| p.openalex_citations).unwrap_or(0);
                    let mut dc = pw.map(|p| p.datacite_citations).unwrap_or(0);
                    let mut w_ok = false;
                    let mut local_fields: Vec<(String, u64)> = Vec::new();

                    if let Some(msg) = crossref.as_ref().and_then(|c| c.get("message")) {
                        w_ok = true;
                        cr = val_u64(msg.get("is-referenced-by-count"));
                    }
                    if let Some(o) = openalex.as_ref() {
                        if o.get("cited_by_count").is_some() {
                            w_ok = true;
                            oa = val_u64(o.get("cited_by_count"));
                        }
                        if spec.own && oa > 0
                            && let Some(oa_id) = val_str(o.get("id")) {
                                let short_id = oa_id.rsplit('/').next().unwrap_or(&oa_id);
                                let group_url = format!(
                                    "https://api.openalex.org/works?filter=cites:{short_id}&group_by=primary_topic.field.id&per-page=10"
                                );
                                if let Some(grouped) = fetcher.get_json(&group_url, None)
                                    && let Some(arr) =
                                        grouped.get("group_by").and_then(|v| v.as_array())
                                    {
                                        for item in arr {
                                            let name = val_str(item.get("key_display_name"))
                                                .unwrap_or_default();
                                            let cnt = val_u64(item.get("count"));
                                            if !name.is_empty() && cnt > 0 {
                                                local_fields.push((name, cnt));
                                            }
                                        }
                                    }
                            }
                    }
                    if let Some(attrs) = datacite
                        .as_ref()
                        .and_then(|d| d.get("data"))
                        .and_then(|d| d.get("attributes"))
                        && attrs.get("citationCount").is_some() {
                            w_ok = true;
                            dc = val_u64(attrs.get("citationCount"));
                        }
                    let work = ScholarlyWork {
                        doi: spec.doi.clone(),
                        label: spec.label.clone(),
                        kind: spec.kind.clone(),
                        own: spec.own,
                        crossref_citations: cr,
                        openalex_citations: oa,
                        datacite_citations: dc,
                        citations: cr.max(oa).max(dc),
                        status: status_for(w_ok, pw.is_some()),
                        fetched_at: if w_ok {
                            now.into()
                        } else {
                            pw.map(|p| p.fetched_at.clone())
                                .unwrap_or_else(|| now.into())
                        },
                    };
                    (work, w_ok, local_fields)
                })
                .collect()
        },
        || {
            zenodo_specs
                .par_iter()
                .map(|zspec| {
                    let pz = prev_zen.get(zspec.record_id.as_str()).copied();
                    let zdata = fetcher.get_json(
                        &format!("https://zenodo.org/api/records/{}", zspec.record_id),
                        None,
                    );
                    let mut dl = pz.map(|p| p.unique_downloads).unwrap_or(0);
                    let mut views = pz.map(|p| p.unique_views).unwrap_or(0);
                    let mut z_ok = false;

                    if let Some(s) = zdata.as_ref().and_then(|d| d.get("stats")) {
                        z_ok = true;
                        dl = val_u64(s.get("unique_downloads").or_else(|| s.get("downloads")));
                        views = val_u64(s.get("unique_views").or_else(|| s.get("views")));
                    }
                    let rec = ZenodoRecord {
                        record_id: zspec.record_id.clone(),
                        doi: format!("10.5281/zenodo.{}", zspec.record_id),
                        label: zspec.label.clone(),
                        note: zspec.note.clone(),
                        unique_downloads: dl,
                        unique_views: views,
                        status: status_for(z_ok, pz.is_some()),
                        fetched_at: if z_ok {
                            now.into()
                        } else {
                            pz.map(|p| p.fetched_at.clone())
                                .unwrap_or_else(|| now.into())
                        },
                    };
                    (rec, z_ok)
                })
                .collect()
        },
    );

    let mut works = Vec::with_capacity(work_results.len());
    let mut field_counts: HashMap<String, u64> = HashMap::new();
    let mut any_ok = false;
    for (w, w_ok, fields) in work_results {
        any_ok = any_ok || w_ok;
        for (name, cnt) in fields {
            let total = field_counts.entry(name).or_insert(0);
            *total = total.saturating_add(cnt);
        }
        works.push(w);
    }

    let mut citing_fields: Vec<CitationField> = if !field_counts.is_empty() {
        field_counts
            .into_iter()
            .map(|(field, count)| CitationField { field, count })
            .collect()
    } else {
        prev.map(|p| p.citing_fields.clone()).unwrap_or_default()
    };
    citing_fields.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.field.cmp(&b.field)));
    citing_fields.truncate(8);

    let mut zenodo = Vec::with_capacity(zenodo_results.len());
    for (z, z_ok) in zenodo_results {
        any_ok = any_ok || z_ok;
        zenodo.push(z);
    }

    let total_citations = saturating_sum(works.iter().filter(|w| w.own).map(|w| w.citations));
    let zenodo_downloads = saturating_sum(zenodo.iter().map(|z| z.unique_downloads));
    let zenodo_views = saturating_sum(zenodo.iter().map(|z| z.unique_views));
    let ok = any_ok || (dois.is_empty() && zenodo_specs.is_empty());

    ScholarlyMetrics {
        works,
        zenodo,
        total_citations,
        zenodo_downloads,
        zenodo_views,
        status: status_for(ok, prev.is_some()),
        fetched_at: now.into(),
        citing_fields,
    }
}

fn normalize_breakdown(val: Option<&Value>, limit: usize) -> Vec<AnticsBreakdownRow> {
    let Some(arr) = val.and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for row in arr.iter().take(limit) {
        let label = ["dimension", "label", "name", "path", "key"]
            .iter()
            .find_map(|k| val_str(row.get(*k)).filter(|s| !s.is_empty()));
        if let Some(lbl) = label {
            let visitors = ["visitor_days", "visitors", "count", "views"]
                .iter()
                .map(|k| val_u64(row.get(*k)))
                .find(|&n| n > 0)
                .unwrap_or(0);
            let pageviews = ["pageviews", "views"]
                .iter()
                .map(|k| val_u64(row.get(*k)))
                .find(|&n| n > 0)
                .unwrap_or(visitors);
            out.push(AnticsBreakdownRow {
                label: lbl,
                visitors,
                pageviews,
            });
        }
    }
    out
}

pub fn collect_antics(
    cfg: &AnticsConfig,
    prev: Option<&AnticsMetrics>,
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> AnticsMetrics {
    let mut out = prev.cloned().unwrap_or_default();
    out.mode = cfg.mode.clone();
    out.period = cfg.period.clone();
    out.embed = cfg.embed;
    if !cfg.domain.is_empty() {
        out.domain = cfg.domain.clone();
    }
    if !cfg.widget_url.is_empty() {
        out.widget_url = cfg.widget_url.clone();
    }

    if cfg.share_token.is_empty() {
        if out.dashboard_url.is_empty() {
            out.dashboard_url = if !cfg.dashboard_url.is_empty() {
                cfg.dashboard_url.clone()
            } else {
                cfg.dashboard_base.clone()
            };
        }
        out.status = CollectorStatus::Ok;
        out.fetched_at = now.into();
        return out;
    }

    let (api_url, default_dash_url) = if cfg.mode == "dashboard" {
        (
            format!(
                "{}/api/d/{}?period={}",
                cfg.api_base, cfg.share_token, cfg.period
            ),
            format!("{}/d/{}", cfg.api_base, cfg.share_token),
        )
    } else {
        (
            format!(
                "{}/share/{}/overview?period={}",
                cfg.api_base, cfg.share_token, cfg.period
            ),
            format!("{}/share/{}", cfg.dashboard_base, cfg.share_token),
        )
    };
    out.dashboard_url = if !cfg.dashboard_url.is_empty() {
        cfg.dashboard_url.clone()
    } else {
        default_dash_url
    };

    let Some(data) = fetcher.get_json(&api_url, None) else {
        out.status = status_for(false, prev.is_some());
        if out.fetched_at.is_empty() {
            out.fetched_at = now.into();
        }
        return out;
    };

    if cfg.mode == "dashboard" {
        let traffic = data.get("traffic");
        if let Some(t) = val_str(data.get("title")) {
            out.title = t;
        }
        out.start = val_str(data.get("start")).unwrap_or_default();
        out.end = val_str(data.get("end")).unwrap_or_default();
        out.visitor_days = val_u64(traffic.and_then(|t| t.get("visitors")));
        out.pageviews = val_u64(traffic.and_then(|t| t.get("pageviews")));
        out.top_pages = normalize_breakdown(data.get("pages"), 5);
        out.top_sources = normalize_breakdown(data.get("sources"), 5);
        out.top_countries = normalize_breakdown(data.get("countries"), 5);
    } else {
        let ov = data.get("overview");
        let summary = ov.and_then(|o| o.get("summary"));
        if let Some(d) = val_str(data.get("domain")) {
            out.domain = d;
        }
        if let Some(t) = val_str(data.get("title")) {
            out.title = t;
        }
        out.visitor_days = val_u64(
            summary.and_then(|s| s.get("visitor_days").or_else(|| s.get("unique_visitors"))),
        );
        out.pageviews = val_u64(summary.and_then(|s| s.get("total_pageviews")));
        out.top_pages = normalize_breakdown(ov.and_then(|o| o.get("top_pages")), 5);
        out.top_sources = normalize_breakdown(ov.and_then(|o| o.get("top_sources")), 5);
        out.top_countries = normalize_breakdown(ov.and_then(|o| o.get("top_countries")), 5);
    }

    out.status = CollectorStatus::Ok;
    out.fetched_at = now.into();
    out
}
