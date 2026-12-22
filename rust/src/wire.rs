//! Cap'n Proto wire encoding and decoding for Meerkat snapshots, rollups,
//! and citation manifests.
//!
//! Emits standard Cap'n Proto stream-framed packed (`stats.capnp.bin`) and
//! unpacked binary frames interoperable with:
//! - `@haozeke/capnp` / `@haozeke/capnp/packed` (TypeScript / browser)
//! - `capnp decode --packed schemas/meerkat.capnp StatsSnapshot` (Cap'n Proto C++ CLI)

use anyhow::{Context, Result, bail};
use capnp::message::{Builder, ReaderOptions};
use std::collections::BTreeMap;
use std::io::Cursor;

/// Hard upper bound (32 MiB) on untrusted Cap'n Proto payloads decoded by Meerkat.
pub const MAX_WIRE_BYTES: usize = 32 * 1024 * 1024;

/// Hardened Cap'n Proto reader limits against pointer-amplification ("billion
/// laughs") and deeply nested pointer chain DoS on untrusted remote feeds.
pub fn hardened_reader_options() -> ReaderOptions {
    let mut opts = ReaderOptions::new();
    opts.traversal_limit_in_words(Some(8 * 1024 * 1024));
    opts.nesting_limit(64);
    opts
}

fn check_wire_bounds(bytes: &[u8], kind: &str) -> Result<()> {
    if bytes.is_empty() {
        bail!("{kind} payload is empty");
    }
    if bytes.len() > MAX_WIRE_BYTES {
        bail!(
            "{kind} payload ({} bytes) exceeds MAX_WIRE_BYTES ({MAX_WIRE_BYTES})",
            bytes.len()
        );
    }
    Ok(())
}

use crate::meerkat_capnp;
use crate::model::{
    AnticsBreakdownRow, AnticsMetrics, CitationEntry, CitationField, CitationManifest,
    CodebaseMetrics, CollectorStatus, ContributionsSnapshot, ContributionsTotals,
    ContributorProfile, EcosystemNote, FairCheckItem, FairnessReport, GitHealthMetrics,
    GitHubMetrics, HistoryPoint, LanguageStat, PackageMetrics, PortfolioRollup, ProjectMeta,
    RollupMeta, RollupProject, RollupTotals, ScholarlyMetrics, ScholarlyWork, SnapshotTotals,
    StatsSnapshot, SustainabilityMetrics, UpstreamContribution, UpstreamPackageReach, ZenodoRecord,
};

fn status_to_wire(s: CollectorStatus) -> meerkat_capnp::CollectorStatus {
    match s {
        CollectorStatus::Ok => meerkat_capnp::CollectorStatus::Ok,
        CollectorStatus::Cached => meerkat_capnp::CollectorStatus::Cached,
        CollectorStatus::Error => meerkat_capnp::CollectorStatus::Error,
        CollectorStatus::Skipped => meerkat_capnp::CollectorStatus::Skipped,
    }
}

fn status_from_wire(
    r: std::result::Result<meerkat_capnp::CollectorStatus, capnp::NotInSchema>,
) -> CollectorStatus {
    match r {
        Ok(meerkat_capnp::CollectorStatus::Ok) => CollectorStatus::Ok,
        Ok(meerkat_capnp::CollectorStatus::Cached) => CollectorStatus::Cached,
        Ok(meerkat_capnp::CollectorStatus::Error) => CollectorStatus::Error,
        Ok(meerkat_capnp::CollectorStatus::Skipped) => CollectorStatus::Skipped,
        Err(_) => CollectorStatus::Error,
    }
}

fn text_or_empty(r: capnp::Result<capnp::text::Reader<'_>>) -> Result<String> {
    Ok(r?.to_str()?.to_string())
}

fn write_package_list(
    mut list: capnp::struct_list::Builder<'_, meerkat_capnp::package_metrics::Owned>,
    map: &BTreeMap<String, PackageMetrics>,
) {
    for (idx, pkg) in map.values().enumerate() {
        let mut b = list.reborrow().get(idx as u32);
        b.set_name(&pkg.name);
        b.set_url(&pkg.url);
        b.set_latest_version(&pkg.latest_version);
        b.set_downloads(pkg.downloads);
        b.set_recent_downloads(pkg.recent_downloads);
        b.set_last_day(pkg.last_day);
        b.set_last_week(pkg.last_week);
        b.set_last_month(pkg.last_month);
        b.set_versions(pkg.versions);
        b.set_releases(pkg.releases);
        b.set_status(status_to_wire(pkg.status));
        b.set_fetched_at(&pkg.fetched_at);
        b.set_dependent_packages(pkg.dependent_packages);
        b.set_dependent_repos(pkg.dependent_repos);
        b.set_direct_dependents(pkg.direct_dependents);
        let mut plats = b.init_platforms(pkg.platforms.len() as u32);
        for (pidx, p) in pkg.platforms.iter().enumerate() {
            plats.set(pidx as u32, p);
        }
    }
}

fn read_package_list(
    list: capnp::struct_list::Reader<'_, meerkat_capnp::package_metrics::Owned>,
) -> Result<BTreeMap<String, PackageMetrics>> {
    let mut out = BTreeMap::new();
    for item in list.iter() {
        let name = text_or_empty(item.get_name())?;
        let mut platforms = Vec::new();
        for p in item.get_platforms()?.iter() {
            platforms.push(p?.to_str()?.to_string());
        }
        let pm = PackageMetrics {
            name: name.clone(),
            url: text_or_empty(item.get_url())?,
            latest_version: text_or_empty(item.get_latest_version())?,
            downloads: item.get_downloads(),
            recent_downloads: item.get_recent_downloads(),
            last_day: item.get_last_day(),
            last_week: item.get_last_week(),
            last_month: item.get_last_month(),
            versions: item.get_versions(),
            releases: item.get_releases(),
            platforms,
            status: status_from_wire(item.get_status()),
            fetched_at: text_or_empty(item.get_fetched_at())?,
            dependent_packages: item.get_dependent_packages(),
            dependent_repos: item.get_dependent_repos(),
            direct_dependents: item.get_direct_dependents(),
        };
        out.insert(name, pm);
    }
    Ok(out)
}

