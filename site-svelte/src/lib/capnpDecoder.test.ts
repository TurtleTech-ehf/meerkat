import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { decodeStatsSnapshotPacked } from "./capnpDecoder";

describe("Rust <-> @haozeke/capnp (capnp-ts) wire parity", () => {
  const staticDir = resolve(import.meta.dir, "../../../docs/source/_static");
  const packedBytes = new Uint8Array(readFileSync(resolve(staticDir, "stats.capnp.bin")));
  const jsonSnap = JSON.parse(readFileSync(resolve(staticDir, "stats.json"), "utf-8"));

  test("decodes Rust-encoded packed stats.capnp.bin identically to stats.json", () => {
    const decoded = decodeStatsSnapshotPacked(packedBytes);

    expect(decoded.schema_version).toBe(jsonSnap.schema_version);
    expect(decoded.updated_utc).toBe(jsonSnap.updated_utc);
    expect(decoded.project).toEqual(jsonSnap.project);
    expect(decoded.totals).toEqual(jsonSnap.totals);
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

    const compactJsonBytes = new TextEncoder().encode(JSON.stringify(jsonSnap)).byteLength;
    expect(decoded.wire.packed_bytes).toBeLessThan(compactJsonBytes);
  });
});
