// Windows acceptance test. Run with Node 22+ against an isolated writable GUI
// installation containing pcktool.exe next to pcktool-gui.exe.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { copyFile, mkdir, mkdtemp, readFile, writeFile, unlink } from "node:fs/promises";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { basename, dirname, join, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const appPath = resolve(process.argv[2] || "pcktool-gui.exe");
const install = dirname(appPath);
const cliPath = join(install, "pcktool.exe");
const scratch = await mkdtemp(join(tmpdir(), "pck0-profile-run-"));
const profile = "acceptance-" + randomUUID();
const profilePath = join(install, "docs", "profiles", profile + ".json");
const keysFile = profile + "-keys.json";
const keysPath = join(install, "docs", "profiles", keysFile);
const hash = (bytes) => createHash("sha256").update(bytes).digest("hex");
const started = performance.now();
const log = { scratch, install, profile, revisions: [] };
let app, ws, ownProfile = false, ownKeys = false;

function cli(...args) {
  return execFileSync(cliPath, args, { cwd: scratch, encoding: "utf8", windowsHide: true,
    stdio: ["ignore", "pipe", "pipe"] });
}

async function until(get, label) {
  let error;
  for (let i = 0; i < 120; i++) {
    try { const result = await get(); if (result) return result; } catch (e) { error = e; }
    await sleep(250);
  }
  throw new Error("Timed out waiting for " + label, { cause: error });
}

async function fixture(flag, key) {
  const name = "revision-" + flag + ".txt";
  const bytes = Buffer.from("Runtime profile revision " + flag + "\n");
  const dir = join(scratch, "source-" + flag);
  const path = join(scratch, "archive-" + flag + ".arc");
  await mkdir(dir);
  await writeFile(join(dir, name), bytes);
  cli("pack", dir, path, "--deterministic");
  const packed = await readFile(path);
  const tableEnd = packed.readUInt32LE(14);
  packed.writeUInt32LE(0x730000 + flag, 6);
  for (let i = 19; i < tableEnd; i++) packed[i] ^= key[(i - 19) % key.length];
  await writeFile(path, packed);
  const json = { schema_version: 1, id: profile, extensions: ["arc"],
    index_layout: { flag_mask: 0xffff, key_id_mask: 0xffff0000 },
    index_variants: [{ flag: 0, codec: "plain" },
      { flag, codec: "xor-repeat", keys_file: keysFile }] };
  return { flag, name, bytes, path, json, keys: { "0073": key.toString("hex") } };
}

// Drive the installed WebView through loopback CDP. External browser traffic is
// sent to a closed local proxy; the application's internal IPC stays reachable.
async function connect() {
  const server = createServer();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const port = server.address().port;
  await new Promise((ok) => server.close(ok));
  const debugUrl = "http://127.0.0.1:" + port;
  app = spawn(appPath, [], { cwd: scratch, windowsHide: true, stdio: "ignore",
    env: { ...process.env, WEBVIEW2_USER_DATA_FOLDER: join(scratch, "webview"),
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-address=127.0.0.1 --remote-debugging-port=" + port
        + " --disable-background-networking --proxy-server=http://127.0.0.1:9 --proxy-bypass-list=tauri.localhost;ipc.localhost" } });
  app.on("error", (e) => console.error("Workbench startup:", e.message));
  const page = await until(async () => (await (await fetch(debugUrl + "/json/list")).json())
    .find((p) => p.type === "page" && p.url.includes("tauri.localhost")), "installed WebView");
  log.page = page.url;
  ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((ok, reject) => { ws.onopen = ok; ws.onerror = reject; });
  let nextId = 0;
  const pending = new Map();
  ws.addEventListener("close", () => {
    for (const { reject } of pending.values()) reject(new Error("Installed WebView disconnected"));
    pending.clear();
  });
  ws.onmessage = ({ data }) => {
    const reply = JSON.parse(data);
    if (!reply.id || !pending.has(reply.id)) return;
    const { ok, reject } = pending.get(reply.id);
    pending.delete(reply.id);
    if (reply.error) reject(new Error(reply.error.message)); else ok(reply.result);
  };
  return async (expression) => {
    if (ws.readyState !== WebSocket.OPEN) throw new Error("Installed WebView disconnected");
    const result = await new Promise((ok, reject) => {
      const id = ++nextId;
      pending.set(id, { ok, reject });
      ws.send(JSON.stringify({ id, method: "Runtime.evaluate", params: {
        expression, returnByValue: true, awaitPromise: true, timeout: 10000 } }));
    });
    if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description || result.exceptionDetails.exception?.value || result.exceptionDetails.text);
    return result.result.value;
  };
}

