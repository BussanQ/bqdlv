import { useEffect, useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Activity,
  ArrowDownToLine,
  ArrowUpFromLine,
  CheckCircle2,
  CircleAlert,
  Download,
  FileDown,
  Gauge,
  HardDriveDownload,
  Link2,
  Magnet,
  MoreHorizontal,
  Pause,
  Play,
  Plus,
  Search,
  Settings,
  SlidersHorizontal,
  Trash2,
  X,
} from "lucide-react";
import {
  getBootstrap,
  pauseTask,
  removeTask,
  resumeTask,
  subscribeToTasks,
} from "./api/client";
import type { TaskState, TaskSummary } from "./api/types";
import { useUiStore, type Filter } from "./stores/uiStore";
import { AddDownloadDialog } from "./components/AddDownloadDialog";

const FILTERS: Array<{ id: Filter; label: string; icon: typeof Download }> = [
  { id: "all", label: "全部任务", icon: HardDriveDownload },
  { id: "downloading", label: "正在下载", icon: ArrowDownToLine },
  { id: "queued", label: "等待队列", icon: Activity },
  { id: "seeding", label: "正在做种", icon: ArrowUpFromLine },
  { id: "completed", label: "已完成", icon: CheckCircle2 },
  { id: "paused", label: "已暂停", icon: Pause },
  { id: "failed", label: "异常任务", icon: CircleAlert },
];

const stateLabel: Record<TaskState, string> = {
  draft: "草稿",
  probing: "正在探测",
  resolvingMetadata: "获取元数据",
  awaitingFileSelection: "等待选择文件",
  queued: "等待中",
  downloading: "下载中",
  verifying: "校验中",
  pausing: "正在暂停",
  paused: "已暂停",
  interrupted: "异常中断",
  completed: "已完成",
  seeding: "做种中",
  failed: "失败",
  removing: "正在删除",
  removed: "已删除",
};

export default function App() {
  const queryClient = useQueryClient();
  const { data, isLoading, error } = useQuery({ queryKey: ["bootstrap"], queryFn: getBootstrap });
  const filter = useUiStore((state) => state.filter);
  const setFilter = useUiStore((state) => state.setFilter);
  const addDialogOpen = useUiStore((state) => state.addDialogOpen);
  const setAddDialogOpen = useUiStore((state) => state.setAddDialogOpen);
  const settingsOpen = useUiStore((state) => state.settingsOpen);
  const setSettingsOpen = useUiStore((state) => state.setSettingsOpen);
  const selectedTaskId = useUiStore((state) => state.selectedTaskId);
  const selectTask = useUiStore((state) => state.selectTask);
  const [search, setSearch] = useState("");

  useEffect(() => {
    let dispose: (() => void) | undefined;
    subscribeToTasks((incoming) => {
      queryClient.setQueryData(["bootstrap"], (current: typeof data) => {
        if (!current) return current;
        const existing = current.tasks.find((task) => task.id === incoming.id);
        if (existing && incoming.revision < existing.revision) return current;
        const exists = Boolean(existing);
        return {
          ...current,
          tasks: exists
            ? current.tasks.map((task) => (task.id === incoming.id ? incoming : task))
            : [incoming, ...current.tasks],
        };
      });
    }).then((unlisten) => { dispose = unlisten; });
    return () => dispose?.();
  }, [queryClient]);

  const tasks = useMemo(() => {
    const normalizedSearch = search.trim().toLocaleLowerCase();
    return (data?.tasks ?? []).filter((task) => {
      const matchesFilter = filter === "all" || task.state === filter;
      const matchesSearch = !normalizedSearch || task.name.toLocaleLowerCase().includes(normalizedSearch);
      return matchesFilter && matchesSearch;
    });
  }, [data?.tasks, filter, search]);

  const selectedTask = data?.tasks.find((task) => task.id === selectedTaskId) ?? null;
  const totalDownload = data?.tasks.reduce((sum, task) => sum + task.downloadSpeed, 0) ?? 0;
  const totalUpload = data?.tasks.reduce((sum, task) => sum + task.uploadSpeed, 0) ?? 0;
  const activeCount = data?.tasks.filter((task) => task.state === "downloading" || task.state === "seeding").length ?? 0;

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <div className="brand-mark"><ArrowDownToLine size={21} strokeWidth={2.4} /></div>
          <div><strong>DLV</strong><span>TRANSFER ENGINE</span></div>
        </div>
        <nav className="nav-stack" aria-label="下载状态筛选">
          <p className="nav-caption">任务矩阵</p>
          {FILTERS.map(({ id, label, icon: Icon }) => {
            const count = id === "all" ? data?.tasks.length : data?.tasks.filter((task) => task.state === id).length;
            return (
              <button key={id} className={filter === id ? "nav-item active" : "nav-item"} onClick={() => setFilter(id)}>
                <Icon size={17} /><span>{label}</span><em>{count ?? 0}</em>
              </button>
            );
          })}
        </nav>
        <div className="sidebar-bottom">
          <button className="nav-item" onClick={() => setSettingsOpen(true)}><Settings size={17} /><span>系统设置</span></button>
          <div className="node-status"><span className="pulse-dot" /><div><strong>下载引擎在线</strong><small>本地模式 · v{data?.version ?? "0.1.0"}</small></div></div>
        </div>
      </aside>

      <main className="workspace">
        <header className="topbar">
          <div><p className="eyebrow">LOCAL TRANSFER CONTROL</p><h1>传输控制台</h1></div>
          <div className="top-actions">
            <label className="search-field"><Search size={17} /><input value={search} onChange={(event) => setSearch(event.target.value)} placeholder="搜索任务" /></label>
            <button className="icon-button" aria-label="筛选选项"><SlidersHorizontal size={18} /></button>
            <button className="primary-button" onClick={() => setAddDialogOpen(true)}><Plus size={18} />新建下载</button>
          </div>
        </header>

        <section className="kpi-row" aria-label="实时传输概览">
          <Kpi icon={ArrowDownToLine} label="实时下载" value={formatSpeed(totalDownload)} detail={`${activeCount} 个活动任务`} tone="download" />
          <Kpi icon={ArrowUpFromLine} label="实时上传" value={formatSpeed(totalUpload)} detail="BT 分享通道" tone="upload" />
          <Kpi icon={Gauge} label="任务并发" value={`${activeCount} / ${data?.settings.concurrentTasks ?? 3}`} detail={`HTTP 最大 ${data?.settings.httpSegments ?? 8} 线程`} tone="neutral" />
        </section>

        <section className="task-panel">
          <div className="panel-head">
            <div><h2>{FILTERS.find((item) => item.id === filter)?.label}</h2><p>{tasks.length} 条传输记录</p></div>
            <div className="protocol-legend"><span><i className="http-dot" />HTTP</span><span><i className="bt-dot" />P2P</span></div>
          </div>
          <div className="task-table-head"><span>任务 / 协议</span><span>传输进度</span><span>实时速度</span><span>状态</span><span /></div>
          <div className="task-list">
            {isLoading && <EmptyState title="正在连接下载引擎" detail="读取本地任务与恢复点…" />}
            {error && <EmptyState title="下载引擎连接失败" detail={String(error)} danger />}
            {!isLoading && !error && tasks.length === 0 && <EmptyState title="当前视图没有任务" detail="新建 HTTP、Torrent 或 Magnet 下载任务。" />}
            {tasks.map((task) => (
              <TaskRow key={task.id} task={task} selected={task.id === selectedTaskId} onSelect={() => selectTask(task.id)} />
            ))}
          </div>
        </section>
      </main>

      {selectedTask && <TaskDrawer task={selectedTask} onClose={() => selectTask(null)} />}
      {addDialogOpen && <AddDownloadDialog onClose={() => setAddDialogOpen(false)} />}
      {settingsOpen && <SettingsDialog data={data} onClose={() => setSettingsOpen(false)} />}
    </div>
  );
}