fn write_breakdown_list(
    mut list: capnp::struct_list::Builder<'_, meerkat_capnp::antics_breakdown_row::Owned>,
    rows: &[AnticsBreakdownRow],
) {
    for (idx, row) in rows.iter().enumerate() {
        let mut b = list.reborrow().get(idx as u32);
        b.set_label(&row.label);
        b.set_visitors(row.visitors);
        b.set_pageviews(row.pageviews);
    }
}

fn read_breakdown_list(
    list: capnp::struct_list::Reader<'_, meerkat_capnp::antics_breakdown_row::Owned>,
) -> Result<Vec<AnticsBreakdownRow>> {
    let mut out = Vec::with_capacity(list.len() as usize);
    for item in list.iter() {
        out.push(AnticsBreakdownRow {
            label: text_or_empty(item.get_label())?,
            visitors: item.get_visitors(),
            pageviews: item.get_pageviews(),
        });
    }
    Ok(out)
}

fn build_snapshot_message(snap: &StatsSnapshot) -> Builder<capnp::message::HeapAllocator> {
    let mut message = Builder::new_default();
    {
        let mut root = message.init_root::<meerkat_capnp::stats_snapshot::Builder>();
        root.set_schema_version(snap.schema_version);
        root.set_updated_utc(&snap.updated_utc);

        {
            let mut p = root.reborrow().init_project();
            p.set_name(&snap.project.name);
            p.set_slug(&snap.project.slug);
            p.set_docs_url(&snap.project.docs_url);
            p.set_repo(&snap.project.repo);
        }

        write_package_list(
            root.reborrow().init_crates(snap.crates.len() as u32),
            &snap.crates,
        );
        write_package_list(
            root.reborrow().init_pypi(snap.pypi.len() as u32),
            &snap.pypi,
        );
        write_package_list(
            root.reborrow()
                .init_conda_forge(snap.conda_forge.len() as u32),
            &snap.conda_forge,
        );
        write_package_list(root.reborrow().init_npm(snap.npm.len() as u32), &snap.npm);
        write_package_list(
            root.reborrow().init_cran(snap.cran.len() as u32),
            &snap.cran,
        );

        {
            let mut gh = root.reborrow().init_github();
            if let Some(ref g) = snap.github {
                gh.set_present(true);
                gh.set_repo(&g.repo);
                gh.set_url(&g.url);
                gh.set_stars(g.stars);
                gh.set_forks(g.forks);
                gh.set_watchers(g.watchers);
                gh.set_open_issues(g.open_issues);
                gh.set_release_count(g.release_count);
                gh.set_release_downloads(g.release_downloads);
                gh.set_contributors(g.contributors);
                gh.set_latest_tag(&g.latest_tag);
                gh.set_status(status_to_wire(g.status));
                gh.set_fetched_at(&g.fetched_at);
            } else {
                gh.set_present(false);
            }
        }

        {
            let mut sch = root.reborrow().init_scholarly();
            sch.set_total_citations(snap.scholarly.total_citations);
            sch.set_zenodo_downloads(snap.scholarly.zenodo_downloads);
            sch.set_zenodo_views(snap.scholarly.zenodo_views);
            sch.set_status(status_to_wire(snap.scholarly.status));
            sch.set_fetched_at(&snap.scholarly.fetched_at);

            {
                let mut works = sch.reborrow().init_works(snap.scholarly.works.len() as u32);
                for (i, w) in snap.scholarly.works.iter().enumerate() {
                    let mut b = works.reborrow().get(i as u32);
                    b.set_doi(&w.doi);
                    b.set_label(&w.label);
                    b.set_kind(&w.kind);
                    b.set_own(w.own);
                    b.set_crossref_citations(w.crossref_citations);
                    b.set_openalex_citations(w.openalex_citations);
                    b.set_datacite_citations(w.datacite_citations);
                    b.set_citations(w.citations);
                    b.set_status(status_to_wire(w.status));
                    b.set_fetched_at(&w.fetched_at);
                }
            }
            {
                let mut zens = sch
                    .reborrow()
                    .init_zenodo(snap.scholarly.zenodo.len() as u32);
                for (i, z) in snap.scholarly.zenodo.iter().enumerate() {
                    let mut b = zens.reborrow().get(i as u32);
                    b.set_record_id(&z.record_id);
                    b.set_doi(&z.doi);
                    b.set_label(&z.label);
                    b.set_note(&z.note);
                    b.set_unique_downloads(z.unique_downloads);
                    b.set_unique_views(z.unique_views);
                    b.set_status(status_to_wire(z.status));
                    b.set_fetched_at(&z.fetched_at);
                }
            }
            {
                let mut fields = sch
                    .reborrow()
                    .init_citing_fields(snap.scholarly.citing_fields.len() as u32);
                for (i, f) in snap.scholarly.citing_fields.iter().enumerate() {
                    let mut b = fields.reborrow().get(i as u32);
                    b.set_field(&f.field);
                    b.set_count(f.count);
                }
            }
        }

        {
            let mut ant = root.reborrow().init_antics();
            if let Some(ref a) = snap.antics {
                ant.set_present(true);
                ant.set_mode(&a.mode);
                ant.set_period(&a.period);
                ant.set_embed(a.embed);
                ant.set_domain(&a.domain);
                ant.set_title(&a.title);
                ant.set_dashboard_url(&a.dashboard_url);
                ant.set_widget_url(&a.widget_url);
                ant.set_start(&a.start);
                ant.set_end(&a.end);
                ant.set_visitor_days(a.visitor_days);
                ant.set_pageviews(a.pageviews);
                ant.set_status(status_to_wire(a.status));
                ant.set_fetched_at(&a.fetched_at);
                write_breakdown_list(
                    ant.reborrow().init_top_pages(a.top_pages.len() as u32),
                    &a.top_pages,
                );
                write_breakdown_list(
                    ant.reborrow().init_top_sources(a.top_sources.len() as u32),
                    &a.top_sources,
                );
                write_breakdown_list(
                    ant.reborrow()
                        .init_top_countries(a.top_countries.len() as u32),
                    &a.top_countries,
                );
            } else {
                ant.set_present(false);
            }
        }

        {
            let mut ecos = root
                .reborrow()
                .init_ecosystems(snap.ecosystems.len() as u32);
            for (i, e) in snap.ecosystems.iter().enumerate() {
                let mut b = ecos.reborrow().get(i as u32);
                b.set_channel(&e.channel);
                b.set_artifact(&e.artifact);
                b.set_latest(&e.latest);
                b.set_downloads_label(&e.downloads_label);
                b.set_notes(&e.notes);
                b.set_url(&e.url);
            }
        }

        {
            let mut tot = root.reborrow().init_totals();
            tot.set_all_downloads(snap.totals.all_downloads);
            tot.set_crates_downloads(snap.totals.crates_downloads);
            tot.set_pypi_downloads(snap.totals.pypi_downloads);
            tot.set_conda_forge_downloads(snap.totals.conda_forge_downloads);
            tot.set_npm_downloads(snap.totals.npm_downloads);
            tot.set_cran_downloads(snap.totals.cran_downloads);
            tot.set_github_release_downloads(snap.totals.github_release_downloads);
            tot.set_zenodo_downloads(snap.totals.zenodo_downloads);
            tot.set_citations(snap.totals.citations);
            tot.set_dependent_packages(snap.totals.dependent_packages);
            tot.set_dependent_repos(snap.totals.dependent_repos);
        }

        {
            let mut hist = root.reborrow().init_history(snap.history.len() as u32);
            for (i, h) in snap.history.iter().enumerate() {
                let mut b = hist.reborrow().get(i as u32);
                b.set_date(&h.date);
                b.set_all_downloads(h.all_downloads);
                b.set_crates_downloads(h.crates_downloads);
                b.set_pypi_downloads(h.pypi_downloads);
                b.set_conda_forge_downloads(h.conda_forge_downloads);
                b.set_github_releases(h.github_releases);
                b.set_github_stars(h.github_stars);
                b.set_citations(h.citations);
                b.set_antics_visitor_days(h.antics_visitor_days);
                b.set_antics_pageviews(h.antics_pageviews);
            }
        }

        {
            let mut cb = root.reborrow().init_codebase();
            if let Some(ref c) = snap.codebase {
                cb.set_present(true);
                cb.set_total_files(c.total_files);
                cb.set_total_code(c.total_code);
                cb.set_total_comments(c.total_comments);
                cb.set_total_blanks(c.total_blanks);
                cb.set_total_lines(c.total_lines);
                cb.set_scanned_at(&c.scanned_at);
                let mut langs = cb.init_languages(c.languages.len() as u32);
                for (i, l) in c.languages.iter().enumerate() {
                    let mut b = langs.reborrow().get(i as u32);
                    b.set_name(&l.name);
                    b.set_files(l.files);
                    b.set_code(l.code);
                    b.set_comments(l.comments);
                    b.set_blanks(l.blanks);
                    b.set_lines(l.lines);
                    b.set_inaccurate(l.inaccurate);
                }
            } else {
                cb.set_present(false);
            }
        }

        {
            let mut g = root.reborrow().init_git_health();
            if let Some(ref gh) = snap.git_health {
                g.set_present(true);
                g.set_total_commits(gh.total_commits);
                g.set_commits90d(gh.commits_90d);
                g.set_commits365d(gh.commits_365d);
                g.set_author_count(gh.author_count);
                g.set_first_commit_utc(&gh.first_commit_utc);
                g.set_last_commit_utc(&gh.last_commit_utc);
                g.set_latest_tag(&gh.latest_tag);
                g.set_tag_count(gh.tag_count);
                g.set_license(&gh.license);
                g.set_workflow_count(gh.workflow_count);
                g.set_has_ci(gh.has_ci);
                g.set_swhid(&gh.swhid);
            } else {
                g.set_present(false);
            }
        }

        {
            let mut sus = root.reborrow().init_sustainability();
            if let Some(ref s) = snap.sustainability {
                sus.set_present(true);
                sus.set_bus_factor(s.bus_factor);
                sus.set_new_contributors90d(s.new_contributors_90d);
                sus.set_new_contributors365d(s.new_contributors_365d);
                sus.set_openssf_score(s.openssf_score);
                sus.set_openssf_date(&s.openssf_date);
                sus.set_libyears(s.libyears);
                sus.set_outdated_deps(s.outdated_deps);
                sus.set_total_deps(s.total_deps);
                sus.set_status(status_to_wire(s.status));
                sus.set_fetched_at(&s.fetched_at);
            } else {
                sus.set_present(false);
            }
        }

        {
            let mut fair = root.reborrow().init_fairness();
            if let Some(ref f) = snap.fairness {
                fair.set_present(true);
                fair.set_passed_count(f.passed_count);
                fair.set_total_count(f.total_count);
                fair.set_checked_at(&f.checked_at);
                let mut checks = fair.init_checks(f.checks.len() as u32);
                for (i, c) in f.checks.iter().enumerate() {
                    let mut b = checks.reborrow().get(i as u32);
                    b.set_id(&c.id);
                    b.set_label(&c.label);
                    b.set_passed(c.passed);
                    b.set_detail(&c.detail);
                }
            } else {
                fair.set_present(false);
            }
        }
    }
    message
}

