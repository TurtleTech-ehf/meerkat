/**
 * Zero-copy browser & Bun decoder for Meerkat packed Cap'n Proto snapshots
 * (`stats.capnp.bin`) powered by `@haozeke/capnp` (`capnp-ts`) and the
 * `@haozeke/capnpc-ts` generated bindings from `schemas/meerkat.capnp`.
 */

import { Message, unpack } from "@haozeke/capnp";
import * as M from "./generated/meerkat";

export interface DecodedLanguageStat {
  name: string;
  files: number;
  code: number;
  comments: number;
  blanks: number;
  lines: number;
  inaccurate: boolean;
}

export interface DecodedCodebase {
  total_files: number;
  total_code: number;
  total_comments: number;
  total_blanks: number;
  total_lines: number;
  languages: DecodedLanguageStat[];
  scanned_at: string;
}

export interface DecodedGitHealth {
  total_commits: number;
  commits_90d: number;
  commits_365d: number;
  author_count: number;
  first_commit_utc: string;
  last_commit_utc: string;
  latest_tag: string;
  tag_count: number;
  license: string;
  workflow_count: number;
  has_ci: boolean;
}

export interface DecodedSnapshot {
  schema_version: number;
  updated_utc: string;
  project: {
    name: string;
    slug: string;
    docs_url: string;
    repo: string;
  };
  totals: {
    all_downloads: number;
    crates_downloads: number;
    pypi_downloads: number;
    conda_forge_downloads: number;
    npm_downloads: number;
    cran_downloads: number;
    github_release_downloads: number;
    zenodo_downloads: number;
    citations: number;
  };
  github: {
    repo: string;
    url: string;
    stars: number;
    forks: number;
    release_count: number;
    release_downloads: number;
    latest_tag: string;
  } | null;
  antics: {
    domain: string;
    period: string;
    visitor_days: number;
    pageviews: number;
    dashboard_url: string;
  } | null;
  history_count: number;
  codebase: DecodedCodebase | null;
  git_health: DecodedGitHealth | null;
  wire: {
    packed_bytes: number;
    unpacked_bytes: number;
    decode_ms: number;
  };
}