function Kpi({ icon: Icon, label, value, detail, tone }: { icon: typeof Download; label: string; value: string; detail: string; tone: string }) {
  return <article className={`kpi-card ${tone}`}><div className="kpi-icon"><Icon size={19} /></div><div><span>{label}</span><strong>{value}</strong><small>{detail}</small></div><div className="signal-bars" aria-hidden="true">{[1,2,3,4,5].map((bar) => <i key={bar} />)}</div></article>;
}

function TaskRow({ task, selected, onSelect }: { task: TaskSummary; selected: boolean; onSelect: () => void }) {
  const queryClient = useQueryClient();
  const active = task.state === "downloading" || task.state === "seeding" || task.state === "probing";
  const progress = task.bytesTotal ? Math.min(100, (task.bytesDone / task.bytesTotal) * 100) : 0;
  const pauseMutation = useMutation({ mutationFn: () => pauseTask(task.id, task.kind), onSuccess: () => queryClient.invalidateQueries({ queryKey: ["bootstrap"] }) });
  const resumeMutation = useMutation({ mutationFn: () => resumeTask(task.id, task.kind), onSuccess: () => queryClient.invalidateQueries({ queryKey: ["bootstrap"] }) });
  const removeMutation = useMutation({ mutationFn: () => removeTask(task.id, task.kind), onSuccess: () => queryClient.invalidateQueries({ queryKey: ["bootstrap"] }) });
  return (
    <article className={selected ? "task-row selected" : "task-row"} onClick={onSelect}>
      <div className="task-identity"><div className={`file-icon ${task.kind}`}><FileDown size={20} /></div><div><strong>{task.name}</strong><span>{task.kind === "http" ? <><Link2 size={12} />HTTP / {task.bytesTotal ? formatBytes(task.bytesTotal) : "探测中"}</> : <><Magnet size={12} />BitTorrent / {task.bytesTotal ? formatBytes(task.bytesTotal) : "元数据"}</>}</span></div></div>
      <div className="progress-cell"><div className="progress-meta"><span>{formatBytes(task.bytesDone)} / {task.bytesTotal ? formatBytes(task.bytesTotal) : "—"}</span><strong>{progress.toFixed(1)}%</strong></div><div className="progress-track"><i style={{ width: `${progress}%` }} /></div></div>
      <div className="speed-cell"><strong>{task.state === "seeding" ? formatSpeed(task.uploadSpeed) : formatSpeed(task.downloadSpeed)}</strong><span>{task.etaSeconds ? `剩余 ${formatTime(task.etaSeconds)}` : task.state === "seeding" ? "分享中" : "—"}</span></div>
      <div><span className={`state-pill ${task.state}`}><i />{stateLabel[task.state]}</span></div>
      <div className="row-actions" onClick={(event) => event.stopPropagation()}>
        <button title={active ? "暂停" : "继续"} onClick={() => active ? pauseMutation.mutate() : resumeMutation.mutate()}>{active ? <Pause size={16} /> : <Play size={16} />}</button>
        <button title="删除任务" onClick={() => removeMutation.mutate()}><Trash2 size={16} /></button>
        <button title="更多"><MoreHorizontal size={17} /></button>
      </div>
    </article>
  );
}