fn read_snapshot_reader(root: meerkat_capnp::stats_snapshot::Reader<'_>) -> Result<StatsSnapshot> {
    let p = root.get_project()?;
    let project = ProjectMeta {
        name: text_or_empty(p.get_name())?,
        slug: text_or_empty(p.get_slug())?,
        docs_url: text_or_empty(p.get_docs_url())?,
        repo: text_or_empty(p.get_repo())?,
    };

    let gh_r = root.get_github()?;
    let github = if gh_r.get_present() {
        Some(GitHubMetrics {
            repo: text_or_empty(gh_r.get_repo())?,
            url: text_or_empty(gh_r.get_url())?,
            stars: gh_r.get_stars(),
            forks: gh_r.get_forks(),
            watchers: gh_r.get_watchers(),
            open_issues: gh_r.get_open_issues(),
            release_count: gh_r.get_release_count(),
            release_downloads: gh_r.get_release_downloads(),
            contributors: gh_r.get_contributors(),
            latest_tag: text_or_empty(gh_r.get_latest_tag())?,
            status: status_from_wire(gh_r.get_status()),
            fetched_at: text_or_empty(gh_r.get_fetched_at())?,
        })
    } else {
        None
    };

    let sch_r = root.get_scholarly()?;
    let mut works = Vec::new();
    for w in sch_r.get_works()?.iter() {
        works.push(ScholarlyWork {
            doi: text_or_empty(w.get_doi())?,
            label: text_or_empty(w.get_label())?,
            kind: text_or_empty(w.get_kind())?,
            own: w.get_own(),
            crossref_citations: w.get_crossref_citations(),
            openalex_citations: w.get_openalex_citations(),
            datacite_citations: w.get_datacite_citations(),
            citations: w.get_citations(),
            status: status_from_wire(w.get_status()),
            fetched_at: text_or_empty(w.get_fetched_at())?,
        });
    }
    let mut zenodo = Vec::new();
    for z in sch_r.get_zenodo()?.iter() {
        zenodo.push(ZenodoRecord {
            record_id: text_or_empty(z.get_record_id())?,
            doi: text_or_empty(z.get_doi())?,
            label: text_or_empty(z.get_label())?,
            note: text_or_empty(z.get_note())?,
            unique_downloads: z.get_unique_downloads(),
            unique_views: z.get_unique_views(),
            status: status_from_wire(z.get_status()),
            fetched_at: text_or_empty(z.get_fetched_at())?,
        });
    }
    let mut citing_fields = Vec::new();
    for f in sch_r.get_citing_fields()?.iter() {
        citing_fields.push(CitationField {
            field: text_or_empty(f.get_field())?,
            count: f.get_count(),
        });
    }
    let scholarly = ScholarlyMetrics {
        works,
        zenodo,
        total_citations: sch_r.get_total_citations(),
        zenodo_downloads: sch_r.get_zenodo_downloads(),
        zenodo_views: sch_r.get_zenodo_views(),
        status: status_from_wire(sch_r.get_status()),
        fetched_at: text_or_empty(sch_r.get_fetched_at())?,
        citing_fields,
    };

    let ant_r = root.get_antics()?;
    let antics = if ant_r.get_present() {
        Some(AnticsMetrics {
            mode: text_or_empty(ant_r.get_mode())?,
            period: text_or_empty(ant_r.get_period())?,
            embed: ant_r.get_embed(),
            domain: text_or_empty(ant_r.get_domain())?,
            title: text_or_empty(ant_r.get_title())?,
            dashboard_url: text_or_empty(ant_r.get_dashboard_url())?,
            widget_url: text_or_empty(ant_r.get_widget_url())?,
            start: text_or_empty(ant_r.get_start())?,
            end: text_or_empty(ant_r.get_end())?,
            visitor_days: ant_r.get_visitor_days(),
            pageviews: ant_r.get_pageviews(),
            top_pages: read_breakdown_list(ant_r.get_top_pages()?)?,
            top_sources: read_breakdown_list(ant_r.get_top_sources()?)?,
            top_countries: read_breakdown_list(ant_r.get_top_countries()?)?,
            status: status_from_wire(ant_r.get_status()),
            fetched_at: text_or_empty(ant_r.get_fetched_at())?,
        })
    } else {
        None
    };

    let mut ecosystems = Vec::new();
    for e in root.get_ecosystems()?.iter() {
        ecosystems.push(EcosystemNote {
            channel: text_or_empty(e.get_channel())?,
            artifact: text_or_empty(e.get_artifact())?,
            latest: text_or_empty(e.get_latest())?,
            downloads_label: text_or_empty(e.get_downloads_label())?,
            notes: text_or_empty(e.get_notes())?,
            url: text_or_empty(e.get_url())?,
        });
    }

    let tot_r = root.get_totals()?;
    let totals = SnapshotTotals {
        all_downloads: tot_r.get_all_downloads(),
        crates_downloads: tot_r.get_crates_downloads(),
        pypi_downloads: tot_r.get_pypi_downloads(),
        conda_forge_downloads: tot_r.get_conda_forge_downloads(),
        npm_downloads: tot_r.get_npm_downloads(),
        cran_downloads: tot_r.get_cran_downloads(),
        github_release_downloads: tot_r.get_github_release_downloads(),
        zenodo_downloads: tot_r.get_zenodo_downloads(),
        citations: tot_r.get_citations(),
        dependent_packages: tot_r.get_dependent_packages(),
        dependent_repos: tot_r.get_dependent_repos(),
    };

    let mut history = Vec::new();
    for h in root.get_history()?.iter() {
        history.push(HistoryPoint {
            date: text_or_empty(h.get_date())?,
            all_downloads: h.get_all_downloads(),
            crates_downloads: h.get_crates_downloads(),
            pypi_downloads: h.get_pypi_downloads(),
            conda_forge_downloads: h.get_conda_forge_downloads(),
            github_releases: h.get_github_releases(),
            github_stars: h.get_github_stars(),
            citations: h.get_citations(),
            antics_visitor_days: h.get_antics_visitor_days(),
            antics_pageviews: h.get_antics_pageviews(),
        });
    }

    let cb_r = root.get_codebase()?;
    let codebase = if cb_r.get_present() {
        let mut languages = Vec::new();
        for l in cb_r.get_languages()?.iter() {
            languages.push(LanguageStat {
                name: text_or_empty(l.get_name())?,
                files: l.get_files(),
                code: l.get_code(),
                comments: l.get_comments(),
                blanks: l.get_blanks(),
                lines: l.get_lines(),
                inaccurate: l.get_inaccurate(),
            });
        }
        Some(CodebaseMetrics {
            total_files: cb_r.get_total_files(),
            total_code: cb_r.get_total_code(),
            total_comments: cb_r.get_total_comments(),
            total_blanks: cb_r.get_total_blanks(),
            total_lines: cb_r.get_total_lines(),
            languages,
            scanned_at: text_or_empty(cb_r.get_scanned_at())?,
        })
    } else {
        None
    };

    let g_r = root.get_git_health()?;
    let git_health = if g_r.get_present() {
        Some(GitHealthMetrics {
            total_commits: g_r.get_total_commits(),
            commits_90d: g_r.get_commits90d(),
            commits_365d: g_r.get_commits365d(),
            author_count: g_r.get_author_count(),
            first_commit_utc: text_or_empty(g_r.get_first_commit_utc())?,
            last_commit_utc: text_or_empty(g_r.get_last_commit_utc())?,
            latest_tag: text_or_empty(g_r.get_latest_tag())?,
            tag_count: g_r.get_tag_count(),
            license: text_or_empty(g_r.get_license())?,
            workflow_count: g_r.get_workflow_count(),
            has_ci: g_r.get_has_ci(),
            swhid: text_or_empty(g_r.get_swhid())?,
        })
    } else {
        None
    };

    let s_r = root.get_sustainability()?;
    let sustainability = if s_r.get_present() {
        Some(SustainabilityMetrics {
            bus_factor: s_r.get_bus_factor(),
            new_contributors_90d: s_r.get_new_contributors90d(),
            new_contributors_365d: s_r.get_new_contributors365d(),
            openssf_score: s_r.get_openssf_score(),
            openssf_date: text_or_empty(s_r.get_openssf_date())?,
            libyears: s_r.get_libyears(),
            outdated_deps: s_r.get_outdated_deps(),
            total_deps: s_r.get_total_deps(),
            status: status_from_wire(s_r.get_status()),
            fetched_at: text_or_empty(s_r.get_fetched_at())?,
        })
    } else {
        None
    };

    let f_r = root.get_fairness()?;
    let fairness = if f_r.get_present() {
        let mut checks = Vec::new();
        for c in f_r.get_checks()?.iter() {
            checks.push(FairCheckItem {
                id: text_or_empty(c.get_id())?,
                label: text_or_empty(c.get_label())?,
                passed: c.get_passed(),
                detail: text_or_empty(c.get_detail())?,
            });
        }
        Some(FairnessReport {
            passed_count: f_r.get_passed_count(),
            total_count: f_r.get_total_count(),
            checks,
            checked_at: text_or_empty(f_r.get_checked_at())?,
        })
    } else {
        None
    };

    Ok(StatsSnapshot {
        schema_version: root.get_schema_version(),
        updated_utc: text_or_empty(root.get_updated_utc())?,
        project,
        crates: read_package_list(root.get_crates()?)?,
        pypi: read_package_list(root.get_pypi()?)?,
        conda_forge: read_package_list(root.get_conda_forge()?)?,
        npm: read_package_list(root.get_npm()?)?,
        cran: read_package_list(root.get_cran()?)?,
        github,
        scholarly,
        antics,
        ecosystems,
        totals,
        history,
        codebase,
        git_health,
        sustainability,
        fairness,
    })
}

