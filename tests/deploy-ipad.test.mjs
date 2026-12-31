import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { describe, test } from "node:test";

const script = resolve("scripts/deploy-ipad.mjs");
const buildDir = "src-tauri/gen/apple/build/arm64";
const catalog = "src-tauri/gen/apple/Assets.xcassets/AppIcon.appiconset";
const ipa = [ "--ipa", "App One.ipa" ];
const ipad = {
  properties: {
    state: { name: "Studio Tablet" },
    hardware: { productFamily: "iPad", fidelity: "physical", udid: "WIFI" },
    connection: { pairingState: "paired", transportType: "localNetwork", state: "disconnected" },
  },
};
const second = {
  hardwareProperties: { deviceType: "iPad", reality: "physical", udid: "SECOND" },
  connectionProperties: { pairingState: "paired", transportType: "localNetwork" },
  deviceProperties: { name: "Second Tablet" },
};

// Only the temporary stand-ins are on PATH. Tests cannot call Xcode or install an app.
function fixture(t) {
  const root = mkdtempSync(join(tmpdir(), "mock ipad "));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const path = file => join(root, file);
  const tool = (name, body) => writeFileSync(path(name), "#!/bin/sh\nset -eu\n" + body, { mode: 0o755 });
  for (const dir of [buildDir, catalog, "src-tauri/icons/ios"]) mkdirSync(path(dir), { recursive: true });
  writeFileSync(path("src-tauri/gen/apple/project.yml"), "");
  writeFileSync(path(catalog + "/icon.png"), "original");
  writeFileSync(path("src-tauri/icons/ios/icon.png"), "updated");
  writeFileSync(path(buildDir + "/stale.ipa"), "");
  writeFileSync(path("App One.ipa"), "");
  writeFileSync(path("src-tauri/tauri.conf.json"), JSON.stringify({ identifier: "com.example.demo" }));
  tool("sh", `case "$1" in
    scripts/ios-entitlements.sh) shift; echo "$*" > entitlements ;;
    scripts/ios-check-app.sh) [ -d "$2" ]; echo checked > checked ;;
    *) exit 1 ;;
  esac`);
  tool("pnpm", `[ -e entitlements ]
    echo "$*" > build-args
    /bin/cat ${catalog}/icon.png > built-icon
    : > "${buildDir}/New App.ipa"`);
  tool("ditto", 'echo "$3" > extracted; /bin/mkdir -p "$4/Payload/Example App.app"');
  tool("codesign", "exit 0");
  tool("security", "echo profile");
  tool("plutil", `profile=""
  [ "$6" != - ] || profile=$(/bin/cat)
  case "$2" in
    CFBundleIdentifier) echo com.example.demo ;;
    CFBundleVersion) echo 42 ;;
    ProvisionedDevices) [ "$profile" = profile ] && echo '["WIFI","SECOND"]' || echo '[]' ;;
    *) exit 1 ;;
  esac`);
  tool("xcrun", `for output do :; done
    case "$2 $3" in
      "list devices") echo "$DEVICES" > "$output" ;;
      "device info")
        [ "$8" = "com.example.demo" ]
        if [ -f reset-connection-once ]; then
          /bin/rm reset-connection-once
          echo "Connection reset by peer" >&2
          exit 1
        fi
        echo "$APPS" > "$output" ;;
      "device install")
        [ -d "$7" ]
        echo "$6" > installed
        echo '{"result":{"installedApplications":[{"bundleID":"com.example.demo","installationURL":"new"}]}}' > "$output" ;;
      *) exit 1 ;;
    esac`);
  function run(args = [], devices = [ipad], url = "new", input = "") {
    const apps = [{ bundleIdentifier: "com.example.demo", bundleVersion: "42", url }];
    return spawnSync(process.execPath, [script, ...args], {
      cwd: root, encoding: "utf8", input, env: {
        PATH: root, TMPDIR: root,
        DEVICES: JSON.stringify({ result: { devices } }),
        APPS: JSON.stringify({ result: { apps } }),
      },
    });
  }
  return { run, tool, path, read: file => readFileSync(path(file), "utf8").trim() };
}

