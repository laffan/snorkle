#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import {
  existsSync, globSync, mkdtempSync, readFileSync, readdirSync, rmSync,
  statSync, writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { setTimeout as delay } from "node:timers/promises";
import { parseArgs } from "node:util";

const help = `Usage: pnpm deploy:ipad [--device NAME_OR_UDID] [--ipa PATH] [--dry-run]
                       [--release] [--without-web-browser] [--sync-icons]

Build Snorkle and install it on a paired physical iPad over Wi-Fi.
Run from the project root on macOS with Xcode and Node.js 24+.
Builds ask you to confirm the default-browser entitlement, which needs Apple's approval.

  --device               Select by exact name, UDID or CoreDevice ID (default IPAD_DEVICE)
  --ipa                  Use an existing signed Snorkle IPA instead of building
  --dry-run              Check the signed app and device connection without installing
  --release              Build in release mode (default: debug, with Web Inspector)
  --without-web-browser  Build without the default-browser entitlement (no confirmation)
  --sync-icons           Use matching src-tauri/icons/ios PNGs during the build
  -h, --help             Show this help`;

function run(tool, args, stdio = "pipe") {
  const result = spawnSync(tool, args, {
    stdio,
    encoding: "utf8",
    maxBuffer: 32 * 1024 * 1024,
  });
  if (result.error) throw result.error;
  if (result.status !== 0) {
    const detail = [result.stdout, result.stderr].filter(Boolean).join("\n").trim();
    throw new Error(`${tool} failed (${result.signal ?? result.status})\n${detail}`);
  }
  return result.stdout;
}

const apple = "src-tauri/gen/apple";

// The generated asset catalog can outlive a change to the project's iOS icons.
function syncIcons(originals) {
  const source = "src-tauri/icons/ios";
  const catalog = join(apple, "Assets.xcassets/AppIcon.appiconset");
  if (!existsSync(source) || !existsSync(catalog)) return;
  for (const file of readdirSync(source)) {
    const target = join(catalog, file);
    if (!file.endsWith(".png") || !existsSync(target)) continue;
    const previous = readFileSync(target);
    const icon = readFileSync(join(source, file));
    if (previous.equals(icon)) continue;
    originals.set(target, previous);
    writeFileSync(target, icon);
  }
}

const projectID = () => JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8")).identifier;

// Signing fails with this entitlement until Apple approves it for the bundle ID.
async function confirmWebBrowser() {
  console.log(`This build requests the default-browser entitlement (com.apple.developer.web-browser).
Signing fails unless Apple has approved it for ${projectID()}.

To build without it (Snorkle can't be the default browser, no Service Workers):
  pnpm deploy:ipad --without-web-browser
`);
  const prompt = createInterface({ input: process.stdin, output: process.stdout });
  const answer = await new Promise(done => {
    // Ctrl-C, Ctrl-D or a closed stdin counts as no.
    prompt.once("close", () => done(""));
    prompt.question("Build with the entitlement? [y/N] ", done);
  });
  prompt.close();
  if (!/^y(es)?$/i.test(answer.trim())) {
    throw new Error("\nCancelled before building. Add --without-web-browser to build without the entitlement.");
  }
}

async function build(options) {
  if (!existsSync(join(apple, "project.yml"))) {
    throw new Error("Initialize iOS first with pnpm tauri ios init from the Snorkle project root.");
  }
  if (!options["without-web-browser"]) await confirmWebBrowser();
  const before = artifacts();
  const originals = new Map();
  try {
    if (options["sync-icons"]) syncIcons(originals);
    const entitlements = ["scripts/ios-entitlements.sh"];
    if (options["without-web-browser"]) entitlements.push("--without-web-browser");
    run("sh", entitlements, "inherit");
    console.log("Building the signed Snorkle IPA …");
    const args = ["tauri", "ios", "build", "--ci", "--target", "aarch64", "--export-method", "debugging"];
    if (!options.release) args.push("--debug");
    run("pnpm", args, "inherit");
  } finally {
    for (const [target, previous] of originals) writeFileSync(target, previous);
  }

  const fresh = [...artifacts()].filter(([file, stamp]) => before.get(file) !== stamp);
  if (fresh.length !== 1) {
    throw new Error(`Expected one new IPA under ${apple}/build, found ${fresh.length}. Select it with --ipa PATH.`);
  }
  return fresh[0][0];
}

function artifacts() {
  return new Map(globSync(`${apple}/build/**/*.ipa`).map(file => {
    const { ino, mtimeNs, ctimeNs } = statSync(file, { bigint: true });
    return [file, `${ino}:${mtimeNs}:${ctimeNs}`];
  }));
}

function selectIPad(devices, selector) {
  const candidates = [];
  for (const device of devices) {
    // Support both the current and legacy Xcode JSON schemas.
    const hw = device.properties?.hardware ?? device.hardwareProperties;
    const link = device.properties?.connection ?? device.connectionProperties;
    const name = device.properties?.state?.name ?? device.deviceProperties?.name;
    if ((hw?.productFamily ?? hw?.deviceType) !== "iPad" || !hw.udid) continue;
    if ((hw.fidelity ?? hw.reality) !== "physical") continue;
    if (link?.transportType !== "localNetwork" || link.pairingState !== "paired") continue;
    // A reachable Wi-Fi device can have an idle ("disconnected") tunnel.
    if ((link.state ?? link.tunnelState) === "unavailable") continue;
    if (selector && ![name, hw.udid, device.identifier].some(
      value => value?.toLowerCase() === selector.toLowerCase(),
    )) continue;
    candidates.push({ name: name || "iPad", udid: hw.udid });
  }
  if (!candidates.length) {
    throw new Error(`No paired Wi-Fi iPad found${selector ? ` matching "${selector}"` : ""}. Unlock the iPad, check Wi-Fi and pairing in Xcode, then retry.`);
  }
  if (candidates.length > 1) {
    const choices = candidates.map(d => `  ${d.name}  --device ${d.udid}`);
    throw new Error(["Multiple iPads found. Choose one by UDID.", ...choices].join("\n"));
  }
  return candidates[0];
}

