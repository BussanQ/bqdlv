import { existsSync } from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const desktopDir = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const workspaceDir = path.resolve(desktopDir, "../..");
const rustHome = process.env.DLV_RUST_GNU_HOME || "D:\\Dev\\program\\rust-1.97.0-x86_64-pc-windows-gnu-installed";
const toolchainBin = path.join(rustHome, "bin");
const cargo = path.join(toolchainBin, "cargo.exe");
const mingwBin = path.join(
  rustHome,
  "lib",
  "rustlib",
  "x86_64-pc-windows-gnu",
  "bin",
  "self-contained",
);
const msysRoot = process.env.DLV_MSYS2_HOME || "D:\\Dev\\program\\msys64";
const externalMingwBin = process.env.DLV_MINGW_BIN || path.join(msysRoot, "mingw64", "bin");
const msysUsrBin = path.join(msysRoot, "usr", "bin");
const gcc = path.join(externalMingwBin, "gcc.exe");
const ar = path.join(externalMingwBin, "ar.exe");
const dlltool = path.join(externalMingwBin, "dlltool.exe");

for (const required of [cargo, path.join(toolchainBin, "rustc.exe"), gcc, ar, dlltool]) {
  if (!existsSync(required)) throw new Error(`Rust GNU 工具链文件不存在：${required}`);
}

const environment = {
  ...process.env,
  PATH: [externalMingwBin, msysUsrBin, toolchainBin, mingwBin, process.env.PATH].filter(Boolean).join(path.delimiter),
  MSYSTEM: "MINGW64",
  MINGW_PREFIX: "/mingw64",
  MSYSTEM_PREFIX: "/mingw64",
  CHERE_INVOKING: "1",
  RUSTC: path.join(toolchainBin, "rustc.exe"),
  CC_x86_64_pc_windows_gnu: gcc,
  CXX_x86_64_pc_windows_gnu: gcc,
  AR_x86_64_pc_windows_gnu: ar,
  RUSTFLAGS: [
    process.env.RUSTFLAGS,
    "-C", `linker=${gcc}`,
    "-C", `dlltool=${dlltool}`,
    "-C", "link-self-contained=no",
    "-C", "target-feature=+crt-static",
  ].filter(Boolean).join(" "),
};

const result = spawnSync(
  cargo,
  ["build", "-p", "dlv-sidecar", "--release", "--target", "x86_64-pc-windows-gnu"],
  { cwd: workspaceDir, env: environment, stdio: "inherit", windowsHide: true },
);
if (result.error) throw result.error;
process.exit(result.status ?? 1);