pub fn encode_snapshot_packed(snap: &StatsSnapshot) -> Result<Vec<u8>> {
    let msg = build_snapshot_message(snap);
    let mut buf = Vec::new();
    capnp::serialize_packed::write_message(&mut buf, &msg)
        .context("serializing packed StatsSnapshot")?;
    Ok(buf)
}

pub fn encode_snapshot_unpacked(snap: &StatsSnapshot) -> Result<Vec<u8>> {
    let msg = build_snapshot_message(snap);
    let mut buf = Vec::new();
    capnp::serialize::write_message(&mut buf, &msg)
        .context("serializing unpacked StatsSnapshot")?;
    Ok(buf)
}

pub fn decode_snapshot_packed(bytes: &[u8]) -> Result<StatsSnapshot> {
    check_wire_bounds(bytes, "packed StatsSnapshot")?;
    let mut cursor = Cursor::new(bytes);
    let reader = capnp::serialize_packed::read_message(&mut cursor, hardened_reader_options())
        .context("reading packed StatsSnapshot")?;
    let root = reader
        .get_root::<meerkat_capnp::stats_snapshot::Reader>()
        .context("extracting StatsSnapshot root")?;
    read_snapshot_reader(root)
}

pub fn decode_snapshot_unpacked(bytes: &[u8]) -> Result<StatsSnapshot> {
    check_wire_bounds(bytes, "unpacked StatsSnapshot")?;
    let mut cursor = Cursor::new(bytes);
    let reader = capnp::serialize::read_message(&mut cursor, hardened_reader_options())
        .context("reading unpacked StatsSnapshot")?;
    let root = reader
        .get_root::<meerkat_capnp::stats_snapshot::Reader>()
        .context("extracting StatsSnapshot root")?;
    read_snapshot_reader(root)
}