function TaskDrawer({ task, onClose }: { task: TaskSummary; onClose: () => void }) {
  return <aside className="detail-drawer"><div className="drawer-head"><div><span>任务详情</span><h2>{task.name}</h2></div><button className="icon-button" onClick={onClose}><X size={18} /></button></div><div className="drawer-hero"><span className={`state-pill ${task.state}`}><i />{stateLabel[task.state]}</span><strong>{task.bytesTotal ? `${((task.bytesDone / task.bytesTotal) * 100).toFixed(1)}%` : "—"}</strong><div className="progress-track large"><i style={{ width: `${task.bytesTotal ? (task.bytesDone / task.bytesTotal) * 100 : 0}%` }} /></div></div><dl className="detail-grid"><div><dt>任务协议</dt><dd>{task.kind === "http" ? "HTTP 多线程" : "BitTorrent"}</dd></div><div><dt>实时速度</dt><dd>{formatSpeed(task.downloadSpeed || task.uploadSpeed)}</dd></div><div><dt>已传输</dt><dd>{formatBytes(task.bytesDone)}</dd></div><div><dt>总大小</dt><dd>{task.bytesTotal ? formatBytes(task.bytesTotal) : "探测中"}</dd></div></dl><div className="drawer-section"><span>保存位置</span><p>{task.destination}</p></div>{task.error && <div className="error-panel"><CircleAlert size={17} /><div><strong>任务异常</strong><p>{task.error}</p></div></div>}</aside>;
}

function SettingsDialog({ data, onClose }: { data: Awaited<ReturnType<typeof getBootstrap>> | undefined; onClose: () => void }) {
  return <div className="dialog-backdrop" onMouseDown={onClose}><div className="dialog-card settings-card" onMouseDown={(event) => event.stopPropagation()}><div className="dialog-head"><div><span className="dialog-kicker">ENGINE POLICY</span><h2>下载引擎设置</h2></div><button className="icon-button" onClick={onClose}><X size={18} /></button></div><div className="setting-row"><div><strong>同时下载任务</strong><span>控制网络与磁盘并发压力</span></div><b>{data?.settings.concurrentTasks ?? 3}</b></div><div className="setting-row"><div><strong>HTTP 最大分段</strong><span>服务器支持 Range 时生效</span></div><b>{data?.settings.httpSegments ?? 8}</b></div><div className="setting-row"><div><strong>崩溃后自动恢复</strong><span>从已确认的安全检查点继续</span></div><b>{data?.settings.autoResume ? "开启" : "关闭"}</b></div><div className="setting-row"><div><strong>完成后通知</strong><span>通过 Windows 通知中心提醒</span></div><b>{data?.settings.notifyOnComplete ? "开启" : "关闭"}</b></div><div className="legal-note"><CircleAlert size={16} /><p>DLV 仅用于下载和分享你有权使用的内容。应用不会提供资源搜索、版权规避或匿名网络能力。</p></div></div></div>;
}

function EmptyState({ title, detail, danger = false }: { title: string; detail: string; danger?: boolean }) {
  return <div className={danger ? "empty-state danger" : "empty-state"}><div>{danger ? <CircleAlert size={24} /> : <Download size={24} />}</div><strong>{title}</strong><p>{detail}</p></div>;
}

function formatBytes(value: number) { if (!Number.isFinite(value) || value <= 0) return "0 B"; const units = ["B", "KB", "MB", "GB", "TB"]; const index = Math.min(Math.floor(Math.log(value) / Math.log(1024)), units.length - 1); return `${(value / 1024 ** index).toFixed(index === 0 ? 0 : 2)} ${units[index]}`; }
function formatSpeed(value: number) { return `${formatBytes(value)}/s`; }
function formatTime(seconds: number) { if (seconds < 60) return `${seconds} 秒`; if (seconds < 3600) return `${Math.ceil(seconds / 60)} 分钟`; return `${Math.floor(seconds / 3600)} 小时 ${Math.ceil((seconds % 3600) / 60)} 分`; }
