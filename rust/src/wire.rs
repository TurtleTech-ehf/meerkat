//! Cap'n Proto wire encoding and decoding for Meerkat snapshots, rollups,
//! and citation manifests.
//!
//! Emits standard Cap'n Proto stream-framed packed (`stats.capnp.bin`) and
//! unpacked binary frames interoperable with:
//! - `@haozeke/capnp` / `@haozeke/capnp/packed` (TypeScript / browser)
//! - `capnp decode --packed schemas/meerkat.capnp StatsSnapshot` (Cap'n Proto C++ CLI)

use anyhow::{Context, Result};
use capnp::message::{Builder, ReaderOptions};
use std::collections::BTreeMap;
use std::io::Cursor;

use crate::meerkat_capnp;
use crate::model::{
    AnticsBreakdownRow, AnticsMetrics, CitationEntry, CitationManifest, CodebaseMetrics,
    CollectorStatus, EcosystemNote, GitHealthMetrics, GitHubMetrics, HistoryPoint, LanguageStat,
    PackageMetrics, PortfolioRollup, ProjectMeta, RollupMeta, RollupProject, RollupTotals,
    ScholarlyMetrics, ScholarlyWork, SnapshotTotals, StatsSnapshot, ZenodoRecord,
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
            root.reborrow().init_conda_forge(snap.conda_forge.len() as u32),
            &snap.conda_forge,
        );
        write_package_list(
            root.reborrow().init_npm(snap.npm.len() as u32),
            &snap.npm,
        );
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
                    b.set_citations(w.citations);
                    b.set_status(status_to_wire(w.status));
                    b.set_fetched_at(&w.fetched_at);
                }
            }
            {
                let mut zens = sch.reborrow().init_zenodo(snap.scholarly.zenodo.len() as u32);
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
                    ant.reborrow().init_top_countries(a.top_countries.len() as u32),
                    &a.top_countries,
                );
            } else {
                ant.set_present(false);
            }
        }

        {
            let mut ecos = root.reborrow().init_ecosystems(snap.ecosystems.len() as u32);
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
            } else {
                g.set_present(false);
            }
        }
    }
    message
}

fn read_snapshot_reader(
    root: meerkat_capnp::stats_snapshot::Reader<'_>,
) -> Result<StatsSnapshot> {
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
    let scholarly = ScholarlyMetrics {
        works,
        zenodo,
        total_citations: sch_r.get_total_citations(),
        zenodo_downloads: sch_r.get_zenodo_downloads(),
        zenodo_views: sch_r.get_zenodo_views(),
        status: status_from_wire(sch_r.get_status()),
        fetched_at: text_or_empty(sch_r.get_fetched_at())?,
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
    let mut cursor = Cursor::new(bytes);
    let reader = capnp::serialize_packed::read_message(&mut cursor, ReaderOptions::new())
        .context("reading packed StatsSnapshot")?;
    let root = reader
        .get_root::<meerkat_capnp::stats_snapshot::Reader>()
        .context("extracting StatsSnapshot root")?;
    read_snapshot_reader(root)
}

pub fn decode_snapshot_unpacked(bytes: &[u8]) -> Result<StatsSnapshot> {
    let mut cursor = Cursor::new(bytes);
    let reader = capnp::serialize::read_message(&mut cursor, ReaderOptions::new())
        .context("reading unpacked StatsSnapshot")?;
    let root = reader
        .get_root::<meerkat_capnp::stats_snapshot::Reader>()
        .context("extracting StatsSnapshot root")?;
    read_snapshot_reader(root)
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
        }
    }
    let mut buf = Vec::new();
    capnp::serialize_packed::write_message(&mut buf, &message)
        .context("serializing packed PortfolioRollup")?;
    Ok(buf)
}

pub fn decode_rollup_packed(bytes: &[u8]) -> Result<PortfolioRollup> {
    let mut cursor = Cursor::new(bytes);
    let reader = capnp::serialize_packed::read_message(&mut cursor, ReaderOptions::new())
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
            antics_visitor_days: p.get_antics_visitor_days(),
            antics_pageviews: p.get_antics_pageviews(),
            antics_dashboard_url: text_or_empty(p.get_antics_dashboard_url())?,
            updated_utc: text_or_empty(p.get_updated_utc())?,
            total_code: p.get_total_code(),
            total_files: p.get_total_files(),
            primary_language: text_or_empty(p.get_primary_language())?,
        });
    }
    let t = root.get_totals()?;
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
        },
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
    let mut cursor = Cursor::new(bytes);
    let reader = capnp::serialize_packed::read_message(&mut cursor, ReaderOptions::new())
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