fn write_contributor_profile(
    mut b: meerkat_capnp::contributor_profile::Builder<'_>,
    profile: Option<&ContributorProfile>,
) {
    if let Some(p) = profile {
        b.set_present(true);
        b.set_handle(&p.handle);
        b.set_name(&p.name);
        b.set_orcid(&p.orcid);
        b.set_url(&p.url);
        b.set_summary(&p.summary);
    } else {
        b.set_present(false);
    }
}

fn read_contributor_profile(
    r: meerkat_capnp::contributor_profile::Reader<'_>,
) -> Result<Option<ContributorProfile>> {
    if !r.get_present() {
        return Ok(None);
    }
    Ok(Some(ContributorProfile {
        handle: text_or_empty(r.get_handle())?,
        name: text_or_empty(r.get_name())?,
        orcid: text_or_empty(r.get_orcid())?,
        url: text_or_empty(r.get_url())?,
        summary: text_or_empty(r.get_summary())?,
    }))
}

fn write_contributions_list(
    mut list: capnp::struct_list::Builder<'_, meerkat_capnp::upstream_contribution::Owned>,
    items: &[UpstreamContribution],
) {
    for (i, c) in items.iter().enumerate() {
        let mut b = list.reborrow().get(i as u32);
        b.set_name(&c.name);
        b.set_slug(&c.slug);
        b.set_repo(&c.repo);
        b.set_forge(&c.forge);
        b.set_repo_url(&c.repo_url);
        b.set_role(&c.role);
        b.set_area(&c.area);
        b.set_note(&c.note);
        b.set_since(&c.since);
        {
            let mut hl = b.reborrow().init_highlights(c.highlights.len() as u32);
            for (h_idx, h) in c.highlights.iter().enumerate() {
                hl.set(h_idx as u32, h);
            }
        }
        b.set_merged_prs(c.merged_prs);
        b.set_reviewed_prs(c.reviewed_prs);
        b.set_commits(c.commits);
        b.set_contributor_rank(c.contributor_rank);
        b.set_total_contributors(c.total_contributors);
        b.set_stars(c.stars);
        b.set_forks(c.forks);
        b.set_primary_language(&c.primary_language);
        b.set_ecosystem_downloads(c.ecosystem_downloads);
        {
            let mut pkgs = b.reborrow().init_packages(c.packages.len() as u32);
            for (p_idx, p) in c.packages.iter().enumerate() {
                let mut pb = pkgs.reborrow().get(p_idx as u32);
                pb.set_registry(&p.registry);
                pb.set_name(&p.name);
                pb.set_url(&p.url);
                pb.set_latest_version(&p.latest_version);
                pb.set_downloads(p.downloads);
                pb.set_dependent_packages(p.dependent_packages);
                pb.set_status(status_to_wire(p.status));
            }
        }
        b.set_merged_prs_url(&c.merged_prs_url);
        b.set_reviewed_prs_url(&c.reviewed_prs_url);
        b.set_latest_merged_utc(&c.latest_merged_utc);
        b.set_status(status_to_wire(c.status));
        b.set_fetched_at(&c.fetched_at);
    }
}