export function decodeStatsSnapshotPacked(packedBytes: Uint8Array): DecodedSnapshot {
  const t0 = typeof performance !== "undefined" ? performance.now() : Date.now();
  const flat = unpack(packedBytes);
  const msg = Message.fromFlat(flat);
  const root = msg.root();

  const proj = M.StatsSnapshot_getProject(root);
  const totals = M.StatsSnapshot_getTotals(root);
  const gh = M.StatsSnapshot_getGithub(root);
  const antics = M.StatsSnapshot_getAntics(root);
  const cb = M.StatsSnapshot_getCodebase(root);
  const git = M.StatsSnapshot_getGitHealth(root);

  let codebase: DecodedCodebase | null = null;
  if (M.CodebaseMetrics_getPresent(cb)) {
    const langCount = M.CodebaseMetrics_getLanguagesLen(cb);
    const languages: DecodedLanguageStat[] = [];
    for (let i = 0; i < langCount; i++) {
      const l = M.CodebaseMetrics_getLanguagesAt(cb, i);
      languages.push({
        name: M.LanguageStat_getName(l),
        files: M.LanguageStat_getFiles(l),
        code: Number(M.LanguageStat_getCode(l)),
        comments: Number(M.LanguageStat_getComments(l)),
        blanks: Number(M.LanguageStat_getBlanks(l)),
        lines: Number(M.LanguageStat_getLines(l)),
        inaccurate: M.LanguageStat_getInaccurate(l),
      });
    }
    codebase = {
      total_files: M.CodebaseMetrics_getTotalFiles(cb),
      total_code: Number(M.CodebaseMetrics_getTotalCode(cb)),
      total_comments: Number(M.CodebaseMetrics_getTotalComments(cb)),
      total_blanks: Number(M.CodebaseMetrics_getTotalBlanks(cb)),
      total_lines: Number(M.CodebaseMetrics_getTotalLines(cb)),
      languages,
      scanned_at: M.CodebaseMetrics_getScannedAt(cb),
    };
  }

  let git_health: DecodedGitHealth | null = null;
  if (M.GitHealthMetrics_getPresent(git)) {
    git_health = {
      total_commits: Number(M.GitHealthMetrics_getTotalCommits(git)),
      commits_90d: M.GitHealthMetrics_getCommits90d(git),
      commits_365d: M.GitHealthMetrics_getCommits365d(git),
      author_count: M.GitHealthMetrics_getAuthorCount(git),
      first_commit_utc: M.GitHealthMetrics_getFirstCommitUtc(git),
      last_commit_utc: M.GitHealthMetrics_getLastCommitUtc(git),
      latest_tag: M.GitHealthMetrics_getLatestTag(git),
      tag_count: M.GitHealthMetrics_getTagCount(git),
      license: M.GitHealthMetrics_getLicense(git),
      workflow_count: M.GitHealthMetrics_getWorkflowCount(git),
      has_ci: M.GitHealthMetrics_getHasCi(git),
    };
  }

  const t1 = typeof performance !== "undefined" ? performance.now() : Date.now();

  return {
    schema_version: M.StatsSnapshot_getSchemaVersion(root),
    updated_utc: M.StatsSnapshot_getUpdatedUtc(root),
    project: {
      name: M.ProjectMeta_getName(proj),
      slug: M.ProjectMeta_getSlug(proj),
      docs_url: M.ProjectMeta_getDocsUrl(proj),
      repo: M.ProjectMeta_getRepo(proj),
    },
    totals: {
      all_downloads: Number(M.SnapshotTotals_getAllDownloads(totals)),
      crates_downloads: Number(M.SnapshotTotals_getCratesDownloads(totals)),
      pypi_downloads: Number(M.SnapshotTotals_getPypiDownloads(totals)),
      conda_forge_downloads: Number(M.SnapshotTotals_getCondaForgeDownloads(totals)),
      npm_downloads: Number(M.SnapshotTotals_getNpmDownloads(totals)),
      cran_downloads: Number(M.SnapshotTotals_getCranDownloads(totals)),
      github_release_downloads: Number(M.SnapshotTotals_getGithubReleaseDownloads(totals)),
      zenodo_downloads: Number(M.SnapshotTotals_getZenodoDownloads(totals)),
      citations: Number(M.SnapshotTotals_getCitations(totals)),
    },
    github: M.GitHubMetrics_getPresent(gh)
      ? {
          repo: M.GitHubMetrics_getRepo(gh),
          url: M.GitHubMetrics_getUrl(gh),
          stars: Number(M.GitHubMetrics_getStars(gh)),
          forks: Number(M.GitHubMetrics_getForks(gh)),
          release_count: M.GitHubMetrics_getReleaseCount(gh),
          release_downloads: Number(M.GitHubMetrics_getReleaseDownloads(gh)),
          latest_tag: M.GitHubMetrics_getLatestTag(gh),
        }
      : null,
    antics: M.AnticsMetrics_getPresent(antics)
      ? {
          domain: M.AnticsMetrics_getDomain(antics),
          period: M.AnticsMetrics_getPeriod(antics),
          visitor_days: Number(M.AnticsMetrics_getVisitorDays(antics)),
          pageviews: Number(M.AnticsMetrics_getPageviews(antics)),
          dashboard_url: M.AnticsMetrics_getDashboardUrl(antics),
        }
      : null,
    history_count: M.StatsSnapshot_getHistoryLen(root),
    codebase,
    git_health,
    wire: {
      packed_bytes: packedBytes.byteLength,
      unpacked_bytes: flat.byteLength,
      decode_ms: Math.max(0.01, Number((t1 - t0).toFixed(3))),
    },
  };
}
