//! Public aggregate API collectors (zero runtime telemetry) with cached fallback.

use rayon::prelude::*;
use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::env;
use std::fmt;

use crate::config::{AnticsConfig, DoiSpec, ZenodoSpec};
use crate::http::{
    HttpFetcher, encode_component, encode_path, is_path_segment, validate_remote_url,
};
use crate::model::{
    AnticsBreakdownRow, AnticsMetrics, CitationField, CollectorStatus, GitHubMetrics,
    PackageMetrics, ScholarlyMetrics, ScholarlyWork, ZenodoRecord, saturating_sum,
};

/// `Ok` for a fresh measurement, `Cached` while an earlier one is kept, `Error` without either.
pub(crate) fn status_for(ok: bool, prev: Option<CollectorStatus>) -> CollectorStatus {
    match (ok, prev) {
        (true, _) => CollectorStatus::Ok,
        (false, Some(CollectorStatus::Ok | CollectorStatus::Cached)) => CollectorStatus::Cached,
        (false, _) => CollectorStatus::Error,
    }
}

/// The status of an earlier package row, when it has a count to keep. Older versions also called
/// a row measured when only the name of the package was known.
fn counted(prev: Option<&PackageMetrics>) -> Option<CollectorStatus> {
    prev.filter(|row| row.downloads > 0 || row.last_month > 0)
        .map(|row| row.status)
}

/// A counter of a reply, or `None` when the reply does not carry it.
pub(crate) fn count(v: Option<&Value>) -> Option<u64> {
    v.and_then(|x| x.as_u64().or_else(|| x.as_i64().map(|n| n.max(0) as u64)))
}

/// Take over a counter the reply carries. A reply without it keeps the last measured value.
pub(crate) fn update(counter: &mut u64, reply: Option<&Value>) -> bool {
    let fresh = count(reply);
    *counter = fresh.unwrap_or(*counter);
    fresh.is_some()
}

pub(crate) fn val_u64(v: Option<&Value>) -> u64 {
    count(v).unwrap_or(0)
}

pub(crate) fn val_str(v: Option<&Value>) -> Option<String> {
    v.and_then(|x| x.as_str()).map(|s| s.to_string())
}

pub(crate) fn github_token() -> Option<String> {
    env::var("GITHUB_TOKEN")
        .or_else(|_| env::var("GH_TOKEN"))
        .ok()
        .filter(|s| !s.is_empty())
}

