# 架构

DLV 采用单仓库分层架构：React renderer 负责界面，通过 Electron preload 暴露的窄接口向主进程发送意图；Electron main 负责桌面生命周期、原生对话框、托盘、通知与 sidecar 管理；Rust GNU sidecar 通过 stdio JSON-RPC 提供下载能力，`dlv-core` 负责全部下载状态、网络和磁盘 I/O。

## 约束

1. Rust 内核是任务状态的唯一事实来源。
2. UI 只发送意图并消费快照，不直接修改持久化状态。
3. Renderer 不直接访问 Node API、文件系统、子进程或原始 IPC channel。
4. Electron main 只通过固定协议启动和调用项目自带的 sidecar。
5. BitTorrent 第三方类型不得越过 `bittorrent` 适配层。
6. 所有目标路径必须经过原生目录授权与 Rust 安全存储模块。
7. 下载始终先写入临时文件，校验后原子完成化。
