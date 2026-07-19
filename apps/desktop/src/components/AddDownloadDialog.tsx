import { useEffect, useMemo, useState, type FormEvent } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import {
  Check,
  ChevronRight,
  CircleAlert,
  FileArchive,
  FolderOpen,
  Link2,
  Magnet,
  Network,
  X,
} from "lucide-react";
import {
  createHttpTask,
  inspectMagnet,
  inspectTorrentFile,
  pickDestination as openDestination,
  pickTorrentFile as openTorrentFile,
  startTorrentDraft,
} from "../api/client";
import type { DirectoryRef, TorrentDraft, TorrentFileRef } from "../api/types";

type SourceMode = "link" | "torrent";

type AddDownloadDialogProps = {
  onClose: () => void;
};

export function AddDownloadDialog({ onClose }: AddDownloadDialogProps) {
  const queryClient = useQueryClient();
  const [mode, setMode] = useState<SourceMode>("link");
  const [source, setSource] = useState("");
  const [torrentFile, setTorrentFile] = useState<TorrentFileRef | null>(null);
  const [destination, setDestination] = useState<DirectoryRef | null>(null);
  const [fileName, setFileName] = useState("");
  const [draft, setDraft] = useState<TorrentDraft | null>(null);
  const [selectedFiles, setSelectedFiles] = useState<Set<number>>(new Set());
  const [localError, setLocalError] = useState<string | null>(null);

  const isMagnet = source.trim().toLocaleLowerCase().startsWith("magnet:?");
  const selectedSize = useMemo(
    () => draft?.files.reduce((total, file) => total + (selectedFiles.has(file.index) ? file.size : 0), 0) ?? 0,
    [draft, selectedFiles],
  );

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose]);

  const inspectMutation = useMutation({
    mutationFn: async () => {
      if (mode === "torrent") {
        if (!torrentFile) throw new Error("请先选择 .torrent 文件");
        return inspectTorrentFile(torrentFile.id);
      }
      if (!isMagnet) throw new Error("请输入有效的 Magnet 链接");
      return inspectMagnet(source.trim());
    },
    onSuccess: (nextDraft) => {
      setDraft(nextDraft);
      setSelectedFiles(new Set(nextDraft.files.filter((file) => file.selected).map((file) => file.index)));
      setLocalError(null);
    },
  });

  const createHttpMutation = useMutation({
    mutationFn: () => {
      if (!destination) throw new Error("请先选择下载目录");
      return createHttpTask({
        url: source.trim(),
        destinationId: destination.id,
        fileName: fileName.trim() || null,
      });
    },
    onSuccess: finish,
  });

  const startTorrentMutation = useMutation({
    mutationFn: () => {
      if (!draft) throw new Error("Torrent 元数据尚未就绪");
      if (!destination) throw new Error("请先选择下载目录");
      return startTorrentDraft(draft.id, destination.id, [...selectedFiles].sort((left, right) => left - right));
    },
    onSuccess: finish,
  });

  async function finish() {
    await queryClient.invalidateQueries({ queryKey: ["bootstrap"] });
    onClose();
  }

  const pickDestination = async () => {
    const selected = await openDestination();
    if (selected) setDestination(selected);
  };

  const pickTorrent = async () => {
    const selected = await openTorrentFile();
    if (!selected) return;
    setTorrentFile(selected);
    setDraft(null);
    setLocalError(null);
  };

  const switchMode = (nextMode: SourceMode) => {
    setMode(nextMode);
    setDraft(null);
    setLocalError(null);
    inspectMutation.reset();
  };

  const submit = (event: FormEvent) => {
    event.preventDefault();
    setLocalError(null);
    if (!destination) {
      setLocalError("必须通过系统目录选择器指定保存位置");
      return;
    }
    if (draft) {
      if (selectedFiles.size === 0) {
        setLocalError("请至少选择一个文件");
        return;
      }
      startTorrentMutation.mutate();
      return;
    }
    if (mode === "torrent" || isMagnet) {
      inspectMutation.mutate();
      return;
    }
    if (!/^https?:\/\//i.test(source.trim())) {
      setLocalError("仅支持 HTTP、HTTPS 或 Magnet 链接");
      return;
    }
    createHttpMutation.mutate();
  };

  const toggleFile = (index: number) => {
    setSelectedFiles((current) => {
      const next = new Set(current);
      if (next.has(index)) next.delete(index);
      else next.add(index);
      return next;
    });
  };

  const toggleAll = () => {
    if (!draft) return;
    setSelectedFiles((current) => current.size === draft.files.length
      ? new Set()
      : new Set(draft.files.map((file) => file.index)));
  };

  const pending = inspectMutation.isPending || createHttpMutation.isPending || startTorrentMutation.isPending;
  const error = localError
    ?? (inspectMutation.error && errorMessage(inspectMutation.error))
    ?? (createHttpMutation.error && errorMessage(createHttpMutation.error))
    ?? (startTorrentMutation.error && errorMessage(startTorrentMutation.error));

  return (
    <div className="dialog-backdrop" onMouseDown={onClose} role="presentation">
      <form className="dialog-card add-download-card" onSubmit={submit} onMouseDown={(event) => event.stopPropagation()}>
        <div className="dialog-head">
          <div>
            <span className="dialog-kicker">NEW TRANSFER / SECURE INTAKE</span>
            <h2>{draft ? "确认文件与落盘范围" : "建立下载任务"}</h2>
          </div>
          <button type="button" className="icon-button" aria-label="关闭新建下载窗口" onClick={onClose}><X size={18} /></button>
        </div>

        {!draft && (
          <div className="source-mode-switch" aria-label="下载来源">
            <button type="button" className={mode === "link" ? "active" : ""} onClick={() => switchMode("link")}>
              <Link2 size={16} /><span>URL / Magnet</span><small>粘贴网络地址</small>
            </button>
            <button type="button" className={mode === "torrent" ? "active" : ""} onClick={() => switchMode("torrent")}>
              <FileArchive size={16} /><span>Torrent 文件</span><small>读取本地元数据</small>
            </button>
          </div>
        )}

        {!draft && mode === "link" && (
          <label className="form-field">
            <span>资源地址</span>
            <div className="input-shell source-input">
              {isMagnet ? <Magnet size={17} /> : <Link2 size={17} />}
              <input
                autoFocus
                value={source}
                onChange={(event) => { setSource(event.target.value); setLocalError(null); }}
                placeholder="https://example.com/archive.zip 或 magnet:?xt=urn:btih:…"
                spellCheck={false}
              />
              <em>{isMagnet ? "P2P" : "HTTP"}</em>
            </div>
            <small>{isMagnet ? "将先获取元数据，确认文件选择后才会开始下载。" : "下载引擎将探测 Range、资源校验器与安全重定向策略。"}</small>
          </label>
        )}

        {!draft && mode === "torrent" && (
          <div className="form-field">
            <span>Torrent 元数据</span>
            <button type="button" className={torrentFile ? "torrent-dropzone selected" : "torrent-dropzone"} onClick={pickTorrent}>
              <FileArchive size={24} />
              <strong>{torrentFile?.name ?? "选择 .torrent 文件"}</strong>
              <small>{torrentFile ? "已由系统选择器授权读取" : "文件仅用于解析资源清单，不会在确认前启动下载。"}</small>
            </button>
          </div>
        )}

        {draft && (
          <section className="torrent-selection" aria-label="Torrent 文件选择">
            <div className="torrent-summary">
              <div className="torrent-emblem"><Network size={20} /></div>
              <div><span>{draft.infoHash ? `INFOHASH ${draft.infoHash.slice(0, 12).toUpperCase()}…` : "MAGNET METADATA"}</span><strong>{draft.displayName}</strong><small>{draft.files.length} 个文件 · 总计 {formatBytes(draft.totalSize)}</small></div>
            </div>
            <div className="selection-toolbar">
              <button type="button" onClick={toggleAll}>{selectedFiles.size === draft.files.length ? "取消全选" : "选择全部"}</button>
              <span>已选 {selectedFiles.size} 项 / {formatBytes(selectedSize)}</span>
            </div>
            <div className="torrent-file-list">
              {draft.files.map((file) => {
                const selected = selectedFiles.has(file.index);
                return (
                  <label key={file.index} className={selected ? "torrent-file selected" : "torrent-file"}>
                    <input type="checkbox" checked={selected} onChange={() => toggleFile(file.index)} />
                    <i aria-hidden="true">{selected && <Check size={12} />}</i>
                    <span title={file.path}>{file.path}</span>
                    <em>{formatBytes(file.size)}</em>
                  </label>
                );
              })}
            </div>
          </section>
        )}

        {!draft && mode === "link" && !isMagnet && (
          <label className="form-field compact-field">
            <span>自定义文件名 <em>可选</em></span>
            <div className="input-shell"><FileArchive size={17} /><input value={fileName} onChange={(event) => setFileName(event.target.value)} placeholder="默认使用服务器建议名称" /></div>
          </label>
        )}

        <div className="form-field">
          <span>保存位置</span>
          <div className="path-picker">
            <div className="input-shell locked-path"><FolderOpen size={17} /><input value={destination?.path ?? ""} readOnly placeholder="请选择受信任的本地目录" /></div>
            <button type="button" onClick={pickDestination}>浏览</button>
          </div>
          <small>DLV 只会写入由系统选择器批准的目录；现有文件不会被静默覆盖。</small>
        </div>

        {error && <p className="form-error"><CircleAlert size={15} />{error}</p>}

        <div className="intake-policy"><CircleAlert size={15} /><p>只添加你有权下载或分享的内容。外部 Torrent 与 Magnet 始终先进入确认流程。</p></div>
        <div className="dialog-actions">
          {draft && <button type="button" className="ghost-button" onClick={() => setDraft(null)}>返回来源</button>}
          <button type="button" className="ghost-button" onClick={onClose}>取消</button>
          <button className="primary-button" disabled={pending || !destination || (!draft && mode === "link" && !source.trim()) || (!draft && mode === "torrent" && !torrentFile)}>
            {pending ? "下载引擎处理中…" : draft ? "确认并开始" : mode === "torrent" || isMagnet ? "读取资源清单" : "开始下载"}
            <ChevronRight size={17} />
          </button>
        </div>
      </form>
    </div>
  );
}

function errorMessage(error: unknown) {
  return error instanceof Error ? error.message : String(error);
}

function formatBytes(value: number) {
  if (!Number.isFinite(value) || value <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const index = Math.min(Math.floor(Math.log(value) / Math.log(1024)), units.length - 1);
  return `${(value / 1024 ** index).toFixed(index === 0 ? 0 : 2)} ${units[index]}`;
}
