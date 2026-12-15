#!/usr/bin/env node
// Generates THIRD_PARTY_NOTICES.md: the licenses and notices of the third-party
// code that Maris's desktop packages contain.
//
// Covered:
//   - Rust crates the desktop app (src-tauri) links, through normal and build
//     dependencies on every target platform;
//   - Rust crates of the Windows sandbox helpers bundled with the Windows
//     installers (src-tauri/crates/windows-codex-sandbox);
//   - npm packages the frontend bundle contains (production dependencies).
// Not covered: development-only dependencies and the mobile Companion, which
// is not distributed.
//
// Usage:
//   node scripts/generate-third-party-notices.mjs          write the file
//   node scripts/generate-third-party-notices.mjs --check  fail if it is stale
//
// cargo metadata needs every locked crate in the local Cargo registry; run
// `cargo fetch --locked` in each workspace first when it is not.

import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const output = join(root, "THIRD_PARTY_NOTICES.md");
const check = process.argv.includes("--check");

// Packages that are Maris's own code, not third-party.
const FIRST_PARTY = new Set(["pastey", "maris-companion", "maris-link"]);

const LICENSE_FILE = /^(licen[cs]e|copying|notice|copyright|unlicense|authors)([-._].*)?$/i;

// Standard texts for packages that declare a license but ship no license file.
// Apache-2.0 and MPL-2.0 are taken from a package that ships the full text.
const MIT_TEXT = `Copyright (c) the package's authors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.`;

const STANDARD_TEXTS = {
  MIT: MIT_TEXT,
  "BSD-3-Clause": `Copyright (c) the package's authors

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its
   contributors may be used to endorse or promote products derived from
   this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.`,
  "BSL-1.0": `Boost Software License - Version 1.0 - August 17th, 2003

Permission is hereby granted, free of charge, to any person or organization
obtaining a copy of the software and accompanying documentation covered by
this license (the "Software") to use, reproduce, display, distribute,
execute, and transmit the Software, and to prepare derivative works of the
Software, and to permit third-parties to whom the Software is furnished to
do so, all subject to the following:

The copyright notices in the Software and this entire statement, including
the above license grant, this restriction and the following disclaimer,
must be included in all copies of the Software, in whole or in part, and
all derivative works of the Software, unless such copies or derivative
works are solely in the form of machine-executable object code generated by
a source language processor.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE, TITLE AND NON-INFRINGEMENT. IN NO EVENT
SHALL THE COPYRIGHT HOLDERS OR ANYONE DISTRIBUTING THE SOFTWARE BE LIABLE
FOR ANY DAMAGES OR OTHER LIABILITY, WHETHER IN CONTRACT, TORT OR OTHERWISE,
ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.`,
  Zlib: `Copyright (c) the package's authors

This software is provided 'as-is', without any express or implied
warranty. In no event will the authors be held liable for any damages
arising from the use of this software.

Permission is granted to anyone to use this software for any purpose,
including commercial applications, and to alter it and redistribute it
freely, subject to the following restrictions:

1. The origin of this software must not be misrepresented; you must not
   claim that you wrote the original software. If you use this software
   in a product, an acknowledgment in the product documentation would be
   appreciated but is not required.
2. Altered source versions must be plainly marked as such, and must not be
   misrepresented as being the original software.
3. This notice may not be removed or altered from any source distribution.`,
  Unlicense: `This is free and unencumbered software released into the public domain.

Anyone is free to copy, modify, publish, use, compile, sell, or
distribute this software, either in source code form or as a compiled
binary, for any purpose, commercial or non-commercial, and by any
means.

In jurisdictions that recognize copyright laws, the author or authors
of this software dedicate any and all copyright interest in the
software to the public domain. We make this dedication for the benefit
of the public at large and to the detriment of our heirs and
successors. We intend this dedication to be an overt act of
relinquishment in perpetuity of all present and future rights to this
software under copyright law.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
IN NO EVENT SHALL THE AUTHORS BE LIABLE FOR ANY CLAIM, DAMAGES OR
OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE,
ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR
OTHER DEALINGS IN THE SOFTWARE.

For more information, please refer to <https://unlicense.org/>`,
  "Apache-2.0": readText(join(root, "src-tauri/crates/windows-codex-sandbox/LICENSE")),
};

