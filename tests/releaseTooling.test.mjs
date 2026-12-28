import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import {
  artifactSourceVersion,
  compareSemver,
  isPrerelease,
  parseSemver,
  releaseNotesContent,
  releaseTagMetadata,
  sourceMatchesTarget,
  updateCargoLockPackageVersion,
  updateCargoTomlPackageVersion,
  updateChangelog,
  updatePackageJsonVersion,
  updatePackageLockVersion,
  updateTauriConfigVersion,
  targetArtifactsForRunner,
  windowsReleasePolicy,
} from "../scripts/release-utils.mjs";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const read = (relative) => fs.readFileSync(path.join(repoRoot, relative), "utf8");

test("SemVer parses stable, prerelease, and build identifiers with correct precedence", () => {
  const ordered = [
    "1.9.2",
    "2.0.0-beta.1",
    "2.0.0-beta.2",
    "2.0.0-beta.10",
    "2.0.0-rc.1",
    "2.0.0",
  ];
  for (let index = 0; index < ordered.length - 1; index += 1) {
    assert.equal(compareSemver(ordered[index], ordered[index + 1]), -1);
    assert.equal(compareSemver(ordered[index + 1], ordered[index]), 1);
  }
  assert.equal(compareSemver("2.0.0", "2.0.0+build.1"), 0);
  assert.equal(compareSemver("2.0.0-beta.1+build.2", "2.0.0-beta.1"), 0);
  assert.equal(compareSemver("2.0.0-1", "2.0.0-beta"), -1);
  assert.equal(compareSemver("2.0.0-beta", "2.0.0-beta.1"), -1);
  assert.equal(compareSemver("99999999999999999999.0.0", "2.0.0"), 1);
  assert.equal(isPrerelease("2.0.0-beta.1"), true);
  assert.equal(isPrerelease("2.0.0"), false);
  assert.deepEqual(parseSemver("2.0.0-beta.1").prerelease, ["beta", "1"]);
});

test("SemVer rejects malformed and leading-zero versions", () => {
  for (const version of [
    "2.0", "v2.0.0", "02.0.0", "2.00.0", "2.0.01", "2.0.0-", "2.0.0-beta.",
    "2.0.0-beta..1", "2.0.0-01", "2.0.0-beta.01", "2.0.0-001abc.02",
    "2.0.0+", "2.0.0+build..1", "2.0.0-beta_1", "2.0.0 beta.1",
  ]) {
    assert.throws(() => parseSemver(version), Error, version);
  }
});

test("all packaged version surfaces retain the exact beta version", () => {
  const version = "2.0.0-beta.1";
  assert.match(updateCargoTomlPackageVersion(read("src-tauri/Cargo.toml"), version), /^version = "2\.0\.0-beta\.1"$/m);
  assert.match(updateCargoLockPackageVersion(read("src-tauri/Cargo.lock"), "pastey", version), /\[\[package\]\]\r?\nname = "pastey"\r?\nversion = "2\.0\.0-beta\.1"/);
  assert.equal(JSON.parse(updatePackageJsonVersion(read("package.json"), version)).version, version);
  const lock = JSON.parse(updatePackageLockVersion(read("package-lock.json"), version));
  assert.equal(lock.version, version);
  assert.equal(lock.packages[""].version, version);
  assert.equal(JSON.parse(updateTauriConfigVersion(read("src-tauri/tauri.conf.json"), version)).version, version);
});

