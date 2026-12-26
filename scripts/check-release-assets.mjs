import fs from "node:fs";
import path from "node:path";
import { releaseTagMetadata, targetArtifactsForRunner } from "./release-utils.mjs";

// download-artifact keeps one directory per runner. Do not merge duplicate
// filenames or let an optional platform stand in for a required installer.
const version = JSON.parse(fs.readFileSync("package.json", "utf8")).version;
releaseTagMetadata(process.env.GITHUB_REF_NAME, version);
const root = "release-artifacts";
const required = ["macOS", "Windows"];
const platforms = [...required, "Linux"];
const directories = fs.readdirSync(root, { withFileTypes: true });
for (const entry of directories) {
  if (!entry.isDirectory() || !platforms.some(os => entry.name === `installers-${os}`)) {
    throw new Error(`Unexpected release artifact: ${entry.name}`);
  }
}
for (const os of platforms) {
  const dir = path.join(root, `installers-${os}`);
  if (!required.includes(os) && !fs.existsSync(dir)) continue;
  const expected = new Set(targetArtifactsForRunner(os, version).map(target => target.outputName));
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const file = path.join(dir, entry.name);
    if (!entry.isFile() || !expected.delete(entry.name) || fs.statSync(file).size === 0) {
      throw new Error(`Unexpected or empty installer: ${file}`);
    }
  }
  if (expected.size) throw new Error(`Missing installer: ${[...expected].join(", ")}`);
}