function cargoMetadata(manifest) {
  const result = spawnSync(
    "cargo",
    ["metadata", "--format-version", "1", "--locked", "--offline", "--manifest-path", manifest],
    { cwd: root, encoding: "utf8", maxBuffer: 256 * 1024 * 1024 },
  );
  if (result.status !== 0) {
    process.stderr.write(result.stderr);
    throw new Error(`cargo metadata failed for ${manifest}; run cargo fetch --locked there first`);
  }
  return JSON.parse(result.stdout);
}

// Packages reachable from the workspace root through non-dev dependencies.
function shippedCrates(manifest) {
  const metadata = cargoMetadata(manifest);
  const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
  const packages = new Map(metadata.packages.map((pkg) => [pkg.id, pkg]));
  const seen = new Set();
  const stack = [metadata.resolve.root];
  while (stack.length) {
    const id = stack.pop();
    if (seen.has(id)) continue;
    seen.add(id);
    for (const dep of nodes.get(id)?.deps ?? []) {
      if (dep.dep_kinds.some((kind) => kind.kind !== "dev")) stack.push(dep.pkg);
    }
  }
  return [...seen].map((id) => packages.get(id)).filter(Boolean);
}

function licenseFiles(dir, declaredFile) {
  const files = [];
  if (declaredFile) {
    const path = resolve(dir, declaredFile);
    if (existsSync(path)) files.push(path);
  }
  for (const name of readdirSync(dir).sort()) {
    const path = join(dir, name);
    if (LICENSE_FILE.test(name) && statSync(path).isFile() && !files.includes(path)) files.push(path);
  }
  return files;
}

function readText(path) {
  return readFileSync(path, "utf8").replace(/\r\n/g, "\n").replace(/[ \t]+$/gm, "").trim();
}

const entries = new Map(); // key -> entry

function add(entry) {
  const key = `${entry.ecosystem}:${entry.name}@${entry.version}`;
  if (!entries.has(key)) entries.set(key, entry);
}

for (const manifest of ["src-tauri/Cargo.toml", "src-tauri/crates/windows-codex-sandbox/Cargo.toml"]) {
  for (const pkg of shippedCrates(manifest)) {
    if (FIRST_PARTY.has(pkg.name)) continue;
    const dir = dirname(pkg.manifest_path);
    const inRepo = !relative(root, dir).startsWith("..");
    add({
      ecosystem: "Rust crate",
      name: pkg.name,
      version: pkg.version,
      license: pkg.license ?? (pkg.license_file ? "See license file" : "Not declared"),
      source: inRepo ? relative(root, dir) : pkg.repository ?? `https://crates.io/crates/${pkg.name}`,
      files: licenseFiles(dir, pkg.license_file),
    });
  }
}

// npm: production dependencies, as package-lock.json resolved them.
const lock = JSON.parse(readFileSync(join(root, "package-lock.json"), "utf8"));
for (const [path, info] of Object.entries(lock.packages)) {
  if (!path || info.dev || info.devOptional || !path.startsWith("node_modules/")) continue;
  const dir = join(root, path);
  if (!existsSync(dir)) throw new Error(`${path} is missing: run npm ci first`);
  const name = path.slice(path.lastIndexOf("node_modules/") + "node_modules/".length);
  const manifest = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
  const repository = typeof manifest.repository === "string" ? manifest.repository : manifest.repository?.url;
  add({
    ecosystem: "npm package",
    name,
    version: info.version,
    license: info.license ?? manifest.license ?? "Not declared",
    source: repository ?? `https://www.npmjs.com/package/${name}`,
    files: licenseFiles(dir),
  });
}

// Each distinct license or notice file appears once; packages refer to it by
// number. Files that differ only in whitespace count as the same text.
const texts = new Map(); // normalized -> { id, text, users }
const withoutFiles = [];
const sorted = [...entries.values()].sort((a, b) =>
  a.name.localeCompare(b.name) || a.version.localeCompare(b.version) || a.ecosystem.localeCompare(b.ecosystem));