test("version consistency check accepts the exact beta version in an isolated fixture", () => {
  const version = "2.0.0-beta.1";
  const fixture = fs.mkdtempSync(path.join(os.tmpdir(), "pastey-release-version-"));
  try {
    const write = (relative, content) => {
      const destination = path.join(fixture, relative);
      fs.mkdirSync(path.dirname(destination), { recursive: true });
      fs.writeFileSync(destination, content);
    };
    write("scripts/check-version-consistency.mjs", read("scripts/check-version-consistency.mjs"));
    write("src-tauri/Cargo.toml", updateCargoTomlPackageVersion(read("src-tauri/Cargo.toml"), version));
    write("src-tauri/Cargo.lock", updateCargoLockPackageVersion(read("src-tauri/Cargo.lock"), "pastey", version));
    write("src-tauri/tauri.conf.json", updateTauriConfigVersion(read("src-tauri/tauri.conf.json"), version));
    write("src-tauri/src/config.rs", read("src-tauri/src/config.rs"));
    write("package.json", updatePackageJsonVersion(read("package.json"), version));
    write("package-lock.json", updatePackageLockVersion(read("package-lock.json"), version));
    // A tag-triggered workflow supplies the real release tag to every child.
    // The isolated beta package needs its own matching tag.
    const checkTag = (tag) => spawnSync(process.execPath, [path.join(fixture, "scripts/check-version-consistency.mjs")], {
      encoding: "utf8",
      env: { ...process.env, GITHUB_REF_TYPE: "tag", GITHUB_REF_NAME: tag, GITHUB_REF: `refs/tags/${tag}` },
    });
    const result = checkTag(`v${version}`);
    assert.equal(result.status, 0, result.stderr);
    assert.match(result.stdout, /Version consistency check passed: 2\.0\.0-beta\.1/);
    const mismatch = checkTag("v2.1.0");
    assert.equal(mismatch.status, 1);
    assert.match(mismatch.stderr, /Git tag v2\.1\.0 does not match app version 2\.0\.0-beta\.1/);
  } finally {
    fs.rmSync(fixture, { recursive: true, force: true });
  }
});

