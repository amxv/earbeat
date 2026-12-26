// Runs the website's installer in a throwaway home, with stand-ins for the network and signatures.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const installer = fileURLToPath(new URL('../public/install.sh', import.meta.url));

function setup(t) {
  const base = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'earbeat-install-')));
  t.after(() => fs.rmSync(base, { recursive: true, force: true }));
  const home = path.join(base, 'home');
  const bin = path.join(base, 'commands');
  fs.mkdirSync(home);
  fs.mkdirSync(bin);
  const stub = (name, body, folder = bin) => {
    fs.mkdirSync(folder, { recursive: true });
    fs.writeFileSync(path.join(folder, name), '#!/bin/sh\n' + body, { mode: 0o755 });
  };
  const run = (args, env = {}) => spawnSync('sh', [installer, ...args], {
    cwd: home, encoding: 'utf8', env: { HOME: home, PATH: bin + ':/usr/bin:/bin:/usr/sbin:/sbin', CLI_NO_LAUNCH: '1', ...env }
  });
  return { base, home, bin, stub, run };
}

const ok = (result) => assert.equal(result.status, 0, result.stdout + result.stderr);
const version = (file) => spawnSync(file, ['--version'], { encoding: 'utf8' }).stdout.trim();

test('an update interrupted while the app is swapped puts the installed app back', {
  skip: process.platform !== 'darwin' || process.arch !== 'arm64'
}, (t) => {
  const { base, home, bin, stub, run } = setup(t);
  stub('codesign', 'exit 0\n');
  const publish = (number) => {
    const folder = path.join(base, number);
    const contents = path.join(folder, 'Earbeat.app/Contents');
    stub('earbeat', 'echo "earbeat ' + number + '"\n', path.join(contents, 'Helpers'));
    stub('earbeat-menubar', 'exit 0\n', path.join(contents, 'MacOS'));
    fs.writeFileSync(path.join(contents, 'Info.plist'),
      '<plist version="1.0"><dict><key>AppReleaseVersion</key><string>' + number + '</string></dict></plist>');
    fs.writeFileSync(path.join(folder, 'LICENSE'), '');
    const archive = path.join(folder, 'earbeat_darwin_arm64.tar.gz');
    ok(spawnSync('tar', ['-czf', archive, '-C', folder, 'Earbeat.app', 'LICENSE'], { env: { ...process.env, COPYFILE_DISABLE: '1' } }));
    fs.writeFileSync(archive + '.sha256', createHash('sha256').update(fs.readFileSync(archive)).digest('hex') + '\n');
    return { CLI_VERSION: number, CLI_DOWNLOAD_BASE: 'file://' + folder };
  };
  const command = path.join(home, '.local/bin/earbeat');
  ok(run(['install'], publish('0.1.0')));
  assert.equal(version(command), 'earbeat 0.1.0');

  // The signal arrives right after the installed app was moved aside.
  const interrupting = path.join(base, 'interrupting');
  stub('mv', '/bin/mv "$@" || exit\ncase "$2" in */previous.app) kill -TERM "$PPID" ;; esac\n', interrupting);
  const next = { ...publish('0.2.0'), CLI_UPGRADE_TARGET: path.join(home, 'Applications/Earbeat.app/Contents/Helpers/earbeat') };
  const interrupted = run(['upgrade'], { ...next, PATH: [interrupting, bin, '/usr/bin', '/bin', '/usr/sbin', '/sbin'].join(':') });
  assert.deepEqual(fs.readdirSync(path.join(home, 'Applications')), ['Earbeat.app'], 'the installed app must survive');
  assert.notEqual(interrupted.status, 0);
  assert.equal(version(command), 'earbeat 0.1.0');

  ok(run(['upgrade'], next));
  assert.equal(version(command), 'earbeat 0.2.0');
});

test('the Linux command is installed and upgraded in place', (t) => {
  const { home, stub, run } = setup(t);
  stub('uname', 'echo Linux\n');
  // Chooses the folder the way cargo-dist's installer does: the INSTALL_DIR settings win, and add bin/.
  stub('curl', `while [ "$1" != -o ]; do shift; done
cat >"$2" <<'END'
if [ -n "\${EARBEAT_INSTALL_DIR:-}" ]; then to=$EARBEAT_INSTALL_DIR/bin
elif [ -n "\${CARGO_DIST_FORCE_INSTALL_DIR:-}" ]; then to=$CARGO_DIST_FORCE_INSTALL_DIR/bin
else to=\${EARBEAT_UNMANAGED_INSTALL:-$HOME/.cargo/bin}; fi
mkdir -p "$to"
printf '#!/bin/sh\\necho "earbeat %s"\\n' "$NEW" >"$to/earbeat"
chmod 755 "$to/earbeat"
END
`);
  const folder = path.join(home, '.local/bin');
  const command = path.join(folder, 'earbeat');
  const elsewhere = path.join(home, 'elsewhere');
  const settings = { EARBEAT_INSTALL_DIR: elsewhere, CARGO_DIST_FORCE_INSTALL_DIR: elsewhere };
  const first = run(['install'], { NEW: '0.1.0', ...settings });
  ok(first);
  assert.ok(first.stdout.includes('Add ' + folder + ' to your PATH'), first.stdout);
  assert.equal(version(command), 'earbeat 0.1.0');

  // What the first version of this script left behind, next to a file of the user's
  for (const name of ['earbeat', 'other']) stub(name, '', path.join(folder, 'bin'));
  ok(run(['upgrade'], { NEW: '0.2.0', CLI_UPGRADE_TARGET: command, ...settings }));
  assert.equal(version(command), 'earbeat 0.2.0');
  assert.deepEqual(fs.readdirSync(path.join(folder, 'bin')), ['other'], 'only the stray copy may be removed');
  assert.equal(fs.existsSync(elsewhere), false);

  // In a folder of the user's choice, bin/earbeat can be something else.
  const chosen = path.join(home, 'my tools');
  stub('earbeat', 'echo theirs\n', path.join(chosen, 'bin'));
  ok(run(['install'], { NEW: '0.1.0', CLI_INSTALL_DIR: chosen }));
  ok(run(['upgrade'], { NEW: '0.2.0', CLI_UPGRADE_TARGET: path.join(chosen, 'earbeat') }));
  assert.equal(version(path.join(chosen, 'earbeat')), 'earbeat 0.2.0');
  assert.equal(version(path.join(chosen, 'bin/earbeat')), 'theirs');
});
