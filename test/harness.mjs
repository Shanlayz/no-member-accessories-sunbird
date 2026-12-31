// Run the packaged WASM inside the pinned Sunbird runtime. Sunbird's test
// crates supply their own dependencies; leave the checkout as we found it.
import { execFileSync } from "node:child_process";
import { constants, copyFileSync, unlinkSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const test = dirname(fileURLToPath(import.meta.url));
const plugin = join(test, "..", "no-member-accessories-lite");
if (!process.env.SUNBIRD_ROOT) throw new Error("Set SUNBIRD_ROOT to the Sunbird v0.9.0 checkout");
const cwd = resolve(process.env.SUNBIRD_ROOT);
const target = resolve(process.env.CARGO_TARGET_DIR || join(cwd, "target"));
const windows = process.platform === "win32";
const events = resolve(process.env.SUNBIRD_EVENTS || join(test, "events"));
const env = {
   ...process.env,
   CARGO_TARGET_DIR: target,
   CARGO_PROFILE_RELEASE_LTO: "false",
   CARGO_PROFILE_RELEASE_CODEGEN_UNITS: "16",
   SUNBIRD_STAND_IN: join(target, "release", windows ? "stand_in.dll" : "libstand_in.so"),
   SUNBIRD_EVENTS: events,
   SUNBIRD_PLUGINS: join(plugin, "dist"),
   ACCESSORIES_THEME: join(plugin, "accessories.theme.css"),
};
const run = (tool, ...args) => execFileSync(tool, args, { cwd, env, stdio: "inherit" });

function check(directory, crate, name) {
   const dest = join(cwd, "crates", directory, "tests", `${name}.rs`);
   copyFileSync(join(test, `${name}.rs`), dest, constants.COPYFILE_EXCL);
   try {
      run("cargo", "test", "--release", "--locked", "-p", crate, "--test", name, "--", "--nocapture", "--test-threads=1");
   } finally {
      unlinkSync(dest);
   }
}

check("themes", "phoenix-themes", "theme_import");
run("cargo", "build", "--release", "--locked", "-p", "stand-in", "-p", "plugin-harness");
run(join(target, "release", windows ? "plugin-harness.exe" : "plugin-harness"),
   env.SUNBIRD_STAND_IN, join(events, "windows.events"), env.SUNBIRD_PLUGINS, "windows");
check("plugin-harness", "plugin-harness", "accessories_lite");
check("plugin-harness", "plugin-harness", "accessories_refresh");