fn read_contributions_list(
    list: capnp::struct_list::Reader<'_, meerkat_capnp::upstream_contribution::Owned>,
) -> Result<Vec<UpstreamContribution>> {
    let mut out = Vec::with_capacity(list.len() as usize);
    for c in list.iter() {
        let mut highlights = Vec::new();
        for h in c.get_highlights()?.iter() {
            highlights.push(h?.to_str()?.to_string());
        }
        let mut packages = Vec::new();
        for p in c.get_packages()?.iter() {
            packages.push(UpstreamPackageReach {
                registry: text_or_empty(p.get_registry())?,
                name: text_or_empty(p.get_name())?,
                url: text_or_empty(p.get_url())?,
                latest_version: text_or_empty(p.get_latest_version())?,
                downloads: p.get_downloads(),
                dependent_packages: p.get_dependent_packages(),
                status: status_from_wire(p.get_status()),
            });
        }
        out.push(UpstreamContribution {
            name: text_or_empty(c.get_name())?,
            slug: text_or_empty(c.get_slug())?,
            repo: text_or_empty(c.get_repo())?,
            forge: text_or_empty(c.get_forge())?,
            repo_url: text_or_empty(c.get_repo_url())?,
            role: text_or_empty(c.get_role())?,
            area: text_or_empty(c.get_area())?,
            note: text_or_empty(c.get_note())?,
            since: text_or_empty(c.get_since())?,
            highlights,
            merged_prs: c.get_merged_prs(),
            reviewed_prs: c.get_reviewed_prs(),
            commits: c.get_commits(),
            contributor_rank: c.get_contributor_rank(),
            total_contributors: c.get_total_contributors(),
            stars: c.get_stars(),
            forks: c.get_forks(),
            primary_language: text_or_empty(c.get_primary_language())?,
            ecosystem_downloads: c.get_ecosystem_downloads(),
            packages,
            merged_prs_url: text_or_empty(c.get_merged_prs_url())?,
            reviewed_prs_url: text_or_empty(c.get_reviewed_prs_url())?,
            latest_merged_utc: text_or_empty(c.get_latest_merged_utc())?,
            status: status_from_wire(c.get_status()),
            fetched_at: text_or_empty(c.get_fetched_at())?,
        });
    }
    Ok(out)
}

fn write_contributions_totals(
    mut b: meerkat_capnp::contributions_totals::Builder<'_>,
    t: &ContributionsTotals,
) {
    b.set_project_count(t.project_count);
    b.set_ok_count(t.ok_count);
    b.set_merged_prs(t.merged_prs);
    b.set_reviewed_prs(t.reviewed_prs);
    b.set_commits(t.commits);
    b.set_upstream_stars(t.upstream_stars);
    b.set_upstream_ecosystem_downloads(t.upstream_ecosystem_downloads);
    b.set_maintainer_count(t.maintainer_count);
}

fn read_contributions_totals(
    r: meerkat_capnp::contributions_totals::Reader<'_>,
) -> ContributionsTotals {
    ContributionsTotals {
        project_count: r.get_project_count(),
        ok_count: r.get_ok_count(),
        merged_prs: r.get_merged_prs(),
        reviewed_prs: r.get_reviewed_prs(),
        commits: r.get_commits(),
        upstream_stars: r.get_upstream_stars(),
        upstream_ecosystem_downloads: r.get_upstream_ecosystem_downloads(),
        maintainer_count: r.get_maintainer_count(),
    }
}