function unpack(ipa, dir, udid) {
  console.log(`Checking ${ipa}`);
  run("ditto", ["-x", "-k", resolve(ipa), dir]);
  const payload = join(dir, "Payload");
  const apps = readdirSync(payload, { withFileTypes: true })
    .filter(entry => entry.isDirectory() && entry.name.endsWith(".app"));
  if (apps.length !== 1) throw new Error("Expected one top-level .app in the IPA's Payload folder.");
  const app = join(payload, apps[0].name);
  run("codesign", ["--verify", "--deep", "--strict", app]);
  const info = join(app, "Info.plist");
  const read = key => run("plutil", ["-extract", key, "raw", "-o", "-", info]).trim();
  const bundleID = read("CFBundleIdentifier");
  const expectedID = projectID();
  if (bundleID !== expectedID) throw new Error(`Expected ${expectedID} in the IPA, found ${bundleID}.`);
  run("sh", ["scripts/ios-check-app.sh", app], "inherit");
  const version = read("CFBundleVersion");
  const profile = run("security", ["cms", "-D", "-i", join(app, "embedded.mobileprovision")]);
  // Development profiles list UDIDs. Enterprise profiles can allow every device.
  function field(key, format) {
    const result = spawnSync("plutil", ["-extract", key, format, "-o", "-", "-"],
      { input: profile, encoding: "utf8" });
    if (result.error) throw result.error;
    return result.status === 0 ? result.stdout.trim() : undefined;
  }
  const devices = JSON.parse(field("ProvisionedDevices", "json") ?? "[]");
  if (!devices.includes(udid) && field("ProvisionsAllDevices", "raw") !== "true") {
    throw new Error("This IPA isn't provisioned for the selected iPad. Check the device and development signing team in Xcode.");
  }
  return { app, bundleID, version };
}

async function deploy(options, dir) {
  // Use a JSON file so Xcode's progress text cannot corrupt the result.
  function devicectl(args, timeout = 20) {
    const output = join(dir, "result.json");
    rmSync(output, { force: true });
    run("xcrun", ["devicectl", ...args, "--timeout", String(timeout), "--json-output", output]);
    return JSON.parse(readFileSync(output, "utf8")).result;
  }

  const ipa = options.ipa ?? await build(options);
  const { name, udid } = selectIPad(
    devicectl(["list", "devices"]).devices,
    options.device ?? process.env.IPAD_DEVICE,
  );
  console.log(`Target: ${name} (${udid}) over Wi-Fi`);
  const { app, bundleID, version } = unpack(ipa, join(dir, "unpacked"), udid);
  async function installedApp() {
    const query = () => devicectl([
      "device", "info", "apps", "--device", udid, "--bundle-id", bundleID,
    ]).apps.find(entry => entry.bundleIdentifier === bundleID);
    try {
      return query();
    } catch (error) {
      if (!/connection reset by peer/i.test(error.message)) throw error;
      console.warn(`Wi-Fi connection to ${name} reset. Reconnecting …`);
      await delay(1000);
      return query();
    }
  }

  // Query the device to open the wireless tunnel before attempting an install.
  await installedApp();
  if (options["dry-run"]) {
    console.log(`Ready to install ${bundleID} (build ${version}) on ${name}. Dry run only.`);
    return;
  }
  console.log(`Installing ${bundleID} (build ${version}) …`);
  const result = devicectl(["device", "install", "app", "--device", udid, app], 120);
  const receipt = result.installedApplications?.find(entry => entry.bundleID === bundleID);
  const installed = await installedApp();
  if (!receipt || !installed || installed.bundleVersion !== version ||
      (receipt.installationURL && installed.url !== receipt.installationURL)) {
    throw new Error("Xcode completed the install but the iPad did not confirm the expected app bundle.");
  }
  console.log(`Verified ${bundleID} (build ${version}) on ${name}.`);
}

try {
  const { values } = parseArgs({
    options: {
      help: { type: "boolean", short: "h" },
      device: { type: "string" },
      ipa: { type: "string" },
      "dry-run": { type: "boolean" },
      "sync-icons": { type: "boolean" },
      "without-web-browser": { type: "boolean" },
      release: { type: "boolean" },
    },
  });
  if (values.help) {
    console.log(help);
  } else {
    if (values.device !== undefined && !values.device.trim()) {
      throw new Error("Supply a name or UDID with --device.");
    }
    if (values.ipa !== undefined && !statSync(values.ipa).isFile()) {
      throw new Error("Supply a signed IPA file with --ipa.");
    }
    const dir = mkdtempSync(join(tmpdir(), "deploy-ipad-"));
    try {
      await deploy(values, dir);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  }
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