test("Unreleased history moves once and later releases archive only new changes", () => {
  const original = `# Changelog

## Unreleased

### Added

- First beta history.

### Fixed / Changed

- Fixes.

### Known limitations

- Physical acceptance pending.

## 1.9.2 — 2026-08-26
`;
  const beta1 = updateChangelog(original, "2.0.0-beta.1", "Pastey 2.0 Beta 1", "2026-09-24");
  assert.match(beta1, /^## Unreleased\n\n## 2\.0\.0-beta\.1 — Pastey 2\.0 Beta 1 — 2026-09-24$/m);
  assert.match(beta1, /## 2\.0\.0-beta\.1[^]*?### Added[^]*?### Fixed \/ Changed[^]*?### Known limitations[^]*?## 1\.9\.2/);
  assert.equal((beta1.match(/First beta history/g) ?? []).length, 1);
  assert.throws(() => updateChangelog(beta1, "2.0.0-beta.1", "Again", "2026-09-25"), /already has a release section/);
  const newChanges = beta1.replace("## Unreleased\n\n", "## Unreleased\n\n- Fixed a beta issue.\n\n");
  const beta2 = updateChangelog(newChanges, "2.0.0-beta.2", "Pastey 2.0 Beta 2", "2026-09-26");
  assert.match(beta2, /^## Unreleased\n\n## 2\.0\.0-beta\.2 — Pastey 2\.0 Beta 2 — 2026-09-26\n\n- Fixed a beta issue\./m);
  assert.equal((beta2.match(/Fixed a beta issue/g) ?? []).length, 1);
  assert.equal((beta2.match(/First beta history/g) ?? []).length, 1);
  assert.ok(beta2.indexOf("## 2.0.0-beta.2") < beta2.indexOf("## 2.0.0-beta.1"));
  const rc1 = updateChangelog(beta2.replace("## Unreleased\n\n", "## Unreleased\n\n- Recorded physical acceptance.\n\n"), "2.0.0-rc.1", "Pastey 2.0 RC 1", "2026-09-27");
  const stable = updateChangelog(rc1.replace("## Unreleased\n\n", "## Unreleased\n\n- Completed release checks.\n\n"), "2.0.0", "Pastey 2.0", "2026-09-28");
  assert.deepEqual([...stable.matchAll(/^## (2\.0\.0[^ ]*)/gm)].map((match) => match[1]), ["2.0.0", "2.0.0-rc.1", "2.0.0-beta.2", "2.0.0-beta.1"]);
  assert.equal((stable.match(/First beta history/g) ?? []).length, 1);
  assert.throws(() => updateChangelog(beta1, "2.0.0-beta.2", "", "2026-09-26"), /no content to archive/);
});

test("tag classification and beta release notes preserve the release boundary", () => {
  assert.deepEqual(releaseTagMetadata("v2.0.0-beta.1", "2.0.0-beta.1"), { prerelease: "true", makeLatest: "false" });
  assert.deepEqual(releaseTagMetadata("v2.0.0-rc.1", "2.0.0-rc.1"), { prerelease: "true", makeLatest: "false" });
  assert.deepEqual(releaseTagMetadata("v2.0.0", "2.0.0"), { prerelease: "false", makeLatest: "true" });
  assert.throws(() => releaseTagMetadata("v2.0.0-beta.1", "2.0.0"), /does not match/);
  assert.match(releaseNotesContent("2.0.0-beta.1", "Maris Beta 1", "2026-09-24"), /^# .*\n\nMaris unstable\/beta validation release[^]*?Physical Mac ↔ Windows acceptance remains pending/);
  assert.doesNotMatch(releaseNotesContent("2.0.0", "Pastey 2.0", "2026-09-24"), /unstable\/beta/);
});

test("Windows bundle and artifact requirements follow the SemVer release type", () => {
  for (const version of ["2.0.0-beta.1", "2.0.0-beta.2", "2.0.0-rc.1"]) {
    const policy = windowsReleasePolicy(version);
    assert.deepEqual(policy.bundles, ["nsis"]);
    assert.deepEqual(policy.artifacts.map((artifact) => artifact.outputName), [`maris_${version}_x64-setup.exe`]);
    assert.deepEqual(targetArtifactsForRunner("Windows", version), policy.artifacts);
  }
  const stable = windowsReleasePolicy("2.0.0");
  assert.deepEqual(stable.bundles, ["nsis", "msi"]);
  assert.deepEqual(stable.artifacts.map((artifact) => artifact.outputName), [
    "maris_2.0.0_x64-setup.exe",
    "maris_2.0.0_x64_en-US.msi",
  ]);
  assert.deepEqual(targetArtifactsForRunner("Windows", "2.0.0"), stable.artifacts);
  assert.throws(() => windowsReleasePolicy("2.0.0-beta.01"), /Invalid semantic version/);
});

test("Windows prerelease targets require the exact complete source version", () => {
  const [target] = targetArtifactsForRunner("Windows", "2.0.0-beta.2");
  assert.equal(sourceMatchesTarget("/bundle/Maris_2.0.0-beta.2_x64-setup.exe", target), true);
  for (const source of [
    "/bundle/Maris_2.0.0_x64-setup.exe",
    "/bundle/Maris_2.0.0-beta.1_x64-setup.exe",
    "/bundle/Maris_2.0.0-beta.20_x64-setup.exe",
  ]) {
    assert.equal(sourceMatchesTarget(source, target), false, source);
  }
});

test("artifact matching requires the complete source version", () => {
  const version = "2.0.0-beta.1";
  const artifacts = [
    ["Maris_2.0.0-beta.1_aarch64.dmg", { version, expectedSourceSuffix: `Maris_${version}_aarch64.dmg` }],
    ["Maris_2.0.0-beta.1_x64-setup.exe", { version, expectedSourceSuffix: `Maris_${version}_x64-setup.exe` }],
    ["Maris_2.0.0-beta.1_x64_en-US.msi", { version, expectedSourceSuffix: `Maris_${version}_x64_en-US.msi` }],
    ["Maris_2.0.0-beta.1_x86_64.AppImage", { version, expectedSourceExtension: ".AppImage" }],
    ["Maris_2.0.0-beta.1_amd64.deb", { version, expectedSourceExtension: ".deb" }],
  ];
  for (const [name, target] of artifacts) {
    assert.equal(artifactSourceVersion(name), version);
    assert.equal(sourceMatchesTarget(`/bundle/${name}`, target), true, name);
    assert.equal(sourceMatchesTarget(`/bundle/${name.replace(version, "2.0.0")}`, target), false, name);
  }
  assert.equal(sourceMatchesTarget("/bundle/Maris_2.0.0_x86_64.AppImage", { version: "2.0.0", expectedSourceExtension: ".AppImage" }), true);
  assert.equal(artifactSourceVersion("Maris_2.0.0-beta.01_amd64.deb"), null);
});

function stagedInstallers(t, version = "2.1.0") {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), "maris-installers-"));
  t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));
  fs.writeFileSync(path.join(cwd, "package.json"), JSON.stringify({ version }));
  const folder = (os) => path.join(cwd, "release-artifacts", `installers-${os}`);
  const stage = (os) => {
    fs.mkdirSync(folder(os), { recursive: true });
    return targetArtifactsForRunner(os, version).map(({ outputName }) => {
      const file = path.join(folder(os), outputName);
      fs.writeFileSync(file, "installer fixture");
      return file;
    });
  };
  function check(tag = `v${version}`) {
    const result = spawnSync(process.execPath, [path.join(repoRoot, "scripts/check-release-assets.mjs")], {
      cwd, encoding: "utf8", env: { ...process.env, GITHUB_REF_NAME: tag },
    });
    if (result.error) throw result.error;
    if (result.status !== 0) throw new Error(result.stderr);
  }
  return { cwd, stage, check };
}

test("stable release requires both supported platforms and both Windows formats", (t) => {
  const { stage, check } = stagedInstallers(t);
  const [dmg] = stage("macOS");
  assert.throws(() => check(), /installers-Windows/);
  const [exe, msi] = stage("Windows");
  check();
  for (const file of [dmg, exe, msi]) {
    fs.renameSync(file, file + ".bak");
    assert.throws(() => check(), /Unexpected or empty installer/);
    fs.unlinkSync(file + ".bak");
    assert.throws(() => check(), /Missing installer/);
    fs.writeFileSync(file, "");
    assert.throws(() => check(), /empty installer/);
    fs.writeFileSync(file, "restored");
  }
  assert.throws(() => check("v2.1.1"), /does not match/);
  check();
});

test("prerelease allows just DMG and NSIS, rejects stale assets and partial Linux sets", (t) => {
  const { stage, check } = stagedInstallers(t, "2.1.0-rc.2");
  const [exe] = stage("Windows");
  assert.throws(() => check(), /installers-macOS/);
  stage("macOS");
  check();
  const stale = exe.replace("rc.2", "rc.1");
  fs.renameSync(exe, stale);
  assert.throws(() => check(), /Unexpected or empty installer/);
  fs.renameSync(stale, exe);
  const [image] = stage("Linux");
  check();
  fs.unlinkSync(image);
  assert.throws(() => check(), /Missing installer/);
});

test("only the dependent publish job can create a release after asset verification", () => {
  const [build, publish] = read(".github/workflows/release.yml").split(/\r?\n  publish:\r?\n/);
  const [compile, signing] = build.split(/\r?\n  sign-macos:\r?\n/);
  assert.match(compile, /workflow_dispatch.*macos-26/);
  assert.doesNotMatch(compile, /secrets\.|installers-macOS/);
  assert.match(compile, /if: runner.os != 'macOS'\s+uses: actions\/upload-artifact@/);
  assert.match(signing, /needs: build\s+runs-on: macos-26\s+timeout-minutes: 330\s+environment: macos-release/);
  assert.match(signing, /name: macos-signing-input[\s\S]*bash scripts\/sign-macos.sh[\s\S]*name: installers-macOS/);
  assert.match(build, /contents: read/);
  assert.doesNotMatch(build, /contents: write|gh release create|action-gh-release/);
  assert.match(build, /actions\/upload-artifact@/);
  assert.match(publish, /if: github.event_name == 'push' && github.ref_type == 'tag'/);
  assert.match(publish, /needs: \[build, sign-macos\][\s\S]*contents: write/);
  assert.match(publish, /actions\/download-artifact@[\s\S]*check-release-assets\.mjs[\s\S]*gh release create .*--verify-tag/);
  assert.equal(publish.match(/gh release create/g)?.length, 1);
});

test("release preflight stops on formatting errors and checks the edited version before staging", (t) => {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), "maris-preflight-"));
  t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));
  const files = {
    "scripts/release-version.mjs": read("scripts/release-version.mjs"),
    "scripts/release-utils.mjs": read("scripts/release-utils.mjs"),
    "src-tauri/Cargo.toml": '[package]\nname = "pastey"\nversion = "2.0.0"\n',
    "package.json": '{"version":"2.0.0","scripts":{"check:version":"node scripts/check-version-consistency.mjs"}}\n',
    "scripts/check-version-consistency.mjs": 'import fs from "node:fs"; console.log("checked", JSON.parse(fs.readFileSync("package.json")).version); process.exit(1);',
    "CHANGELOG.md": "## Unreleased\n\n- A change.\n",
  };
  for (const [file, content] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(cwd, file)), { recursive: true });
    fs.writeFileSync(path.join(cwd, file), content);
  }
  // Simulate only Git and Cargo. The version checker runs in a real Node child.
  fs.writeFileSync(path.join(cwd, "preload.mjs"), `
    import child from "node:child_process";
    import { syncBuiltinESMExports } from "node:module";
    const spawn = child.spawnSync;
    child.spawnSync = (cmd, args, options) => {
      if (cmd === "git" && args[0] === "rev-parse") return {status: 1};
      if (cmd === "git" && args[0] === "status") return {status: 0, stdout: ""};
      if (cmd === "cargo" && args.join(" ") === "fmt --check") {
        if (process.env.FAIL_FMT === "1") throw new Error("formatting-blocked");
        return {status: 0};
      }
      if (cmd === "cargo" && args[0] === "check") return {status: 0};
      if (cmd === process.execPath) return spawn(cmd, args, options);
      throw new Error("Unexpected invocation: " + cmd);
    };
    syncBuiltinESMExports();
  `);
  const attempt = (failFmt) => spawnSync(process.execPath, ["--import", "./preload.mjs", "scripts/release-version.mjs", "2.1.0"], {
    cwd, encoding: "utf8", env: { ...process.env, FAIL_FMT: failFmt },
  });
  const run = attempt("1");
  assert.equal(run.status, 1);
  assert.match(run.stderr, /formatting-blocked/);
  for (const [file, content] of Object.entries(files)) {
    assert.equal(fs.readFileSync(path.join(cwd, file), "utf8"), content, file);
  }
  const checked = attempt("0");
  assert.equal(checked.status, 1);
  assert.match(checked.stdout, /checked 2\.1\.0/);
  assert.match(checked.stderr, /Command failed: .*check-version-consistency\.mjs/);
});