for (const entry of sorted) {
  entry.textIds = [];
  if (!entry.files.length) {
    withoutFiles.push(entry);
    continue;
  }
  for (const file of entry.files) {
    const text = readText(file);
    const key = text.replace(/\s+/g, " ");
    if (!texts.has(key)) texts.set(key, { id: texts.size + 1, text, users: [] });
    const found = texts.get(key);
    if (!entry.textIds.includes(found.id)) entry.textIds.push(found.id);
    found.users.push(entry);
  }
}

const fence = (text) => {
  let ticks = "````";
  while (text.includes(ticks)) ticks += "`";
  return `${ticks}text\n${text}\n${ticks}`;
};

const counts = sorted.reduce((acc, entry) => {
  acc[entry.ecosystem] = (acc[entry.ecosystem] ?? 0) + 1;
  return acc;
}, {});

// MPL-2.0: the full text as a package declaring only MPL-2.0 ships it.
for (const entry of sorted) {
  if (STANDARD_TEXTS["MPL-2.0"]) break;
  if (entry.license !== "MPL-2.0") continue;
  const file = entry.files.find((path) => /licen[cs]e/i.test(path.slice(path.lastIndexOf("/") + 1)));
  if (file && readText(file).includes("Mozilla Public License Version 2.0")) STANDARD_TEXTS["MPL-2.0"] = readText(file);
}

const standardIds = new Set();
// A package under a choice of licenses (A OR B) is used under the first of
// them whose standard text is here; one under a single license needs it.
for (const entry of withoutFiles) {
  const choices = entry.license.split(/\s+OR\s+|\//).map((id) => id.replace(/[()]/g, "").trim());
  const chosen = choices.find((id) => STANDARD_TEXTS[id]);
  if (!chosen) throw new Error(`${entry.name} ${entry.version} ships no license file and declares ${entry.license}: add a standard text`);
  entry.chosen = chosen;
  standardIds.add(chosen);
}

let out = `# Third-party notices

Maris's desktop packages contain the third-party software listed here, each used under the license shown. This file is generated by \`scripts/generate-third-party-notices.mjs\` from \`src-tauri/Cargo.lock\`, \`src-tauri/crates/windows-codex-sandbox/Cargo.lock\` and \`package-lock.json\`; do not edit it by hand.

It covers ${counts["Rust crate"] ?? 0} Rust crates and ${counts["npm package"] ?? 0} npm packages: the desktop app's non-development dependencies on every platform, the Windows sandbox helpers, and the frontend's production dependencies. Code adapted from OpenAI Codex is in \`src-tauri/crates/\`, with its LICENSE and NOTICE files; see \`src-tauri/crates/windows-codex-sandbox/UPSTREAM.md\`.

Maris's own code is not covered by this file. The repository does not yet have a license for it.

## Packages

Each package names the license texts, in [License and notice texts](#license-and-notice-texts), that it ships. A package that ships none is used under the license it declares, whose standard text is in [Standard license texts](#standard-license-texts); its copyright belongs to its authors.

${sorted.map((entry) => `- ${entry.name} ${entry.version} (${entry.ecosystem}, ${entry.license}), ${entry.source}: ${entry.textIds.length ? entry.textIds.map((id) => `text ${id}`).join(", ") : `standard ${entry.chosen} text`}`).join("\n")}

## License and notice texts
`;

for (const { id, text } of texts.values()) {
  out += `\n### Text ${id}\n\n${fence(text)}\n`;
}

out += "\n## Standard license texts\n";
for (const id of [...standardIds].sort()) {
  out += `\n### ${id}\n\n${fence(STANDARD_TEXTS[id])}\n`;
}

if (check) {
  const current = existsSync(output) ? readFileSync(output, "utf8") : "";
  if (current !== out) {
    console.error("THIRD_PARTY_NOTICES.md is out of date: run node scripts/generate-third-party-notices.mjs");
    process.exit(1);
  }
  console.log("THIRD_PARTY_NOTICES.md is current.");
} else {
  writeFileSync(output, out);
  console.log(`Wrote ${relative(root, output)}: ${entries.size} packages, ${texts.size} distinct texts, ${withoutFiles.length} packages without a license file.`);
}
