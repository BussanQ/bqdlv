# DLV

DLV 是一款面向 Windows 10/11 的本地桌面下载器，目标是提供可靠的 HTTP/HTTPS 多线程下载、断点续传和 BitTorrent/Magnet 能力。

## 当前阶段

当前交付版本为 `0.1.0-preview`。HTTP 主链路、任务控制台、Magnet/Torrent 元数据读取和选择性下载入口已接入；调度、限速、BT 持久身份、安装关联和长期稳定性验证仍在完善。首期不包含账号、云盘、资源搜索、会员加速或任何版权规避功能。请仅下载和分享你有权使用的内容。

## 技术栈

- Electron + React 19 + TypeScript
- Rust GNU sidecar + Tokio
- SQLite
- librqbit（隔离适配层）
- electron-builder（NSIS / portable）

Renderer 仅通过 Electron preload 的窄接口调用主进程；主进程通过 stdio JSON-RPC 管理 Rust sidecar。项目不使用 N-API、node-gyp 或原生 Node addon。

## Windows 构建环境

- Node.js 20+
- pnpm 10+
- Rust 1.97 GNU：`x86_64-pc-windows-gnu`
- MSYS2 MinGW64：GCC、binutils、NASM

本项目的 Windows 构建流程不依赖 Visual Studio、Visual Studio Build Tools、MSVC 或 Windows SDK。

本机默认工具链位置：

```text
D:\Dev\program\rust-1.97.0-x86_64-pc-windows-gnu-installed
D:\Dev\program\msys64\mingw64\bin
```

可通过 `DLV_RUST_GNU_HOME`、`DLV_MSYS2_HOME` 或 `DLV_MINGW_BIN` 覆盖。

## 命令

```bash
pnpm install
pnpm typecheck
pnpm build
pnpm package:win
```

项目 `.npmrc` 已配置国内 npm、Electron 和 electron-builder 二进制镜像。

## Windows 产物

```text
apps/desktop/release/DLV-0.1.0-preview-x64-nsis.exe
apps/desktop/release/DLV-0.1.0-preview-x64-portable.exe
apps/desktop/release/win-unpacked/DLV.exe
```

Rust sidecar 位于：

```text
target/x86_64-pc-windows-gnu/release/dlv-sidecar.exe
```

当前产物未配置 Authenticode 代码签名，Windows SmartScreen 可能显示未知发布者提示。
