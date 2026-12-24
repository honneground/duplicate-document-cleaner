import test from "node:test";
import assert from "node:assert/strict";
import { pick, pathDepth } from "./core/ui/src/rules.ts";

test("keep rules select expected duplicate file copy", () => {
  const g = [
    { id: 0, name: "backup_10.iso", path: "a/b/backup_10.iso", size: 5000, rank: 0, modified: 200, protected: false },
    { id: 1, name: "backup_2.iso", path: "a/backup_2.iso", size: 5000, rank: 1, modified: 100, protected: false },
  ];
  assert.equal(pathDepth(g[0].path), 3);
  assert.equal(pathDepth(g[1].path), 2);
  assert.deepEqual([...pick([g], { manual: false, criteria: ["name_asc"] })], [0]);
  assert.deepEqual([...pick([g], { manual: false, criteria: ["path_shallow"] })], [0]);
  assert.deepEqual([...pick([g], { manual: false, criteria: ["newest"] })], [1]);
});
