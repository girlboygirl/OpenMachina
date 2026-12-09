#!/usr/bin/env node
// Generate the shell CSS tokens and the Rust device palette from one source.
// Run from the repository root or via `npm run palette` in app/desktop.

import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const sourcePath = join(root, "design", "palette.json");
const source = JSON.parse(readFileSync(sourcePath, "utf8"));
const colors = source.colors ?? {};

function parseHex(hex) {
  const value = hex.replace(/^#/, "");
  if (!/^[0-9a-fA-F]{6}$/.test(value)) {
    throw new Error(`palette colour ${hex} is not a 6-digit hex value`);
  }
  return [
    Number.parseInt(value.slice(0, 2), 16),
    Number.parseInt(value.slice(2, 4), 16),
    Number.parseInt(value.slice(4, 6), 16),
  ];
}

function rustName(name) {
  return name.replace(/-/g, "_").toUpperCase();
}

const entries = Object.entries(colors);
if (entries.length === 0) {
  throw new Error("design/palette.json has no colours");
}

const cssLines = entries.flatMap(([name, hex]) => {
  const [red, green, blue] = parseHex(hex);
  return [
    `  --${name}: ${hex.toLowerCase()};`,
    `  --${name}-rgb: ${red} ${green} ${blue};`,
  ];
});

const css = `/* Generated from design/palette.json by tools/design/generate-palette.mjs. */
/* Do not edit by hand; run \`npm run palette\` in app/desktop. */
:root {
${cssLines.join("\n")}
}
`;

const rustLines = entries.map(([name, hex]) => {
  const [red, green, blue] = parseHex(hex);
  return `pub const ${rustName(name)}: Rgb = Rgb(${red}, ${green}, ${blue});`;
});

const rust = `//! Canonical OpenMachina palette shared by the desktop shell and the MK3 UI.
//!
//! Generated from \`design/palette.json\` by
//! \`tools/design/generate-palette.mjs\`. Do not edit by hand; run
//! \`npm run palette\` in \`app/desktop\`.

/// An sRGB colour. The MK3 display uses the \`rgb565\` conversion below; the
/// LED palette lookup uses the individual channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Convert this colour to the MK3's RGB565 display word.
    pub const fn rgb565(self) -> u16 {
        mk3_protocol::rgb565(self.0, self.1, self.2)
    }
}

${rustLines.join("\n")}
`;

const outputs = [
  { path: join(root, "app", "desktop", "src", "palette.css"), content: css },
  { path: join(root, "crates", "mk3-palette", "src", "lib.rs"), content: rust },
];

const check = process.argv.includes("--check");
let stale = false;

for (const output of outputs) {
  const existing = existsSync(output.path)
    ? readFileSync(output.path, "utf8").replace(/\r\n/g, "\n")
    : null;
  if (check) {
    if (existing !== output.content) {
      console.error(`stale: ${relative(root, output.path)}`);
      stale = true;
    }
    continue;
  }
  mkdirSync(dirname(output.path), { recursive: true });
  writeFileSync(output.path, output.content);
  console.log(`wrote ${relative(root, output.path)}`);
}

if (check) {
  if (stale) {
    console.error("Run `npm run palette` in app/desktop to regenerate.");
    process.exit(1);
  }
  console.log("palette outputs are current");
}
