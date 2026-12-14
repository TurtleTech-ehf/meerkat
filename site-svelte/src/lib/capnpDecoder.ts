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
  swhid: string;
}

export interface DecodedSustainability {
  bus_factor: number;
  new_contributors_90d: number;
  new_contributors_365d: number;
  openssf_score: number;
  openssf_date: string;
  libyears: number;
  outdated_deps: number;
  total_deps: number;
  fetched_at: string;
}

export interface DecodedFairCheckItem {
  id: string;
  label: string;
  passed: boolean;
  detail: string;
}

export interface DecodedFairness {
  passed_count: number;
  total_count: number;
  checks: DecodedFairCheckItem[];
  checked_at: string;
}

export interface DecodedCitationField {
  field: string;
  count: number;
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
    dependent_packages: number;
    dependent_repos: number;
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
  citing_fields: DecodedCitationField[];
  history_count: number;
  codebase: DecodedCodebase | null;
  git_health: DecodedGitHealth | null;
  sustainability: DecodedSustainability | null;
  fairness: DecodedFairness | null;
  wire: {
    packed_bytes: number;
    unpacked_bytes: number;
    decode_ms: number;
  };
}

export interface DecodedUpstreamPackageReach {
  registry: string;
  name: string;
  url: string;
  latest_version: string;
  downloads: number;
  dependent_packages: number;
  status: string;
}

export interface DecodedUpstreamContribution {
  name: string;
  slug: string;
  repo: string;
  forge: string;
  repo_url: string;
  role: string;
  area: string;
  note: string;
  since: string;
  highlights: string[];
  merged_prs: number;
  reviewed_prs: number;
  commits: number;
  contributor_rank: number;
  total_contributors: number;
  stars: number;
  forks: number;
  primary_language: string;
  ecosystem_downloads: number;
  packages: DecodedUpstreamPackageReach[];
  merged_prs_url: string;
  reviewed_prs_url: string;
  latest_merged_utc: string;
  status: string;
  fetched_at: string;
}

export interface DecodedContributorProfile {
  handle: string;
  name: string;
  orcid: string;
  url: string;
  summary: string;
}

export interface DecodedContributionsTotals {
  project_count: number;
  ok_count: number;
  merged_prs: number;
  reviewed_prs: number;
  commits: number;
  upstream_stars: number;
  upstream_ecosystem_downloads: number;
  maintainer_count: number;
}

export interface DecodedContributionsSnapshot {
  schema_version: number;
  updated_utc: string;
  title: string;
  description: string;
  contributor: DecodedContributorProfile;
  contributions: DecodedUpstreamContribution[];
  totals: DecodedContributionsTotals;
  wire: {
    packed_bytes: number;
    unpacked_bytes: number;
    decode_ms: number;
  };
}

function statusFromNum(n: number): string {
  switch (n) {
    case M.CollectorStatus.ok:
      return "ok";
    case M.CollectorStatus.cached:
      return "cached";
    case M.CollectorStatus.error:
      return "error";
    case M.CollectorStatus.skipped:
      return "skipped";
    default:
      return "error";
  }
}

function decodeUpstreamList(
  len: number,
  at: (i: number) => M.UpstreamContribution_Ptr,
): DecodedUpstreamContribution[] {
  const out: DecodedUpstreamContribution[] = [];
  for (let i = 0; i < len; i++) {
    const c = at(i);
    const hlLen = M.UpstreamContribution_getHighlightsLen(c);
    const highlights: string[] = [];
    for (let j = 0; j < hlLen; j++) {
      highlights.push(M.UpstreamContribution_getHighlightsAt(c, j));
    }
    const pkgLen = M.UpstreamContribution_getPackagesLen(c);
    const packages: DecodedUpstreamPackageReach[] = [];
    for (let j = 0; j < pkgLen; j++) {
      const p = M.UpstreamContribution_getPackagesAt(c, j);
      packages.push({
        registry: M.UpstreamPackageReach_getRegistry(p),
        name: M.UpstreamPackageReach_getName(p),
        url: M.UpstreamPackageReach_getUrl(p),
        latest_version: M.UpstreamPackageReach_getLatestVersion(p),
        downloads: Number(M.UpstreamPackageReach_getDownloads(p)),
        dependent_packages: Number(M.UpstreamPackageReach_getDependentPackages(p)),
        status: statusFromNum(M.UpstreamPackageReach_getStatus(p)),
      });
    }
    out.push({
      name: M.UpstreamContribution_getName(c),
      slug: M.UpstreamContribution_getSlug(c),
      repo: M.UpstreamContribution_getRepo(c),
      forge: M.UpstreamContribution_getForge(c),
      repo_url: M.UpstreamContribution_getRepoUrl(c),
      role: M.UpstreamContribution_getRole(c),
      area: M.UpstreamContribution_getArea(c),
      note: M.UpstreamContribution_getNote(c),
      since: M.UpstreamContribution_getSince(c),
      highlights,
      merged_prs: Number(M.UpstreamContribution_getMergedPrs(c)),
      reviewed_prs: Number(M.UpstreamContribution_getReviewedPrs(c)),
      commits: Number(M.UpstreamContribution_getCommits(c)),
      contributor_rank: M.UpstreamContribution_getContributorRank(c),
      total_contributors: M.UpstreamContribution_getTotalContributors(c),
      stars: Number(M.UpstreamContribution_getStars(c)),
      forks: Number(M.UpstreamContribution_getForks(c)),
      primary_language: M.UpstreamContribution_getPrimaryLanguage(c),
      ecosystem_downloads: Number(M.UpstreamContribution_getEcosystemDownloads(c)),
      packages,
      merged_prs_url: M.UpstreamContribution_getMergedPrsUrl(c),
      reviewed_prs_url: M.UpstreamContribution_getReviewedPrsUrl(c),
      latest_merged_utc: M.UpstreamContribution_getLatestMergedUtc(c),
      status: statusFromNum(M.UpstreamContribution_getStatus(c)),
      fetched_at: M.UpstreamContribution_getFetchedAt(c),
    });
  }
  return out;
}