pub fn encode_contributions_packed(snap: &ContributionsSnapshot) -> Result<Vec<u8>> {
    let mut message = Builder::new_default();
    {
        let mut root = message.init_root::<meerkat_capnp::contributions_snapshot::Builder>();
        root.set_schema_version(snap.schema_version);
        root.set_updated_utc(&snap.updated_utc);
        root.set_title(&snap.title);
        root.set_description(&snap.description);
        write_contributor_profile(root.reborrow().init_contributor(), Some(&snap.contributor));
        write_contributions_list(
            root.reborrow()
                .init_contributions(snap.contributions.len() as u32),
            &snap.contributions,
        );
        write_contributions_totals(root.reborrow().init_totals(), &snap.totals);
    }
    let mut buf = Vec::new();
    capnp::serialize_packed::write_message(&mut buf, &message)
        .context("serializing packed ContributionsSnapshot")?;
    Ok(buf)
}

pub fn decode_contributions_packed(bytes: &[u8]) -> Result<ContributionsSnapshot> {
    check_wire_bounds(bytes, "packed ContributionsSnapshot")?;
    let mut cursor = Cursor::new(bytes);
    let reader = capnp::serialize_packed::read_message(&mut cursor, hardened_reader_options())
        .context("reading packed ContributionsSnapshot")?;
    let root = reader.get_root::<meerkat_capnp::contributions_snapshot::Reader>()?;
    let contributor = read_contributor_profile(root.get_contributor()?)?.unwrap_or_default();
    let contributions = read_contributions_list(root.get_contributions()?)?;
    let totals = read_contributions_totals(root.get_totals()?);
    Ok(ContributionsSnapshot {
        schema_version: root.get_schema_version(),
        updated_utc: text_or_empty(root.get_updated_utc())?,
        title: text_or_empty(root.get_title())?,
        description: text_or_empty(root.get_description())?,
        contributor,
        contributions,
        totals,
    })
}

pub fn encode_rollup_packed(rollup: &PortfolioRollup) -> Result<Vec<u8>> {
    let mut message = Builder::new_default();
    {
        let mut root = message.init_root::<meerkat_capnp::portfolio_rollup::Builder>();
        root.set_schema_version(rollup.schema_version);
        root.set_updated_utc(&rollup.updated_utc);
        root.set_title(&rollup.rollup.title);
        root.set_scope(&rollup.rollup.scope);
        root.set_description(&rollup.rollup.description);

        {
            let mut projs = root.reborrow().init_projects(rollup.projects.len() as u32);
            for (i, p) in rollup.projects.iter().enumerate() {
                let mut b = projs.reborrow().get(i as u32);
                b.set_name(&p.name);
                b.set_slug(&p.slug);
                b.set_category(&p.category);
                b.set_status(status_to_wire(p.status));
                b.set_stats_json_url(&p.stats_json_url);
                b.set_stats_capnp_url(&p.stats_capnp_url);
                b.set_docs_url(&p.docs_url);
                b.set_repo_url(&p.repo_url);
                b.set_all_downloads(p.all_downloads);
                b.set_stars(p.stars);
                b.set_citations(p.citations);
                b.set_antics_visitor_days(p.antics_visitor_days);
                b.set_antics_pageviews(p.antics_pageviews);
                b.set_antics_dashboard_url(&p.antics_dashboard_url);
                b.set_updated_utc(&p.updated_utc);
                b.set_total_code(p.total_code);
                b.set_total_files(p.total_files);
                b.set_primary_language(&p.primary_language);
                b.set_dependent_packages(p.dependent_packages);
                b.set_dependent_repos(p.dependent_repos);
                b.set_bus_factor(p.bus_factor);
                b.set_openssf_score(p.openssf_score);
                b.set_fair_passed(p.fair_passed);
                b.set_fair_total(p.fair_total);
                b.set_role(&p.role);
                b.set_area(&p.area);
                b.set_since(&p.since);
                b.set_note(&p.note);
                let mut by_doi = b.init_citations_by_doi(p.citations_by_doi.len() as u32);
                for (j, (doi, &citations)) in p.citations_by_doi.iter().enumerate() {
                    let mut entry = by_doi.reborrow().get(j as u32);
                    entry.set_doi(doi);
                    entry.set_citations(citations);
                }
            }
        }
        {
            let mut tot = root.reborrow().init_totals();
            tot.set_project_count(rollup.totals.project_count);
            tot.set_ok_count(rollup.totals.ok_count);
            tot.set_all_downloads(rollup.totals.all_downloads);
            tot.set_stars(rollup.totals.stars);
            tot.set_unique_doi_count(rollup.totals.unique_doi_count);
            tot.set_citations(rollup.totals.citations);
            tot.set_antics_visitor_days(rollup.totals.antics_visitor_days);
            tot.set_antics_pageviews(rollup.totals.antics_pageviews);
            tot.set_total_code(rollup.totals.total_code);
            tot.set_total_files(rollup.totals.total_files);
            tot.set_dependent_packages(rollup.totals.dependent_packages);
            tot.set_dependent_repos(rollup.totals.dependent_repos);
            tot.set_maintainer_count(rollup.totals.maintainer_count);
        }
        write_contributor_profile(
            root.reborrow().init_contributor(),
            rollup.contributor.as_ref(),
        );
        write_contributions_list(
            root.reborrow()
                .init_contributions(rollup.contributions.len() as u32),
            &rollup.contributions,
        );
        if let Some(ref ct) = rollup.contributions_totals {
            write_contributions_totals(root.reborrow().init_contributions_totals(), ct);
        }
    }
    let mut buf = Vec::new();
    capnp::serialize_packed::write_message(&mut buf, &message)
        .context("serializing packed PortfolioRollup")?;
    Ok(buf)
}