/// Whether `repo` names one GitHub repository as `owner/name`. Anything else could lead a
/// request that carries the token to another endpoint of the API.
pub(crate) fn is_github_slug(repo: &str) -> bool {
    repo.split_once('/')
        .is_some_and(|(owner, name)| is_path_segment(owner) && is_path_segment(name))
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
    if !is_github_slug(repo) {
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
    let data = fetcher.get_json(&format!("https://crates.io/api/v1/crates/{name}"), None);
    let mut out = prev.cloned().unwrap_or_default();
    out.name = name.into();
    out.url = format!("https://crates.io/crates/{name}");
    let mut measured = false;

    if let Some(d) = data.as_ref()
        && let Some(c) = d.get("crate")
    {
        if let Some(v) =
            val_str(c.get("max_stable_version")).or_else(|| val_str(c.get("newest_version")))
        {
            out.latest_version = v;
        }
        measured = update(&mut out.downloads, c.get("downloads"));
        update(&mut out.recent_downloads, c.get("recent_downloads"));
        if let Some(versions) = d.get("versions").and_then(|v| v.as_array()) {
            out.versions = versions.len() as u32;
        }
        enrich_downstream_impact("crates.io", Some("CARGO"), name, &mut out, fetcher);
    }

    if out.latest_version.is_empty() {
        out.latest_version = "n/a".into();
    }
    out.status = status_for(measured, counted(prev));
    if measured || out.fetched_at.is_empty() {
        out.fetched_at = now.into();
    }
    out
}

/// The parts of a PyPI project that the row shows. The files of its releases can be too many to
/// hold, so they are only passed by.
#[derive(serde::Deserialize)]
struct PypiProject {
    #[serde(default)]
    info: Option<Value>,
    #[serde(default)]
    releases: Option<HashMap<String, IgnoredAny>>,
}

fn read_pypi_project(pkg: &str, fetcher: &dyn HttpFetcher) -> Option<PypiProject> {
    let mut project = None;
    let url = format!("https://pypi.org/pypi/{pkg}/json");
    let whole = fetcher.read_json(&url, None, &mut |body| {
        project = Some(serde_json::from_reader(body)?);
        Ok(())
    });
    project.filter(|_| whole)
}

pub fn collect_pypi(
    pkg: &str,
    prev: Option<&PackageMetrics>,
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> PackageMetrics {
    let (meta, (recent, overall)) = rayon::join(
        || read_pypi_project(pkg, fetcher),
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

    // The page shows both counts, and neither may be a zero that nobody measured
    let (mut has_recent, mut has_total) = (false, false);
    if let Some(m) = meta.as_ref()
        && let Some(info) = m.info.as_ref()
    {
        if let Some(v) = val_str(info.get("version")) {
            out.latest_version = v;
        }
        if let Some(releases) = &m.releases {
            out.releases = releases.len() as u32;
        }
    }
    if let Some(r) = recent.as_ref().and_then(|x| x.get("data")) {
        update(&mut out.last_day, r.get("last_day"));
        update(&mut out.last_week, r.get("last_week"));
        has_recent = update(&mut out.last_month, r.get("last_month"));
    }
    if let Some(arr) = overall
        .as_ref()
        .and_then(|x| x.get("data"))
        .and_then(|d| d.as_array())
    {
        let mut daily = arr
            .iter()
            .filter(|row| row.get("category").and_then(|c| c.as_str()) == Some("without_mirrors"))
            .filter_map(|row| count(row.get("downloads")))
            .peekable();
        if daily.peek().is_some() {
            has_total = true;
            out.downloads = saturating_sum(daily);
        }
    }

    if out.latest_version.is_empty() {
        out.latest_version = "n/a".into();
    }
    enrich_downstream_impact("pypi.org", Some("PYPI"), pkg, &mut out, fetcher);
    let measured = has_recent && has_total;
    out.status = status_for(measured, counted(prev));
    if measured || out.fetched_at.is_empty() {
        out.fetched_at = now.into();
    }
    out
}

/// What the files of a conda package add up to. A popular package lists many thousands of them,
/// in a document that is too long to hold, so each one is dropped once it is counted.
#[derive(Default)]
struct CondaFiles {
    ndownloads: u64,
    platforms: BTreeSet<String>,
}

impl<'de> Deserialize<'de> for CondaFiles {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Files;

        impl<'de> Visitor<'de> for Files {
            type Value = CondaFiles;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("the files of a conda package")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<CondaFiles, A::Error> {
                let mut files = CondaFiles::default();
                while let Some(file) = seq.next_element::<Value>()? {
                    let ndownloads = val_u64(file.get("ndownloads"));
                    files.ndownloads = files.ndownloads.saturating_add(ndownloads);
                    let subdir = val_str(file.pointer("/attrs/subdir"));
                    files.platforms.extend(subdir.filter(|s| !s.is_empty()));
                }
                Ok(files)
            }
        }

        deserializer.deserialize_seq(Files)
    }
}

/// The parts of a conda package that the row shows. All others are skipped.
#[derive(Default)]
struct CondaPackage {
    files: Option<CondaFiles>,
    ndownloads: Option<Value>,
    latest_version: Option<Value>,
    versions: Option<Value>,
}

impl<'de> Deserialize<'de> for CondaPackage {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Package;

        impl<'de> Visitor<'de> for Package {
            type Value = CondaPackage;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a conda package")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<CondaPackage, A::Error> {
                let mut package = CondaPackage::default();
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "files" => package.files = map.next_value()?,
                        "ndownloads" => package.ndownloads = Some(map.next_value()?),
                        "latest_version" => package.latest_version = Some(map.next_value()?),
                        "versions" => package.versions = Some(map.next_value()?),
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                Ok(package)
            }
        }

        deserializer.deserialize_map(Package)
    }
}

