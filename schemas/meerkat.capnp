@0xde2d3dd1a987c0fe;

# Canonical Cap'n Proto schema for TurtleTech-ehf/meerkat.
#
# Wire contract shared across:
#   - Rust CLI & library (`capnp` + `capnpc`, packed binary framing)
#   - TypeScript / browser runtime (`@haozeke/capnp` + `@haozeke/capnpc-ts`)
#   - Standard `capnp encode` / `capnp decode` / `capnp convert` CLI tooling
#
# Evolution rules:
#   - Never renumber or repurpose existing field ordinals.
#   - Append new fields with higher ordinals and safe zero/empty defaults.

enum CollectorStatus {
  ok @0;
  cached @1;
  error @2;
  skipped @3;
}

struct ProjectMeta {
  name @0 :Text;
  slug @1 :Text;
  docsUrl @2 :Text;
  repo @3 :Text;
}

struct PackageMetrics {
  name @0 :Text;
  url @1 :Text;
  latestVersion @2 :Text;
  downloads @3 :UInt64;
  recentDownloads @4 :UInt64;
  lastDay @5 :UInt64;
  lastWeek @6 :UInt64;
  lastMonth @7 :UInt64;
  versions @8 :UInt32;
  releases @9 :UInt32;
  platforms @10 :List(Text);
  status @11 :CollectorStatus;
  fetchedAt @12 :Text;
  # v0.4.0 downstream dependency impact (ecosyste.ms + deps.dev)
  dependentPackages @13 :UInt64;
  dependentRepos @14 :UInt64;
  directDependents @15 :UInt64;
}

struct GitHubMetrics {
  present @0 :Bool;
  repo @1 :Text;
  url @2 :Text;
  stars @3 :UInt64;
  forks @4 :UInt64;
  watchers @5 :UInt64;
  openIssues @6 :UInt32;
  releaseCount @7 :UInt32;
  releaseDownloads @8 :UInt64;
  contributors @9 :UInt32;
  latestTag @10 :Text;
  status @11 :CollectorStatus;
  fetchedAt @12 :Text;
}

struct ScholarlyWork {
  doi @0 :Text;
  label @1 :Text;
  kind @2 :Text;
  own @3 :Bool;
  crossrefCitations @4 :UInt64;
  openalexCitations @5 :UInt64;
  citations @6 :UInt64;
  status @7 :CollectorStatus;
  fetchedAt @8 :Text;
  # v0.4.0 DataCite software-DOI citations
  dataciteCitations @9 :UInt64;
}

struct ZenodoRecord {
  recordId @0 :Text;
  doi @1 :Text;
  label @2 :Text;
  note @3 :Text;
  uniqueDownloads @4 :UInt64;
  uniqueViews @5 :UInt64;
  status @6 :CollectorStatus;
  fetchedAt @7 :Text;
}

struct CitationField {
  field @0 :Text;
  count @1 :UInt64;
}

struct ScholarlyMetrics {
  works @0 :List(ScholarlyWork);
  zenodo @1 :List(ZenodoRecord);
  totalCitations @2 :UInt64;
  zenodoDownloads @3 :UInt64;
  zenodoViews @4 :UInt64;
  status @5 :CollectorStatus;
  fetchedAt @6 :Text;
  # v0.4.0 OpenAlex citing-work research fields (FAIRSECO field radar)
  citingFields @7 :List(CitationField);
}

struct AnticsBreakdownRow {
  label @0 :Text;
  visitors @1 :UInt64;
  pageviews @2 :UInt64;
}

struct AnticsMetrics {
  present @0 :Bool;
  mode @1 :Text;
  period @2 :Text;
  embed @3 :Bool;
  domain @4 :Text;
  title @5 :Text;
  dashboardUrl @6 :Text;
  widgetUrl @7 :Text;
  start @8 :Text;
  end @9 :Text;
  visitorDays @10 :UInt64;
  pageviews @11 :UInt64;
  topPages @12 :List(AnticsBreakdownRow);
  topSources @13 :List(AnticsBreakdownRow);
  topCountries @14 :List(AnticsBreakdownRow);
  status @15 :CollectorStatus;
  fetchedAt @16 :Text;
}

struct EcosystemNote {
  channel @0 :Text;
  artifact @1 :Text;
  latest @2 :Text;
  downloadsLabel @3 :Text;
  notes @4 :Text;
  url @5 :Text;
}