pub fn decode_rollup_packed(bytes: &[u8]) -> Result<PortfolioRollup> {
    check_wire_bounds(bytes, "packed PortfolioRollup")?;
    let mut cursor = Cursor::new(bytes);
    let reader = capnp::serialize_packed::read_message(&mut cursor, hardened_reader_options())
        .context("reading packed PortfolioRollup")?;
    let root = reader.get_root::<meerkat_capnp::portfolio_rollup::Reader>()?;

    let mut projects = Vec::new();
    for p in root.get_projects()?.iter() {
        projects.push(RollupProject {
            name: text_or_empty(p.get_name())?,
            slug: text_or_empty(p.get_slug())?,
            category: text_or_empty(p.get_category())?,
            status: status_from_wire(p.get_status()),
            stats_json_url: text_or_empty(p.get_stats_json_url())?,
            stats_capnp_url: text_or_empty(p.get_stats_capnp_url())?,
            docs_url: text_or_empty(p.get_docs_url())?,
            repo_url: text_or_empty(p.get_repo_url())?,
            all_downloads: p.get_all_downloads(),
            stars: p.get_stars(),
            citations: p.get_citations(),
            citations_by_doi: p
                .get_citations_by_doi()?
                .iter()
                .map(|entry| Ok((text_or_empty(entry.get_doi())?, entry.get_citations())))
                .collect::<Result<_>>()?,
            antics_visitor_days: p.get_antics_visitor_days(),
            antics_pageviews: p.get_antics_pageviews(),
            antics_dashboard_url: text_or_empty(p.get_antics_dashboard_url())?,
            updated_utc: text_or_empty(p.get_updated_utc())?,
            total_code: p.get_total_code(),
            total_files: p.get_total_files(),
            primary_language: text_or_empty(p.get_primary_language())?,
            dependent_packages: p.get_dependent_packages(),
            dependent_repos: p.get_dependent_repos(),
            bus_factor: p.get_bus_factor(),
            openssf_score: p.get_openssf_score(),
            fair_passed: p.get_fair_passed(),
            fair_total: p.get_fair_total(),
            role: text_or_empty(p.get_role())?,
            area: text_or_empty(p.get_area())?,
            since: text_or_empty(p.get_since())?,
            note: text_or_empty(p.get_note())?,
        });
    }
    let t = root.get_totals()?;
    let contributor = read_contributor_profile(root.get_contributor()?)?;
    let contributions = read_contributions_list(root.get_contributions()?)?;
    // An omitted struct reads back as all zeros, so only the pointer tells an
    // absent record from one that really counted zero projects.
    let contributions_totals = if root.has_contributions_totals() {
        Some(read_contributions_totals(root.get_contributions_totals()?))
    } else {
        None
    };
    Ok(PortfolioRollup {
        schema_version: root.get_schema_version(),
        updated_utc: text_or_empty(root.get_updated_utc())?,
        rollup: RollupMeta {
            title: text_or_empty(root.get_title())?,
            scope: text_or_empty(root.get_scope())?,
            description: text_or_empty(root.get_description())?,
        },
        projects,
        totals: RollupTotals {
            project_count: t.get_project_count(),
            ok_count: t.get_ok_count(),
            all_downloads: t.get_all_downloads(),
            stars: t.get_stars(),
            unique_doi_count: t.get_unique_doi_count(),
            citations: t.get_citations(),
            antics_visitor_days: t.get_antics_visitor_days(),
            antics_pageviews: t.get_antics_pageviews(),
            total_code: t.get_total_code(),
            total_files: t.get_total_files(),
            dependent_packages: t.get_dependent_packages(),
            dependent_repos: t.get_dependent_repos(),
            maintainer_count: t.get_maintainer_count(),
        },
        contributor,
        contributions,
        contributions_totals,
    })
}

pub fn encode_citations_packed(manifest: &CitationManifest) -> Result<Vec<u8>> {
    let mut message = Builder::new_default();
    {
        let mut root = message.init_root::<meerkat_capnp::citation_manifest::Builder>();
        root.set_schema_version(manifest.schema_version);
        root.set_software(&manifest.software);
        root.set_slug(&manifest.slug);
        root.set_env_disable(&manifest.env_disable);
        root.set_bibtex_filename(&manifest.bibtex_filename);
        root.set_banner_header(&manifest.banner_header);
        let mut entries = root.init_entries(manifest.entries.len() as u32);
        for (i, e) in manifest.entries.iter().enumerate() {
            let mut b = entries.reborrow().get(i as u32);
            b.set_key(&e.key);
            b.set_label(&e.label);
            b.set_doi(&e.doi);
            b.set_citation(&e.citation);
            b.set_bibtex(&e.bibtex);
            b.set_own(e.own);
            b.set_always(e.always);
            b.set_trigger(&e.trigger);
        }
    }
    let mut buf = Vec::new();
    capnp::serialize_packed::write_message(&mut buf, &message)
        .context("serializing packed CitationManifest")?;
    Ok(buf)
}

pub fn decode_citations_packed(bytes: &[u8]) -> Result<CitationManifest> {
    check_wire_bounds(bytes, "packed CitationManifest")?;
    let mut cursor = Cursor::new(bytes);
    let reader = capnp::serialize_packed::read_message(&mut cursor, hardened_reader_options())
        .context("reading packed CitationManifest")?;
    let root = reader.get_root::<meerkat_capnp::citation_manifest::Reader>()?;
    let mut entries = Vec::new();
    for e in root.get_entries()?.iter() {
        entries.push(CitationEntry {
            key: text_or_empty(e.get_key())?,
            label: text_or_empty(e.get_label())?,
            doi: text_or_empty(e.get_doi())?,
            citation: text_or_empty(e.get_citation())?,
            bibtex: text_or_empty(e.get_bibtex())?,
            own: e.get_own(),
            always: e.get_always(),
            trigger: text_or_empty(e.get_trigger())?,
        });
    }
    Ok(CitationManifest {
        schema_version: root.get_schema_version(),
        software: text_or_empty(root.get_software())?,
        slug: text_or_empty(root.get_slug())?,
        env_disable: text_or_empty(root.get_env_disable())?,
        bibtex_filename: text_or_empty(root.get_bibtex_filename())?,
        banner_header: text_or_empty(root.get_banner_header())?,
        entries,
    })
}
