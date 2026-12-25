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

test("same file name keeps the original location, then the older file", () => {
  const photo = (id, path, modified) => ({
    id, path, modified, name: path.split("/").pop(), rank: 0, size: 1, protected: false,
  });
  const nested = [photo(0, "Big/copies/IMG_1.jpg", 5), photo(1, "Photos/IMG_1.jpg", 9)];
  assert.deepEqual([...pick([nested], 0)], [0]);
  const sameDepth = [photo(0, "A/IMG_1.jpg", 9), photo(1, "B/IMG_1.jpg", 5)];
  assert.deepEqual([...pick([sameDepth], 0)], [0]);
});
