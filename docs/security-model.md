# 安全模型

- 仅支持 HTTP/HTTPS、`.torrent` 与 Magnet。
- 下载目录必须由用户通过原生目录选择器批准。
- 拒绝路径穿越、Windows 保留设备名、绝对路径和覆盖已有文件。
- 生产网络策略默认阻止 loopback、私网、link-local、multicast 和保留地址。
- 日志不得包含完整 URL 查询参数、Magnet、认证头、用户绝对路径或完整 peer IP。
- 外部协议唤起只创建待确认草稿，不自动开始下载。