struct SnapshotTotals {
  allDownloads @0 :UInt64;
  cratesDownloads @1 :UInt64;
  pypiDownloads @2 :UInt64;
  condaForgeDownloads @3 :UInt64;
  npmDownloads @4 :UInt64;
  cranDownloads @5 :UInt64;
  githubReleaseDownloads @6 :UInt64;
  zenodoDownloads @7 :UInt64;
  citations @8 :UInt64;
  # v0.4.0 downstream dependency impact totals
  dependentPackages @9 :UInt64;
  dependentRepos @10 :UInt64;
}

struct HistoryPoint {
  date @0 :Text;
  allDownloads @1 :UInt64;
  cratesDownloads @2 :UInt64;
  pypiDownloads @3 :UInt64;
  condaForgeDownloads @4 :UInt64;
  githubReleases @5 :UInt64;
  githubStars @6 :UInt64;
  citations @7 :UInt64;
  anticsVisitorDays @8 :UInt64;
  anticsPageviews @9 :UInt64;
}

struct LanguageStat {
  name @0 :Text;
  files @1 :UInt32;
  code @2 :UInt64;
  comments @3 :UInt64;
  blanks @4 :UInt64;
  lines @5 :UInt64;
  inaccurate @6 :Bool;
}

struct CodebaseMetrics {
  present @0 :Bool;
  totalFiles @1 :UInt32;
  totalCode @2 :UInt64;
  totalComments @3 :UInt64;
  totalBlanks @4 :UInt64;
  totalLines @5 :UInt64;
  languages @6 :List(LanguageStat);
  scannedAt @7 :Text;
}

struct GitHealthMetrics {
  present @0 :Bool;
  totalCommits @1 :UInt64;
  commits90d @2 :UInt32;
  commits365d @3 :UInt32;
  authorCount @4 :UInt32;
  firstCommitUtc @5 :Text;
  lastCommitUtc @6 :Text;
  latestTag @7 :Text;
  tagCount @8 :UInt32;
  license @9 :Text;
  workflowCount @10 :UInt32;
  hasCi @11 :Bool;
  # v0.4.0 Software Heritage intrinsic archival identifier
  swhid @12 :Text;
}

struct SustainabilityMetrics {
  present @0 :Bool;
  busFactor @1 :UInt32;
  newContributors90d @2 :UInt32;
  newContributors365d @3 :UInt32;
  openssfScore @4 :Float64;
  openssfDate @5 :Text;
  libyears @6 :Float64;
  outdatedDeps @7 :UInt32;
  totalDeps @8 :UInt32;
  status @9 :CollectorStatus;
  fetchedAt @10 :Text;
}

struct FairCheckItem {
  id @0 :Text;
  label @1 :Text;
  passed @2 :Bool;
  detail @3 :Text;
}

struct FairnessReport {
  present @0 :Bool;
  passedCount @1 :UInt32;
  totalCount @2 :UInt32;
  checks @3 :List(FairCheckItem);
  checkedAt @4 :Text;
}

struct StatsSnapshot {
  schemaVersion @0 :UInt16;
  updatedUtc @1 :Text;
  project @2 :ProjectMeta;
  crates @3 :List(PackageMetrics);
  pypi @4 :List(PackageMetrics);
  condaForge @5 :List(PackageMetrics);
  npm @6 :List(PackageMetrics);
  cran @7 :List(PackageMetrics);
  github @8 :GitHubMetrics;
  scholarly @9 :ScholarlyMetrics;
  antics @10 :AnticsMetrics;
  ecosystems @11 :List(EcosystemNote);
  totals @12 :SnapshotTotals;
  history @13 :List(HistoryPoint);
  codebase @14 :CodebaseMetrics;
  gitHealth @15 :GitHealthMetrics;
  # v0.4.0 CHAOSS sustainability & FAIR4RS readiness
  sustainability @16 :SustainabilityMetrics;
  fairness @17 :FairnessReport;
}

struct RollupProject {
  name @0 :Text;
  slug @1 :Text;
  category @2 :Text;
  status @3 :CollectorStatus;
  statsJsonUrl @4 :Text;
  statsCapnpUrl @5 :Text;
  docsUrl @6 :Text;
  repoUrl @7 :Text;
  allDownloads @8 :UInt64;
  stars @9 :UInt64;
  citations @10 :UInt64;
  anticsVisitorDays @11 :UInt64;
  anticsPageviews @12 :UInt64;
  anticsDashboardUrl @13 :Text;
  updatedUtc @14 :Text;
  totalCode @15 :UInt64;
  totalFiles @16 :UInt32;
  primaryLanguage @17 :Text;
  # v0.4.0 downstream, CHAOSS & FAIR4RS rollup summary
  dependentPackages @18 :UInt64;
  dependentRepos @19 :UInt64;
  busFactor @20 :UInt32;
  openssfScore @21 :Float64;
  fairPassed @22 :UInt32;
  fairTotal @23 :UInt32;
  # v0.4.3 owned/portfolio project stewardship metadata
  role @24 :Text;
  area @25 :Text;
  since @26 :Text;
  note @27 :Text;
  # Citations of the project's own DOIs, so that a shared one counts once
  citationsByDoi @28 :List(DoiCitations);
}