pub fn collect_conda_forge(
    pkg: &str,
    prev: Option<&PackageMetrics>,
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> PackageMetrics {
    let mut data = None;
    let url = format!("https://api.anaconda.org/package/conda-forge/{pkg}");
    let whole = fetcher.read_json(&url, None, &mut |body| {
        data = Some(serde_json::from_reader::<_, CondaPackage>(body)?);
        Ok(())
    });
    let mut out = prev.cloned().unwrap_or_default();
    out.name = pkg.into();
    out.url = format!("https://anaconda.org/conda-forge/{pkg}");

    if let Some(d) = data.filter(|_| whole)
        && (d.files.is_some() || count(d.ndownloads.as_ref()).is_some())
    {
        match d.files.as_ref().map(|files| files.ndownloads) {
            Some(ndownloads) if ndownloads > 0 => out.downloads = ndownloads,
            _ => {
                update(&mut out.downloads, d.ndownloads.as_ref());
            }
        }
        if let Some(v) = val_str(d.latest_version.as_ref()) {
            out.latest_version = v;
        }
        if let Some(vers) = d.versions.as_ref().and_then(|v| v.as_array()) {
            out.versions = vers.len() as u32;
        }
        if let Some(files) = d.files {
            out.platforms = files.platforms.into_iter().collect();
        }
        out.status = CollectorStatus::Ok;
        out.fetched_at = now.into();
        return out;
    }

    if out.latest_version.is_empty() {
        out.latest_version = "n/a".into();
    }
    out.status = status_for(false, counted(prev));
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

    let version = meta.as_ref().and_then(|m| val_str(m.get("version")));
    let mut measured = false;
    if let Some(d) = dl.as_ref()
        && update(&mut out.last_month, d.get("downloads"))
    {
        measured = true;
        out.downloads = out.downloads.max(out.last_month);
    }
    if let Some(v) = version {
        out.latest_version = v;
    }
    if out.latest_version.is_empty() {
        out.latest_version = "n/a".into();
    }
    enrich_downstream_impact("npmjs.org", Some("NPM"), pkg, &mut out, fetcher);
    out.status = status_for(measured, counted(prev));
    if measured || out.fetched_at.is_empty() {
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
    let mut measured = false;

    if let Some(first) = month
        .as_ref()
        .and_then(|m| m.as_array())
        .and_then(|a| a.first())
        && update(&mut out.last_month, first.get("downloads"))
    {
        measured = true;
        out.downloads = out.downloads.max(out.last_month);
    }
    if out.latest_version.is_empty() {
        out.latest_version = "n/a".into();
    }
    out.status = status_for(measured, counted(prev));
    if measured || out.fetched_at.is_empty() {
        out.fetched_at = now.into();
    }
    out
}

/// GitHub lists 100 releases per page, newest first. A run reads at most this many pages.
const RELEASE_PAGES: u32 = 10;

/// How far the list of releases was read.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Reached {
    TheEnd,
    /// As many pages as one run reads.
    TheLimit,
    /// A page that did not arrive.
    AGap,
}

/// The releases of a repository, newest first, and how far the list was read. `None` when not
/// even the first page arrived.
fn read_releases(fetch: &dyn Fn(&str) -> Option<Value>) -> Option<(Vec<Value>, Reached)> {
    let mut releases = Vec::new();
    for page in 1..=RELEASE_PAGES {
        let reply = fetch(&format!("/releases?per_page=100&page={page}"));
        let Some(Value::Array(rows)) = reply else {
            return (page > 1).then_some((releases, Reached::AGap));
        };
        let last = rows.len() < 100;
        releases.extend(rows);
        if last {
            return Some((releases, Reached::TheEnd));
        }
    }
    Some((releases, Reached::TheLimit))
}

pub fn collect_github(
    repo: &str,
    prev: Option<&GitHubMetrics>,
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> GitHubMetrics {
    let token = github_token();
    let named = is_github_slug(repo);
    if !named {
        eprintln!("[warn] GitHub is not queried: {repo:?} is not an owner/name repository");
    }
    let fetch = |path: &str| {
        if !named {
            return None;
        }
        let url = format!("https://api.github.com/repos/{repo}{path}");
        fetcher.get_json(&url, token.as_deref())
    };
    let (meta, (releases, contributors)) = rayon::join(
        || fetch(""),
        || {
            rayon::join(
                || read_releases(&fetch),
                || fetch("/contributors?per_page=100"),
            )
        },
    );

    let mut out = prev.cloned().unwrap_or_default();
    out.repo = repo.into();
    out.url = format!("https://github.com/{repo}");
    // GitHub lists no contributors for a very large repository, so they do not decide this.
    let (mut has_repo, mut has_releases) = (false, false);

    if let Some(m) = meta.as_ref()
        && update(&mut out.stars, m.get("stargazers_count"))
    {
        has_repo = true;
        update(&mut out.forks, m.get("forks_count"));
        update(&mut out.watchers, m.get("subscribers_count"));
        if let Some(open_issues) = count(m.get("open_issues_count")) {
            out.open_issues = u32::try_from(open_issues).unwrap_or(u32::MAX);
        }
    }
    if let Some((rels, reached)) = releases {
        has_releases = reached != Reached::AGap;
        // A list that was not read to its end can raise the last numbers, never lower them
        let (least, least_downloads) = if reached == Reached::TheEnd {
            (0, 0)
        } else {
            (out.release_count, out.release_downloads)
        };
        out.release_count = least.max(rels.len() as u32);
        out.latest_tag = rels
            .first()
            .and_then(|r| val_str(r.get("tag_name")))
            .unwrap_or_else(|| "n/a".into());
        out.release_downloads = least_downloads.max(saturating_sum(
            rels.iter()
                .filter_map(|r| r.get("assets").and_then(|a| a.as_array()))
                .flatten()
                .map(|a| val_u64(a.get("download_count"))),
        ));
    }
    if let Some(contribs) = contributors.as_ref().and_then(|c| c.as_array()) {
        out.contributors = contribs.len() as u32;
    }

    if out.latest_tag.is_empty() {
        out.latest_tag = "n/a".into();
    }
    let measured = has_repo && has_releases;
    out.status = status_for(measured, prev.map(|p| p.status));
    if measured || out.fetched_at.is_empty() {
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
                    let doi = encode_path(&spec.doi);
                    let (crossref, (openalex, datacite)) = rayon::join(
                        || {
                            fetcher.get_json(
                                &format!("https://api.crossref.org/works/{doi}"),
                                None,
                            )
                        },
                        || {
                            rayon::join(
                                || {
                                    fetcher.get_json(
                                        &format!(
                                            "https://api.openalex.org/works/https://doi.org/{doi}"
                                        ),
                                        None,
                                    )
                                },
                                || {
                                    fetcher.get_json(
                                        &format!("https://api.datacite.org/dois/{doi}"),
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
                        w_ok |= update(&mut cr, msg.get("is-referenced-by-count"));
                    }
                    if let Some(o) = openalex.as_ref() {
                        w_ok |= update(&mut oa, o.get("cited_by_count"));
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
                    {
                        w_ok |= update(&mut dc, attrs.get("citationCount"));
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
                        status: status_for(w_ok, pw.map(|p| p.status)),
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
                    let (mut has_downloads, mut has_views) = (false, false);

                    if let Some(s) = zdata.as_ref().and_then(|d| d.get("stats")) {
                        has_downloads = update(
                            &mut dl,
                            s.get("unique_downloads").or_else(|| s.get("downloads")),
                        );
                        has_views =
                            update(&mut views, s.get("unique_views").or_else(|| s.get("views")));
                    }
                    let z_ok = has_downloads && has_views;
                    let rec = ZenodoRecord {
                        record_id: zspec.record_id.clone(),
                        doi: format!("10.5281/zenodo.{}", zspec.record_id),
                        label: zspec.label.clone(),
                        note: zspec.note.clone(),
                        unique_downloads: dl,
                        unique_views: views,
                        status: status_for(z_ok, pz.map(|p| p.status)),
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
    let kept = works
        .iter()
        .map(|w| w.status)
        .chain(zenodo.iter().map(|z| z.status))
        .find(|&status| status == CollectorStatus::Cached);
    let fetched_at = prev
        .map(|p| p.fetched_at.clone())
        .filter(|at| !ok && !at.is_empty())
        .unwrap_or_else(|| now.into());

    ScholarlyMetrics {
        works,
        zenodo,
        total_citations,
        zenodo_downloads,
        zenodo_views,
        status: status_for(ok, kept),
        fetched_at,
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

/// The aggregate endpoint of a shared dashboard, or `None` when a configured part could lead
/// the request elsewhere: the token is one path segment and the period one query value.
fn antics_api_url(cfg: &AnticsConfig) -> Option<String> {
    let (base, token) = (&cfg.api_base, &cfg.share_token);
    if !is_path_segment(token) || base.contains(['?', '#']) || validate_remote_url(base).is_err() {
        return None;
    }
    let period = encode_component(&cfg.period);
    Some(if cfg.mode == "dashboard" {
        format!("{base}/api/d/{token}?period={period}")
    } else {
        format!("{base}/share/{token}/overview?period={period}")
    })
}

/// Read the parts of a dashboard that its owner shares. A part the reply leaves out is no longer
/// shared and leaves the snapshot. A reply without any part is no measurement and changes nothing.
fn read_antics_reply(mode: &str, data: &Value, out: &mut AnticsMetrics) -> bool {
    let overview = data.get("overview");
    let (visitors, pageviews, panels) = if mode == "dashboard" {
        let traffic = data.get("traffic");
        (
            traffic.and_then(|t| t.get("visitors")),
            traffic.and_then(|t| t.get("pageviews")),
            [
                data.get("pages"),
                data.get("sources"),
                data.get("countries"),
            ],
        )
    } else {
        let summary = overview.and_then(|o| o.get("summary"));
        (
            summary.and_then(|s| s.get("visitor_days").or_else(|| s.get("unique_visitors"))),
            summary.and_then(|s| s.get("total_pageviews")),
            ["top_pages", "top_sources", "top_countries"]
                .map(|panel| overview.and_then(|o| o.get(panel))),
        )
    };
    let mut measured = update(&mut out.visitor_days, visitors);
    measured |= update(&mut out.pageviews, pageviews);
    if !measured {
        if !panels.iter().flatten().any(|panel| panel.is_array()) {
            return false;
        }
        (out.visitor_days, out.pageviews) = (0, 0);
    }

    if let Some(title) = val_str(data.get("title")) {
        out.title = title;
    }
    if mode == "dashboard" {
        out.start = val_str(data.get("start")).unwrap_or_default();
        out.end = val_str(data.get("end")).unwrap_or_default();
    } else if let Some(domain) = val_str(data.get("domain")) {
        out.domain = domain;
    }
    let [pages, sources, countries] = panels.map(|panel| normalize_breakdown(panel, 5));
    out.top_pages = pages;
    out.top_sources = sources;
    out.top_countries = countries;
    true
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
    // Only the manifest names a widget, so removing it there withdraws its address
    out.widget_url = cfg.widget_url.clone();
    if !cfg.dashboard_url.is_empty() {
        out.dashboard_url = cfg.dashboard_url.clone();
    }

    if cfg.share_token.is_empty() {
        if out.dashboard_url.is_empty() {
            out.dashboard_url = cfg.dashboard_base.clone();
        }
        out.status = if out.visitor_days > 0 || out.pageviews > 0 {
            CollectorStatus::Cached
        } else {
            CollectorStatus::Skipped
        };
        if out.fetched_at.is_empty() {
            out.fetched_at = now.into();
        }
        return out;
    }

    let api_url = antics_api_url(cfg);
    if api_url.is_none() {
        eprintln!("[warn] Antics is not queried: api_base or share_token is not usable in a URL");
    }
    if cfg.dashboard_url.is_empty() && api_url.is_some() {
        out.dashboard_url = if cfg.mode == "dashboard" {
            format!("{}/d/{}", cfg.api_base, cfg.share_token)
        } else {
            format!("{}/share/{}", cfg.dashboard_base, cfg.share_token)
        };
    }

    let fresh = api_url
        .and_then(|url| fetcher.get_json(&url, None))
        .is_some_and(|data| read_antics_reply(&cfg.mode, &data, &mut out));
    out.status = status_for(fresh, prev.map(|p| p.status));
    if fresh || out.fetched_at.is_empty() {
        out.fetched_at = now.into();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::ReadJson;
    use serde_json::json;
    use std::sync::Mutex;

    const BEFORE: &str = "2026-12-08T06:00:00Z";
    const NOW: &str = "2026-12-15T06:00:00Z";

    /// Answers a URL with the first route it contains and records what was asked for.
    struct Replies {
        routes: Vec<(&'static str, Value)>,
        asked: Mutex<Vec<String>>,
    }

    impl Replies {
        fn new(routes: &[(&'static str, Value)]) -> Self {
            Self {
                routes: routes.to_vec(),
                asked: Mutex::default(),
            }
        }
    }

    impl HttpFetcher for Replies {
        fn get_json(&self, url: &str, _auth_bearer: Option<&str>) -> Option<Value> {
            self.asked.lock().unwrap().push(url.to_string());
            self.routes
                .iter()
                .find(|(part, _)| url.contains(part))
                .map(|(_, reply)| reply.clone())
        }

        fn get_bytes(&self, _url: &str, _auth_bearer: Option<&str>) -> Option<Vec<u8>> {
            None
        }
    }

    /// A service that answers every request without the numbers it was asked for.
    fn busy() -> Replies {
        Replies::new(&[(
            "",
            json!({"data": [], "message": {}, "stats": {}, "overview": {}, "title": "Busy"}),
        )])
    }

    fn antics(share_token: &str) -> AnticsConfig {
        AnticsConfig {
            mode: "dashboard".into(),
            share_token: share_token.into(),
            api_base: "https://antics-api.turtletech.us".into(),
            dashboard_base: "https://antics.turtletech.us".into(),
            period: "30d".into(),
            embed: false,
            widget_url: String::new(),
            dashboard_url: String::new(),
            domain: String::new(),
        }
    }

    #[test]
    fn package_replies_without_counters_keep_the_measured_row() {
        type Collect = fn(&str, Option<&PackageMetrics>, &str, &dyn HttpFetcher) -> PackageMetrics;
        let measured = PackageMetrics {
            latest_version: "1.0.0".into(),
            downloads: 900,
            last_day: 2,
            last_week: 10,
            last_month: 40,
            status: CollectorStatus::Ok,
            fetched_at: BEFORE.into(),
            ..Default::default()
        };
        let failed = PackageMetrics {
            status: CollectorStatus::Error,
            ..Default::default()
        };
        let collectors: [Collect; 5] = [
            collect_crate,
            collect_pypi,
            collect_conda_forge,
            collect_npm,
            collect_cran,
        ];
        for collect in collectors {
            let kept = collect("widgets", Some(&measured), NOW, &busy());
            let expected = PackageMetrics {
                name: "widgets".into(),
                url: kept.url.clone(),
                status: CollectorStatus::Cached,
                ..measured.clone()
            };
            assert_eq!(kept, expected);
            for never_measured in [None, Some(&failed)] {
                let row = collect("widgets", never_measured, NOW, &busy());
                assert_eq!(row.status, CollectorStatus::Error, "{}", row.url);
            }
        }
    }

    /// Has the document as a stream only, as a body past the cap of a held one.
    struct Long(String);

    impl HttpFetcher for Long {
        fn get_json(&self, _url: &str, _auth: Option<&str>) -> Option<Value> {
            None
        }
        fn get_bytes(&self, _url: &str, _auth: Option<&str>) -> Option<Vec<u8>> {
            None
        }
        fn read_json(&self, _url: &str, _auth: Option<&str>, read: ReadJson<'_>) -> bool {
            read(&mut self.0.as_bytes()).is_ok()
        }
    }

    #[test]
    fn a_pypi_project_with_very_many_files_shows_its_version() {
        let project = json!({
            "info": {"version": "4.13.0"},
            "last_serial": 7,
            "releases": {"4.12.0": [{"size": 1}], "4.13.0": []},
        });
        let row = collect_pypi("ddtrace", None, NOW, &Long(project.to_string()));
        assert_eq!((row.latest_version.as_str(), row.releases), ("4.13.0", 2));
    }

    #[test]
    fn a_conda_package_is_counted_while_its_file_list_arrives() {
        let collect = |text: String| collect_conda_forge("gdal", None, NOW, &Long(text));
        let package = json!({
            "releases": [{"version": "3.13.4"}],
            "latest_version": "3.13.4",
            "versions": ["3.13.3", "3.13.4"],
            "ndownloads": 1,
            "files": [
                {"ndownloads": 40, "attrs": {"subdir": "linux-64"}},
                {"ndownloads": 2, "attrs": {"subdir": "osx-64"}},
                {"attrs": null},
                null,
            ],
        });
        let row = collect(package.to_string());
        assert_eq!(row.status, CollectorStatus::Ok);
        assert_eq!((row.downloads, row.versions), (42, 2));
        assert_eq!(row.platforms, ["linux-64", "osx-64"]);
        assert_eq!(row.latest_version, "3.13.4");

        // A list that breaks off is no measurement.
        let text = package.to_string();
        let cut = collect(text[..text.len() - 9].to_string());
        assert_eq!((cut.status, cut.downloads), (CollectorStatus::Error, 0));
        let without_files = collect(json!({"files": null, "ndownloads": 7}).to_string());
        assert_eq!(without_files.downloads, 7);
    }

    #[test]
    fn a_partial_github_reply_updates_only_what_it_carries() {
        let measured = GitHubMetrics {
            stars: 40,
            forks: 7,
            watchers: 3,
            open_issues: 5,
            release_downloads: 120,
            contributors: 4,
            status: CollectorStatus::Ok,
            fetched_at: BEFORE.into(),
            ..Default::default()
        };
        let partial = Replies::new(&[
            ("/releases", json!({"message": "unavailable"})),
            ("/contributors", json!({"message": "unavailable"})),
            ("/repos/acme/widgets", json!({"stargazers_count": 41})),
        ]);
        let out = collect_github("acme/widgets", Some(&measured), NOW, &partial);
        let expected = GitHubMetrics {
            repo: "acme/widgets".into(),
            url: "https://github.com/acme/widgets".into(),
            stars: 41,
            latest_tag: "n/a".into(),
            // The other numbers are those of the earlier run, and the row says so
            status: CollectorStatus::Cached,
            ..measured
        };
        assert_eq!(out, expected);
    }

    #[test]
    fn releases_past_the_first_page_count() {
        let releases = |tag: &str, count: usize| {
            json!(vec![
                json!({"tag_name": tag, "assets": [{"download_count": 3}]});
                count
            ])
        };
        let collect = |prev: Option<&GitHubMetrics>, second: Value| {
            let replies = Replies::new(&[
                ("/releases?per_page=100&page=1", releases("v2.0.0", 100)),
                ("/releases?per_page=100&page=2", second),
            ]);
            collect_github("acme/widgets", prev, NOW, &replies)
        };
        let numbers = |row: &GitHubMetrics| (row.release_count, row.release_downloads);

        let all = collect(None, releases("v1.0.0", 40));
        assert_eq!(numbers(&all), (140, 420));
        assert_eq!(all.latest_tag, "v2.0.0");

        let cut_short = collect(Some(&all), json!({"message": "unavailable"}));
        assert_eq!(numbers(&cut_short), (140, 420));
        let fewer = collect(Some(&all), json!([]));
        assert_eq!(numbers(&fewer), (100, 300));
    }

    #[test]
    fn a_very_long_release_list_never_lowers_the_numbers() {
        let page = json!(vec![json!({"assets": [{"download_count": 1}]}); 100]);
        let replies = Replies::new(&[("/releases", page)]);
        let published = GitHubMetrics {
            release_count: 1000,
            release_downloads: 5000,
            ..Default::default()
        };
        let out = collect_github("acme/widgets", Some(&published), NOW, &replies);
        assert_eq!((out.release_count, out.release_downloads), (1000, 5000));
        assert_eq!(replies.asked.lock().unwrap().len(), 12);
    }

    #[test]
    fn github_is_only_asked_about_owner_name_repositories() {
        let replies = Replies::new(&[]);
        for repo in [
            "widgets",
            "/widgets",
            "../user/emails",
            "acme/..",
            "acme/../../user",
            "acme/widgets/issues",
            "acme/widgets?per_page=1",
            "acme/widgets#",
            "acme%2Fwidgets/issues",
            "acme/wid gets",
            "https://github.com/acme/widgets",
        ] {
            let out = collect_github(repo, None, NOW, &replies);
            assert_eq!(out.status, CollectorStatus::Error, "{repo}");
            let swhid = collect_swhid(repo, "swh:1:snp:kept", &replies);
            assert_eq!(swhid, "swh:1:snp:kept", "{repo}");
        }
        assert_eq!(replies.asked.lock().unwrap().len(), 0);

        collect_github("acme-inc/widgets.rs", None, NOW, &replies);
        let asked = replies.asked.lock().unwrap();
        assert_eq!(asked.len(), 3);
        for url in asked.iter() {
            assert!(url.starts_with("https://api.github.com/repos/acme-inc/widgets.rs"));
        }
    }

    #[test]
    fn scholarly_status_follows_its_rows() {
        let dois = [DoiSpec {
            doi: "10.1000/widgets".into(),
            label: "Widgets".into(),
            kind: "paper".into(),
            own: true,
        }];
        let zenodo = [ZenodoSpec {
            record_id: "42".into(),
            label: "Archive".into(),
            note: String::new(),
        }];
        let collect = |prev: Option<&ScholarlyMetrics>, now: &str, replies: Replies| {
            collect_scholarly(&dois, &zenodo, prev, now, &replies)
        };

        let first = collect(Some(&ScholarlyMetrics::default()), BEFORE, busy());
        assert_eq!(first.status, CollectorStatus::Error);

        let answered = Replies::new(&[
            (
                "crossref",
                json!({"message": {"is-referenced-by-count": 12}}),
            ),
            (
                "zenodo.org",
                json!({"stats": {"unique_downloads": 30, "unique_views": 50}}),
            ),
        ]);
        let measured = collect(Some(&first), BEFORE, answered);
        assert_eq!(measured.status, CollectorStatus::Ok);

        let kept = collect(Some(&measured), NOW, busy());
        assert_eq!(kept.status, CollectorStatus::Cached);
        assert_eq!(kept.works[0].status, CollectorStatus::Cached);
        assert_eq!(kept.zenodo[0].status, CollectorStatus::Cached);
        assert_eq!(kept.fetched_at, BEFORE);
        assert_eq!(
            (
                kept.total_citations,
                kept.zenodo_downloads,
                kept.zenodo_views
            ),
            (12, 30, 50)
        );
    }

    #[test]
    fn a_doi_with_reserved_characters_stays_in_the_path() {
        let dois = [DoiSpec {
            doi: "10.1002/(SICI)1097-461X(1999)75:4<815::AID-QUA43>3.0.CO;2-#".into(),
            label: "Widgets".into(),
            kind: "paper".into(),
            own: true,
        }];
        let replies = Replies::new(&[]);
        collect_scholarly(&dois, &[], None, NOW, &replies);
        let asked = replies.asked.lock().unwrap();
        assert_eq!(asked.len(), 3);
        let path =
            "/10.1002/%28SICI%291097-461X%281999%2975%3A4%3C815%3A%3AAID-QUA43%3E3.0.CO%3B2-%23";
        for url in asked.iter() {
            assert_eq!(validate_remote_url(url), Ok(()));
            assert!(url.ends_with(path), "{url}");
        }
    }

    #[test]
    fn antics_requests_stay_on_the_configured_route() {
        let replies = Replies::new(&[]);
        let with_base = |api_base: &str| AnticsConfig {
            api_base: api_base.into(),
            ..antics("tok-1")
        };
        for cfg in [
            antics(".."),
            antics("../../admin"),
            antics("tok-1?period=1"),
            antics("tok-1#"),
            with_base("http://169.254.169.254/latest/meta-data/"),
            with_base("https://antics-api.turtletech.us/?next="),
            with_base("https://antics-api.turtletech.us/x#"),
            with_base("https://user@antics-api.turtletech.us"),
        ] {
            let out = collect_antics(&cfg, None, NOW, &replies);
            assert_eq!(out.status, CollectorStatus::Error, "{cfg:?}");
            assert_eq!(out.dashboard_url, "", "{cfg:?}");
        }
        assert_eq!(replies.asked.lock().unwrap().len(), 0);

        let share = AnticsConfig {
            mode: "share".into(),
            period: "30d&admin=1".into(),
            ..antics("tok-1")
        };
        collect_antics(&antics("tok-1"), None, NOW, &replies);
        collect_antics(&share, None, NOW, &replies);
        assert_eq!(
            *replies.asked.lock().unwrap(),
            [
                "https://antics-api.turtletech.us/api/d/tok-1?period=30d",
                "https://antics-api.turtletech.us/share/tok-1/overview?period=30d%26admin%3D1",
            ]
        );
    }

    #[test]
    fn a_dashboard_reply_without_any_part_keeps_the_published_numbers() {
        let answered = Replies::new(&[(
            "/api/d/tok-1",
            json!({
                "title": "Widgets",
                "start": "2026-11-08",
                "end": "2026-12-08",
                "traffic": {"visitors": 310, "pageviews": 890},
                "pages": [{"label": "/", "visitors": 88, "pageviews": 210}]
            }),
        )]);
        let measured = collect_antics(&antics("tok-1"), None, BEFORE, &answered);
        assert_eq!(measured.status, CollectorStatus::Ok);
        assert_eq!((measured.visitor_days, measured.pageviews), (310, 890));

        let cached = AnticsMetrics {
            status: CollectorStatus::Cached,
            ..measured.clone()
        };
        let locked = collect_antics(&antics("tok-1"), Some(&measured), NOW, &busy());
        assert_eq!(locked, cached);
        let unpolled = collect_antics(&antics(""), Some(&measured), NOW, &busy());
        assert_eq!(unpolled, cached);

        let refused = collect_antics(&antics("tok-1"), None, NOW, &busy());
        assert_eq!(refused.status, CollectorStatus::Error);
        let unconfigured = collect_antics(&antics(""), None, NOW, &busy());
        assert_eq!(unconfigured.status, CollectorStatus::Skipped);
    }

    #[test]
    fn a_dashboard_shared_without_its_traffic_shows_the_other_panels() {
        let shared = Replies::new(&[(
            "/api/d/tok-1",
            json!({
                "title": "Widgets",
                "start": "2026-11-15",
                "end": "2026-12-15",
                "pages": [{"label": "/new", "visitors": 5, "pageviews": 9}]
            }),
        )]);
        let row = |label: &str| AnticsBreakdownRow {
            label: label.into(),
            visitors: 5,
            pageviews: 9,
        };
        let published = AnticsMetrics {
            visitor_days: 310,
            pageviews: 890,
            top_pages: vec![row("/old")],
            top_sources: vec![row("github.com")],
            status: CollectorStatus::Ok,
            fetched_at: BEFORE.into(),
            ..Default::default()
        };
        for prev in [None, Some(&published)] {
            let out = collect_antics(&antics("tok-1"), prev, NOW, &shared);
            assert_eq!(out.status, CollectorStatus::Ok);
            assert_eq!(out.fetched_at, NOW);
            assert_eq!(out.top_pages, [row("/new")]);
            assert!(out.top_sources.is_empty());
            assert_eq!((out.visitor_days, out.pageviews), (0, 0));
        }
    }

    #[test]
    fn addresses_follow_the_manifest_not_the_last_snapshot() {
        let published = AnticsMetrics {
            widget_url: "https://antics.turtletech.us/d/old/widget?sig=1".into(),
            dashboard_url: "https://antics.turtletech.us/share/old".into(),
            pageviews: 890,
            ..Default::default()
        };
        for token in ["", "tok-1"] {
            let cfg = AnticsConfig {
                dashboard_url: "https://antics.turtletech.us/share/new".into(),
                ..antics(token)
            };
            let out = collect_antics(&cfg, Some(&published), NOW, &busy());
            assert_eq!(out.widget_url, "");
            assert_eq!(out.dashboard_url, cfg.dashboard_url);
        }
    }
}
