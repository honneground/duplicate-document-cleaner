import { execFileSync } from "node:child_process";
import path from "node:path";

const PUBKEY = "71IBL4xhe8TXw47V0WWxft5QDCpyuAFLhVPRtXy1hWs=";
const script = path.resolve(process.cwd(), "core", "scripts", "sign-release.mjs");
execFileSync(process.execPath, [script, "--pubkey", PUBKEY, ...process.argv.slice(2)], {
  stdio: "inherit",
});