try {
  assert.equal(basename(appPath).toLowerCase(), "pcktool-gui.exe");
  log.hashes = { cli: hash(await readFile(cliPath)), gui: hash(await readFile(appPath)) };
  const a = await fixture(7, Buffer.from("f0aa3c", "hex"));
  const b = await fixture(9, Buffer.from("b17a", "hex"));
  await writeFile(profilePath, "\uFEFF" + JSON.stringify(a.json), { flag: "wx" });
  ownProfile = true;
  await writeFile(keysPath, JSON.stringify(a.keys), { flag: "wx" });
  ownKeys = true;
  const evaluate = await connect();
  const invoke = (cmd, params) => evaluate("window.__TAURI_INTERNALS__.invoke(" + JSON.stringify(cmd) + "," + JSON.stringify(params) + ")");
  // Paths are chosen through native dialogs in the UI, so the test calls the
  // same commands the UI uses, inside the running GUI process.
  await until(() => evaluate('!!document.querySelector(".toolbar")'), "main window");
  const initial = await invoke("list_profiles", {});
  assert(initial.includes("9yin") && initial.includes(profile), "Installed profile catalog");
  assert(!initial.includes(profile + "-keys"), "Key table listed as a selectable profile");
  log.guiPid = app.pid;
  const elapsed = () => Math.round(performance.now() - started);
  for (const [current, other] of [[a, b], [b, a]]) {
    const t = elapsed();
    if (current === b) {
      await writeFile(profilePath, JSON.stringify(b.json));
      await writeFile(keysPath, JSON.stringify(b.keys));
    }
    const snapshot = join(scratch, "profile-" + current.flag);
    await mkdir(snapshot);
    await copyFile(profilePath, join(snapshot, basename(profilePath)));
    await copyFile(keysPath, join(snapshot, keysFile));
    const args = { profile, encoding: "utf-8", path: current.path };
    const cliPrefix = ["--profile", profile, "--encoding", "utf-8"];
    const expectedError = new RegExp("index flag " + other.flag);
    assert.throws(() => cli(...cliPrefix, "info", other.path), expectedError);
    await assert.rejects(() => invoke("inspect_archive", { ...args, path: other.path }), expectedError);
    assert.match(cli(...cliPrefix, "info", current.path), /Files:\s*1/i);
    assert.equal(JSON.parse(cli(...cliPrefix, "list", current.path, "--json"))[0].path, current.name);
    assert.equal(JSON.parse(cli(...cliPrefix, "verify", current.path, "--json")).entries_decompressed, 1);
    const cliDir = join(scratch, "cli-" + current.flag);
    assert.equal(JSON.parse(cli(...cliPrefix, "extract", current.path, cliDir, "--jobs", "2", "--json")).files_extracted, 1);
    assert.equal((await invoke("inspect_archive", args)).fileCount, 1);
    const guiList = await invoke("list_folder", { ...args, folder: "", query: current.name, offset: 0, limit: 5 });
    assert.equal(guiList.items[0].path, current.name);
    assert.equal((await invoke("verify_archive", args)).valid, true);
    const guiDir = join(scratch, "gui-" + current.flag);
    const report = await invoke("extract_archive", { ...args, outputDirectory: guiDir, jobs: 2 });
    assert.equal(report.files_extracted, 1);
    assert.deepEqual(report.errors, []);
    const guiFile = join(guiDir, current.name);
    assert.deepEqual(await readFile(guiFile), current.bytes);
    assert.deepEqual(await readFile(join(cliDir, current.name)), current.bytes);
    log.revisions.push({ flag: current.flag, rejected: other.flag, file: current.name,
      sha256: hash(await readFile(guiFile)), duration_ms: elapsed() - t });
  }
  const batchRoot = join(scratch, "batch-input");
  const batchOutput = join(scratch, "batch-output");
  await mkdir(join(batchRoot, "nested"), { recursive: true });
  await copyFile(a.path, join(batchRoot, "old.arc"));
  await copyFile(b.path, join(batchRoot, "nested", "current.arc"));
  const batch = await invoke("extract_archive", {
    profile, encoding: "utf-8", path: batchRoot, outputDirectory: batchOutput, batch: true, jobs: 2,
  });
  assert.equal(batch.errors.length, 1);
  const error = batch.errors[0];
  assert.match(error, /old\.arc.*index flag 7/i);
  assert.deepEqual(await readFile(join(batchOutput, "nested", "current.arc", b.name)), b.bytes);
  log.batch = { files_extracted: 1, isolated_errors: 1, error };
  assert.equal(log.hashes.gui, hash(await readFile(appPath)));
  assert.equal(log.hashes.cli, hash(await readFile(cliPath)));
  log.total_ms = elapsed();
  await writeFile(join(scratch, "result.json"), JSON.stringify(log, null, 2));
  console.log(JSON.stringify(log, null, 2));
} catch (error) {
  console.error("Evidence directory:", scratch);
  throw error;
} finally {
  ws?.close();
  app?.kill();
  if (ownProfile) await unlink(profilePath);
  if (ownKeys) await unlink(keysPath);
}