const bash = process.platform === "win32"
  ? path.join(process.env.ProgramFiles || "C:\\Program Files", "Git", "bin", "bash.exe")
  : "/bin/bash";
test("release shell passes the complete set and tag policy to gh", { skip: !fs.existsSync(bash) }, (t) => {
  const workflow = read(".github/workflows/release.yml").replaceAll("\r\n", "\n");
  const body = workflow.split("      - name: Publish one release")[1].split("        run: |")[1];
  for (const version of ["2.1.0", "2.1.0-rc.1"]) {
    const { cwd, stage, check } = stagedInstallers(t, version);
    const expected = [...stage("macOS"), ...stage("Windows")].map(file => path.relative(cwd, file).split(path.sep).join("/"));
    const tag = `v${version}`;
    const { prerelease, makeLatest } = releaseTagMetadata(tag, version);
    const notes = `.github/release-notes/${tag}.md`;
    if (!isPrerelease(version)) {
      fs.mkdirSync(path.dirname(path.join(cwd, notes)), { recursive: true });
      fs.writeFileSync(path.join(cwd, notes), "Release notes");
    }
    check();
    // Replace gh with a shell function, with no credentials or external commands on PATH.
    const run = spawnSync(bash, ["-c", 'gh() { printf "%s\\n" "$@"; }\n' + body], {
      cwd, encoding: "utf8",
      env: { PATH: cwd, GITHUB_REF_NAME: tag, PRERELEASE: prerelease, MAKE_LATEST: makeLatest },
    });
    assert.equal(run.status, 0, run.stderr);
    const args = run.stdout.trim().split("\n");
    assert.deepEqual(args.slice(0, 4), ["release", "create", tag, "--verify-tag"]);
    assert.ok(args.includes(`--latest=${makeLatest}`));
    assert.ok(args.includes(`--prerelease=${prerelease}`));
    assert.equal(args.includes(notes), !isPrerelease(version));
    assert.deepEqual(args.filter(a => a.startsWith("release-artifacts/")).sort(), expected.sort());
  }
});

