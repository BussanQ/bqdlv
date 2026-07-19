# 任务状态机

`Draft → Probing/ResolvingMetadata → AwaitingFileSelection → Queued → Downloading → Verifying → Completed/Seeding`

运行态可进入 `Pausing → Paused`、`Interrupted`、`Failed` 或 `Removing → Removed`。所有迁移由任务服务校验；非法迁移返回领域错误。
