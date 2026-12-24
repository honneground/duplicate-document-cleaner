import { execFileSync } from "node:child_process";
import path from "node:path";

const script = path.resolve(process.cwd(), "core", "scripts", "configure-android.mjs");
const config = path.resolve(process.cwd(), "android-config.json");
execFileSync(process.execPath, [script, "--config", config], { stdio: "inherit" });
