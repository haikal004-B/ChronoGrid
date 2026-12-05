'use strict';

const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const path = require('node:path');
const { test } = require('node:test');
const vm = require('node:vm');

const root = path.resolve(__dirname, '..');
const filename = path.join(root, 'bin/chronogrid.js');
const source = readFileSync(filename, 'utf8');
const manifest = JSON.parse(readFileSync(path.join(root, 'package.json'), 'utf8'));

function launch(platform, arch, { missing = false, result = { status: 0 } } = {}) {
  const calls = [];
  const errors = [];
  const stop = {};
  let exitCode;
  const context = {
    __filename: filename,
    process: {
      platform, arch, argv: ['node', filename, '--demo', 'two words'],
      exit(code) { exitCode = code; throw stop; },
    },
    console: { error(message) { errors.push(message); } },
    require(name) {
      if (name === 'node:module') return { createRequire: () => ({ resolve(specifier) {
        if (missing) throw new Error('module missing');
        return specifier;
      } }) };
      assert.equal(name, 'node:child_process');
      return { spawnSync(binary, args, options) {
        calls.push({ binary, args: Array.from(args), options });
        return result;
      } };
    },
  };
  try { vm.runInNewContext(source, context, { filename }); }
  catch (error) { if (error !== stop) throw error; }
  return { calls, errors, exitCode };
}

test('platform manifests, launcher, Cargo version and release tag agree', () => {
  const cargo = readFileSync(path.join(root, '../Cargo.toml'), 'utf8');
  assert.equal(cargo.match(/^version = "([^"]+)"/m)[1], manifest.version);
  if (process.env.GITHUB_REF_TYPE === 'tag') {
    assert.equal(process.env.GITHUB_REF_NAME, `v${manifest.version}`);
  }
  for (const [name, version] of Object.entries(manifest.optionalDependencies)) {
    const id = name.replace('chronogrid-', '');
    const metadata = JSON.parse(readFileSync(path.join(root, 'platforms', id, 'package.json'), 'utf8'));
    assert.equal(metadata.name, name);
    assert.equal(metadata.version, version);
    assert.equal(version, manifest.version);
    const { calls, exitCode } = launch(metadata.os[0], metadata.cpu[0]);
    assert.equal(exitCode, 0);
    assert.equal(calls[0].binary, `${name}/${metadata.files[0]}`);
    assert.deepEqual(calls[0].args, ['--demo', 'two words']);
    assert.equal(calls[0].options.stdio, 'inherit');
  }
});

test('unsupported platforms and missing packages fail without spawning', () => {
  for (const run of [launch('freebsd', 'x64'), launch('linux', 'x64', { missing: true })]) {
    assert.equal(run.exitCode, 1);
    assert.equal(run.calls.length, 0);
    assert.equal(run.errors.length, 1);
  }
});

test('child exit codes and spawn errors reach the caller', () => {
  assert.equal(launch('linux', 'x64', { result: { status: 7 } }).exitCode, 7);
  assert.equal(launch('linux', 'x64', { result: { status: null, signal: 'SIGTERM' } }).exitCode, 1);
  const run = launch('linux', 'x64', { result: { error: new Error('permission denied') } });
  assert.equal(run.exitCode, 1);
  assert.match(run.errors[0], /permission denied/);
});
