#!/usr/bin/env node
'use strict';

const { spawnSync } = require('node:child_process');
const { createRequire } = require('node:module');

const packages = {
  'linux-x64': 'chronogrid-linux-x64',
  'linux-arm64': 'chronogrid-linux-arm64',
  'darwin-x64': 'chronogrid-darwin-x64',
  'darwin-arm64': 'chronogrid-darwin-arm64',
  'win32-x64': 'chronogrid-win32-x64',
};
const key = `${process.platform}-${process.arch}`;
const packageName = packages[key];

if (!packageName) {
  console.error(`ChronoGrid has no binary for ${key}.`);
  process.exit(1);
}

let binaryPath;
try {
  const requireFromPackage = createRequire(__filename);
  binaryPath = requireFromPackage.resolve(`${packageName}/bin/chronogrid${process.platform === 'win32' ? '.exe' : ''}`);
} catch {
  console.error(`ChronoGrid binary package '${packageName}' is missing. Reinstall chronogrid for this platform.`);
  process.exit(1);
}

const result = spawnSync(binaryPath, process.argv.slice(2), { stdio: 'inherit' });
if (result.error) {
  console.error(`Could not start ChronoGrid: ${result.error.message}`);
  process.exit(1);
}
process.exit(result.status ?? 1);