test("macOS signing refuses absent credentials, development identities and rejected submissions", { skip: process.platform !== "darwin" }, (t) => {
  // Run the shell script against fake Apple tools. Never use a real keychain or submit a file.
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "maris-sign-test-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const bundle = "src-tauri/target/release/bundle";
  const write = (name, content) => {
    const file = path.join(root, name);
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, content, { mode: 0o700 });
  };
  write("scripts/sign-macos.sh", read("scripts/sign-macos.sh"));
  write("package.json", '{"version":"2.2.0"}');
  write(bundle + "/macos/Maris.app/Contents/Info.plist", JSON.stringify({
    CFBundleShortVersionString: "2.2.0", CFBundleIdentifier: "dev.localfirst.pastey", CFBundleExecutable: "pastey",
  }));
  const stub = (name, body) => write("bin/" + name, "#!/bin/bash\n" + body + "\n");
  stub("lipo", "echo arm64");
  stub("security", `case "$1" in
    list-keychains)
      if [[ $4 != -s ]]; then echo '    "/tmp/login fixture.keychain-db"'
      elif [[ $5 == */signing.keychain-db && $6 == "/tmp/login fixture.keychain-db" ]]; then echo search >> trace
      elif [[ $5 == "/tmp/login fixture.keychain-db" && $# == 5 ]]; then echo restore >> trace
      else exit 1
      fi ;;
    create-keychain) touch "$4" ;;
    delete-keychain) echo cleanup >> trace ;;
    find-identity) echo "1) 1234567890123456789012345678901234567890 \\"$KIND: Fixture ($APPLE_TEAM_ID)\\"" ;;
  esac`);
  stub("codesign", 'echo "TeamIdentifier=$APPLE_TEAM_ID"');
  stub("xcrun", `echo "$1 $2" >> trace
    if [[ $2 == submit ]]; then
      [[ " $* " == *" --wait --timeout 150m "* ]] || exit 2
      echo "{id=fixture;status=$RESULT;}"
    fi`);
  stub("spctl", 'echo assess >> trace');
  stub("hdiutil", 'if [[ $1 == create ]]; then echo image > "${!#}"; fi');
  const dmg = path.join(root, bundle, "dmg/Maris_2.2.0_aarch64.dmg");
  function run(overrides) {
    write("trace", "");
    const result = spawnSync("/bin/bash", ["scripts/sign-macos.sh"], {
      cwd: root, encoding: "utf8", env: {
        PATH: path.join(root, "bin") + path.delimiter + process.env.PATH,
        RUNNER_TEMP: root, GITHUB_ACTIONS: "true", APPLE_TEAM_ID: "TESTTEAM01",
        APPLE_CERTIFICATE: "dGVzdA==", APPLE_CERTIFICATE_PASSWORD: "dummy",
        APPLE_ID: "test@example.invalid", APPLE_PASSWORD: "dummy",
        RESULT: "Accepted", KIND: "Developer ID Application", ...overrides,
      },
    });
    const trace = fs.readFileSync(path.join(root, "trace"), "utf8");
    assert.ok(!fs.readdirSync(root).some(name => name.startsWith("maris-sign.")));
    return { ...result, trace };
  }
  const missing = run({ APPLE_PASSWORD: "" });
  assert.notEqual(missing.status, 0);
  assert.match(missing.stderr, /Missing app-specific password/);
  const wrong = run({ KIND: "Apple Development" });
  assert.notEqual(wrong.status, 0);
  assert.match(wrong.stderr, /Expected one valid Developer ID Application/);
  assert.doesNotMatch(wrong.trace, /submit/);
  const rejected = run({ RESULT: "Invalid" });
  assert.notEqual(rejected.status, 0);
  assert.match(rejected.stderr, /Apple did not accept/);
  assert.doesNotMatch(rejected.trace, /staple/);
  assert.match(rejected.trace, /restore\ncleanup/);
  assert.ok(!fs.existsSync(dmg));
  const accepted = run({});
  assert.equal(accepted.status, 0, accepted.stderr);
  assert.equal(accepted.trace, "search\nnotarytool store-credentials\n" +
    "notarytool submit\nstapler staple\nstapler validate\nassess\n".repeat(2) + "restore\ncleanup\n");
  assert.ok(fs.existsSync(dmg));
});
