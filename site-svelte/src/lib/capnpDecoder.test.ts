import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import {
  decodeContributionsSnapshotPacked,
  decodeStatsSnapshotPacked,
} from "./capnpDecoder";

describe("Rust <-> @haozeke/capnp (capnp-ts) wire parity", () => {
  const staticDir = resolve(import.meta.dir, "../../../docs/source/_static");
  const packedBytes = new Uint8Array(readFileSync(resolve(staticDir, "stats.capnp.bin")));
  const jsonSnap = JSON.parse(readFileSync(resolve(staticDir, "stats.json"), "utf-8"));

  test("decodes Rust-encoded packed stats.capnp.bin identically to stats.json", () => {
    const decoded = decodeStatsSnapshotPacked(packedBytes);

    expect(decoded.schema_version).toBe(jsonSnap.schema_version);
    expect(decoded.updated_utc).toBe(jsonSnap.updated_utc);
    expect(decoded.project).toEqual(jsonSnap.project);
    expect(decoded.totals.all_downloads).toBe(jsonSnap.totals.all_downloads);
    expect(decoded.totals.citations).toBe(jsonSnap.totals.citations);
    expect(decoded.totals.dependent_packages).toBe(jsonSnap.totals.dependent_packages ?? 0);
    expect(decoded.totals.dependent_repos).toBe(jsonSnap.totals.dependent_repos ?? 0);
    expect(decoded.history_count).toBe(jsonSnap.history.length);

    expect(decoded.codebase).not.toBeNull();
    expect(decoded.codebase!.total_code).toBe(jsonSnap.codebase.total_code);
    expect(decoded.codebase!.total_files).toBe(jsonSnap.codebase.total_files);
    expect(decoded.codebase!.total_lines).toBe(jsonSnap.codebase.total_lines);
    expect(decoded.codebase!.languages).toEqual(jsonSnap.codebase.languages);

    expect(decoded.git_health).not.toBeNull();
    expect(decoded.git_health!.total_commits).toBe(jsonSnap.git_health.total_commits);
    expect(decoded.git_health!.commits_90d).toBe(jsonSnap.git_health.commits_90d);
    expect(decoded.git_health!.tag_count).toBe(jsonSnap.git_health.tag_count);
    expect(decoded.git_health!.workflow_count).toBe(jsonSnap.git_health.workflow_count);
    expect(decoded.git_health!.has_ci).toBe(jsonSnap.git_health.has_ci);
    expect(decoded.git_health!.swhid).toBe(jsonSnap.git_health.swhid ?? "");

    if (jsonSnap.sustainability) {
      expect(decoded.sustainability).not.toBeNull();
      expect(decoded.sustainability!.bus_factor).toBe(jsonSnap.sustainability.bus_factor);
      expect(decoded.sustainability!.new_contributors_90d).toBe(jsonSnap.sustainability.new_contributors_90d);
      expect(decoded.sustainability!.openssf_score).toBeCloseTo(jsonSnap.sustainability.openssf_score, 4);
    }

    if (jsonSnap.fairness) {
      expect(decoded.fairness).not.toBeNull();
      expect(decoded.fairness!.passed_count).toBe(jsonSnap.fairness.passed_count);
      expect(decoded.fairness!.total_count).toBe(jsonSnap.fairness.total_count);
      expect(decoded.fairness!.checks).toEqual(jsonSnap.fairness.checks);
    }

    const compactJsonBytes = new TextEncoder().encode(JSON.stringify(jsonSnap)).byteLength;
    expect(decoded.wire.packed_bytes).toBeLessThan(compactJsonBytes);
  });

  test("decodes Rust-encoded packed contributions.capnp.bin identically to contributions.sample.json", () => {
    const contribBinPath = resolve(import.meta.dir, "../../static/contributions.capnp.bin");
    const contribJsonPath = resolve(import.meta.dir, "contributions.sample.json");
    const contribPacked = new Uint8Array(readFileSync(contribBinPath));
    const contribJson = JSON.parse(readFileSync(contribJsonPath, "utf-8"));

    const decoded = decodeContributionsSnapshotPacked(contribPacked);

    expect(decoded.schema_version).toBe(contribJson.schema_version);
    expect(decoded.updated_utc).toBe(contribJson.updated_utc);
    expect(decoded.title).toBe(contribJson.title);
    expect(decoded.contributor.handle).toBe(contribJson.contributor.handle);
    expect(decoded.contributor.name).toBe(contribJson.contributor.name);
    expect(decoded.contributor.orcid).toBe(contribJson.contributor.orcid);
    expect(decoded.totals).toEqual(contribJson.totals);
    expect(decoded.contributions.length).toBe(contribJson.contributions.length);

    for (let i = 0; i < contribJson.contributions.length; i++) {
      expect(decoded.contributions[i]).toEqual(contribJson.contributions[i]);
    }

    const compactJsonBytes = new TextEncoder().encode(JSON.stringify(contribJson)).byteLength;
    expect(decoded.wire.packed_bytes).toBeLessThan(compactJsonBytes);
  });
});
