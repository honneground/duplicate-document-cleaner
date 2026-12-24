import test from "node:test";
import assert from "node:assert/strict";
import {
  checkForUpdates,
  compareVersions,
  expectedAndroidAssetName,
  releasesUrlFor,
} from "./core/ui/src/updates.ts";

const REPO = "honneground/duplicate-document-cleaner";
const RELEASES_URL = releasesUrlFor(REPO);

test("compareVersions handles v-prefix and multi-digit segments", () => {
  assert.equal(compareVersions("1.0.0", "1.0.0"), 0);
  assert.equal(compareVersions("v1.0.10", "1.0.2"), 1);
  assert.equal(compareVersions("1.0.0", "1.0.0-rc.1"), 1);
});

test("expectedAndroidAssetName maps supported architectures", () => {
  assert.equal(
    expectedAndroidAssetName("v1.0.0", "arm64", "duplicate-document-cleaner"),
    "duplicate-document-cleaner-v1.0.0-android-arm64.apk"
  );
  assert.equal(
    expectedAndroidAssetName("1.0.0", "x64", "duplicate-document-cleaner"),
    "duplicate-document-cleaner-v1.0.0-android-x64.apk"
  );
});

test("checkForUpdates reports available and sanitizes untrusted URL", async () => {
  const res = await checkForUpdates("1.0.0", REPO, async () =>
    new Response(
      JSON.stringify({
        tag_name: "v1.1.0",
        html_url: "https://evil.example/phish",
        body: "Bug fixes",
      }),
      { status: 200 }
    )
  );
  assert.equal(res.status, "available");
  assert.equal(res.latestVersion, "1.1.0");
  assert.equal(res.url, RELEASES_URL);
});