struct DoiCitations {
  doi @0 :Text;
  citations @1 :UInt64;
}

struct RollupTotals {
  projectCount @0 :UInt32;
  okCount @1 :UInt32;
  allDownloads @2 :UInt64;
  stars @3 :UInt64;
  uniqueDoiCount @4 :UInt32;
  citations @5 :UInt64;
  anticsVisitorDays @6 :UInt64;
  anticsPageviews @7 :UInt64;
  totalCode @8 :UInt64;
  totalFiles @9 :UInt32;
  # v0.4.0 downstream totals
  dependentPackages @10 :UInt64;
  dependentRepos @11 :UInt64;
  # v0.4.3 owned/portfolio projects with creator/maintainer/co-maintainer/lead role
  maintainerCount @12 :UInt32;
}

struct UpstreamPackageReach {
  registry @0 :Text;
  name @1 :Text;
  url @2 :Text;
  latestVersion @3 :Text;
  downloads @4 :UInt64;
  dependentPackages @5 :UInt64;
  status @6 :CollectorStatus;
}

struct UpstreamContribution {
  name @0 :Text;
  slug @1 :Text;
  repo @2 :Text;
  forge @3 :Text;
  repoUrl @4 :Text;
  role @5 :Text;
  area @6 :Text;
  note @7 :Text;
  since @8 :Text;
  highlights @9 :List(Text);
  mergedPrs @10 :UInt64;
  reviewedPrs @11 :UInt64;
  commits @12 :UInt64;
  contributorRank @13 :UInt32;
  totalContributors @14 :UInt32;
  stars @15 :UInt64;
  forks @16 :UInt64;
  primaryLanguage @17 :Text;
  ecosystemDownloads @18 :UInt64;
  packages @19 :List(UpstreamPackageReach);
  mergedPrsUrl @20 :Text;
  reviewedPrsUrl @21 :Text;
  latestMergedUtc @22 :Text;
  status @23 :CollectorStatus;
  fetchedAt @24 :Text;
}

struct ContributorProfile {
  present @0 :Bool;
  handle @1 :Text;
  name @2 :Text;
  orcid @3 :Text;
  url @4 :Text;
  summary @5 :Text;
}

struct ContributionsTotals {
  projectCount @0 :UInt32;
  okCount @1 :UInt32;
  mergedPrs @2 :UInt64;
  reviewedPrs @3 :UInt64;
  commits @4 :UInt64;
  upstreamStars @5 :UInt64;
  upstreamEcosystemDownloads @6 :UInt64;
  maintainerCount @7 :UInt32;
}

struct ContributionsSnapshot {
  schemaVersion @0 :UInt16;
  updatedUtc @1 :Text;
  title @2 :Text;
  description @3 :Text;
  contributor @4 :ContributorProfile;
  contributions @5 :List(UpstreamContribution);
  totals @6 :ContributionsTotals;
}

struct PortfolioRollup {
  schemaVersion @0 :UInt16;
  updatedUtc @1 :Text;
  title @2 :Text;
  scope @3 :Text;
  description @4 :Text;
  projects @5 :List(RollupProject);
  totals @6 :RollupTotals;
  # v0.4.0 upstream open-source contributions (kept strictly separate from owned project totals)
  contributor @7 :ContributorProfile;
  contributions @8 :List(UpstreamContribution);
  contributionsTotals @9 :ContributionsTotals;
}

struct CitationEntry {
  key @0 :Text;
  label @1 :Text;
  doi @2 :Text;
  citation @3 :Text;
  bibtex @4 :Text;
  own @5 :Bool;
  always @6 :Bool;
  trigger @7 :Text;
}

struct CitationManifest {
  schemaVersion @0 :UInt16;
  software @1 :Text;
  slug @2 :Text;
  envDisable @3 :Text;
  bibtexFilename @4 :Text;
  bannerHeader @5 :Text;
  entries @6 :List(CitationEntry);
}