export function decodeContributionsSnapshotPacked(
  packedBytes: Uint8Array,
): DecodedContributionsSnapshot {
  const t0 = typeof performance !== "undefined" ? performance.now() : Date.now();
  const flat = unpack(packedBytes);
  const msg = Message.fromFlat(flat);
  const root = msg.root();

  const prof = M.ContributionsSnapshot_getContributor(root);
  const tot = M.ContributionsSnapshot_getTotals(root);
  const contributions = decodeUpstreamList(
    M.ContributionsSnapshot_getContributionsLen(root),
    (i) => M.ContributionsSnapshot_getContributionsAt(root, i),
  );

  const t1 = typeof performance !== "undefined" ? performance.now() : Date.now();

  return {
    schema_version: M.ContributionsSnapshot_getSchemaVersion(root),
    updated_utc: M.ContributionsSnapshot_getUpdatedUtc(root),
    title: M.ContributionsSnapshot_getTitle(root),
    description: M.ContributionsSnapshot_getDescription(root),
    contributor: {
      handle: M.ContributorProfile_getHandle(prof),
      name: M.ContributorProfile_getName(prof),
      orcid: M.ContributorProfile_getOrcid(prof),
      url: M.ContributorProfile_getUrl(prof),
      summary: M.ContributorProfile_getSummary(prof),
    },
    contributions,
    totals: {
      project_count: M.ContributionsTotals_getProjectCount(tot),
      ok_count: M.ContributionsTotals_getOkCount(tot),
      merged_prs: Number(M.ContributionsTotals_getMergedPrs(tot)),
      reviewed_prs: Number(M.ContributionsTotals_getReviewedPrs(tot)),
      commits: Number(M.ContributionsTotals_getCommits(tot)),
      upstream_stars: Number(M.ContributionsTotals_getUpstreamStars(tot)),
      upstream_ecosystem_downloads: Number(
        M.ContributionsTotals_getUpstreamEcosystemDownloads(tot),
      ),
      maintainer_count: M.ContributionsTotals_getMaintainerCount(tot),
    },
    wire: {
      packed_bytes: packedBytes.byteLength,
      unpacked_bytes: flat.byteLength,
      decode_ms: Math.max(0.01, Number((t1 - t0).toFixed(3))),
    },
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
  const sch = M.StatsSnapshot_getScholarly(root);
  const antics = M.StatsSnapshot_getAntics(root);
  const cb = M.StatsSnapshot_getCodebase(root);
  const git = M.StatsSnapshot_getGitHealth(root);
  const sust = M.StatsSnapshot_getSustainability(root);
  const fair = M.StatsSnapshot_getFairness(root);

  const citing_fields: DecodedCitationField[] = [];
  const cfLen = M.ScholarlyMetrics_getCitingFieldsLen(sch);
  for (let i = 0; i < cfLen; i++) {
    const cf = M.ScholarlyMetrics_getCitingFieldsAt(sch, i);
    citing_fields.push({
      field: M.CitationField_getField(cf),
      count: Number(M.CitationField_getCount(cf)),
    });
  }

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
      swhid: M.GitHealthMetrics_getSwhid(git),
    };
  }

  let sustainability: DecodedSustainability | null = null;
  if (M.SustainabilityMetrics_getPresent(sust)) {
    sustainability = {
      bus_factor: M.SustainabilityMetrics_getBusFactor(sust),
      new_contributors_90d: M.SustainabilityMetrics_getNewContributors90d(sust),
      new_contributors_365d: M.SustainabilityMetrics_getNewContributors365d(sust),
      openssf_score: M.SustainabilityMetrics_getOpenssfScore(sust),
      openssf_date: M.SustainabilityMetrics_getOpenssfDate(sust),
      libyears: M.SustainabilityMetrics_getLibyears(sust),
      outdated_deps: M.SustainabilityMetrics_getOutdatedDeps(sust),
      total_deps: M.SustainabilityMetrics_getTotalDeps(sust),
      fetched_at: M.SustainabilityMetrics_getFetchedAt(sust),
    };
  }

  let fairness: DecodedFairness | null = null;
  if (M.FairnessReport_getPresent(fair)) {
    const chkLen = M.FairnessReport_getChecksLen(fair);
    const checks: DecodedFairCheckItem[] = [];
    for (let i = 0; i < chkLen; i++) {
      const it = M.FairnessReport_getChecksAt(fair, i);
      checks.push({
        id: M.FairCheckItem_getId(it),
        label: M.FairCheckItem_getLabel(it),
        passed: M.FairCheckItem_getPassed(it),
        detail: M.FairCheckItem_getDetail(it),
      });
    }
    fairness = {
      passed_count: M.FairnessReport_getPassedCount(fair),
      total_count: M.FairnessReport_getTotalCount(fair),
      checks,
      checked_at: M.FairnessReport_getCheckedAt(fair),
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
      dependent_packages: Number(M.SnapshotTotals_getDependentPackages(totals)),
      dependent_repos: Number(M.SnapshotTotals_getDependentRepos(totals)),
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
    citing_fields,
    history_count: M.StatsSnapshot_getHistoryLen(root),
    codebase,
    git_health,
    sustainability,
    fairness,
    wire: {
      packed_bytes: packedBytes.byteLength,
      unpacked_bytes: flat.byteLength,
      decode_ms: Math.max(0.01, Number((t1 - t0).toFixed(3))),
    },
  };
}