describe("iPad deployment CLI", { skip: process.platform === "win32" }, () => {
  test("builds a fresh IPA, uses temporary icons, and verifies the Wi-Fi install", t => {
    const f = fixture(t);
    const other = (hardware, connection) => ({ properties: {
      hardware: { ...ipad.properties.hardware, ...hardware },
      connection: { ...ipad.properties.connection, ...connection },
    } });
    const result = f.run(["--sync-icons"], [
      other({ productFamily: "iPhone" }), other({ fidelity: "simulated" }),
      other({}, { transportType: "wired" }), other({}, { pairingState: "unpaired" }), ipad,
    ], "new", "y\n");
    assert.equal(result.status, 0, result.stderr);
    assert.match(result.stdout, /Verified com.example.demo/);
    assert.match(f.read("extracted"), /New App\.ipa$/);
    assert.equal(f.read("installed"), "WIFI");
    assert.equal(f.read("built-icon"), "updated");
    assert.equal(f.read("checked"), "checked");
    assert.equal(f.read("entitlements"), "");
    assert.equal(f.read("build-args"), "tauri ios build --ci --target aarch64 --export-method debugging --debug");
    assert.equal(f.read(catalog + "/icon.png"), "original");
  });

  test("supports release builds without the default-browser entitlement", t => {
    const f = fixture(t);
    const result = f.run(["--release", "--without-web-browser", "--dry-run"]);
    assert.equal(result.status, 0, result.stderr);
    assert.doesNotMatch(result.stdout, /\[y\/N\]/);
    assert.equal(f.read("entitlements"), "--without-web-browser");
    assert.equal(f.read("build-args"), "tauri ios build --ci --target aarch64 --export-method debugging");
  });

  test("builds with the default-browser entitlement only after confirmation", t => {
    const f = fixture(t);
    for (const input of ["", "\n", "n\n", "yep\n"]) {
      const result = f.run(["--sync-icons"], [ipad], "new", input);
      assert.equal(result.status, 1, JSON.stringify(input));
      assert.match(result.stdout, /com\.apple\.developer\.web-browser[^]*com\.example\.demo/);
      assert.match(result.stdout, /pnpm deploy:ipad --without-web-browser[^]*\[y\/N\]/);
      assert.match(result.stderr, /Cancelled before building/);
      assert.equal(existsSync(f.path("entitlements")), false);
      assert.equal(existsSync(f.path("build-args")), false);
    }
    const result = f.run(["--dry-run"], [ipad], "new", "YES\n");
    assert.equal(result.status, 0, result.stderr);
    assert.equal(f.read("entitlements"), "");
  });

  test("requires an unambiguous iPad and respects an explicit selector", t => {
    const f = fixture(t);
    assert.match(f.run(ipa, []).stderr, /No paired/);
    assert.match(f.run(ipa, [ipad, second]).stderr, /Multiple iPads/);
    assert.match(f.run([...ipa, "--device", "missing"]).stderr, /No paired/);
    assert.equal(existsSync(f.path("installed")), false);
    const result = f.run([...ipa, "--device", "Second Tablet"], [ipad, second]);
    assert.equal(result.status, 0, result.stderr);
    assert.equal(f.read("installed"), "SECOND");
  });

  test("dry-run with an existing IPA skips build and installation", t => {
    const f = fixture(t);
    const result = f.run([...ipa, "--dry-run"]);
    assert.equal(result.status, 0, result.stderr);
    assert.doesNotMatch(result.stdout, /\[y\/N\]/);
    assert.match(f.read("extracted"), /App One\.ipa$/);
    assert.equal(existsSync(f.path("built-icon")), false);
    assert.equal(existsSync(f.path("installed")), false);
  });

  test("reconnects after a Wi-Fi reset during the preinstall check", t => {
    const f = fixture(t);
    writeFileSync(f.path("reset-connection-once"), "");
    const result = f.run(ipa);
    assert.equal(result.status, 0, result.stderr);
    assert.match(result.stderr, /Reconnecting/);
    assert.equal(f.read("installed"), "WIFI");
  });

  test("never uses a stale export after a missing or failed build", t => {
    const f = fixture(t);
    f.tool("pnpm", "exit 0");
    assert.match(f.run([], [ipad], "new", "y\n").stderr, /one new IPA/);
    f.tool("pnpm", "exit 1");
    assert.match(f.run(["--sync-icons"], [ipad], "new", "y\n").stderr, /pnpm failed/);
    assert.equal(f.read(catalog + "/icon.png"), "original");
    assert.equal(existsSync(f.path("installed")), false);
  });

  test("rejects an invalid signature or a profile for another device", t => {
    const f = fixture(t);
    f.tool("codesign", "exit 1");
    assert.match(f.run(ipa).stderr, /codesign failed/);
    f.tool("codesign", "exit 0");
    f.tool("security", "echo invalid-profile");
    assert.match(f.run(ipa).stderr, /isn't provisioned/);
    assert.equal(existsSync(f.path("installed")), false);
  });

  test("rejects the wrong bundle or a failed Snorkle app check before installation", t => {
    const f = fixture(t);
    const config = f.path("src-tauri/tauri.conf.json");
    writeFileSync(config, JSON.stringify({ identifier: "com.example.other" }));
    assert.match(f.run(ipa).stderr, /Expected com.example.other in the IPA/);
    writeFileSync(config, JSON.stringify({ identifier: "com.example.demo" }));
    f.tool("sh", "exit 1");
    assert.match(f.run(ipa).stderr, /sh failed/);
    assert.equal(existsSync(f.path("installed")), false);
  });

  test("does not claim success when the iPad still reports the previous install", t => {
    const f = fixture(t);
    const result = f.run(ipa, [ipad], "old");
    assert.equal(result.status, 1);
    assert.match(result.stderr, /did not confirm/);
  });
});
