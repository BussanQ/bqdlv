import type {
  AppSettings,
  BootstrapSnapshot,
  CreateHttpTask,
  DirectoryRef,
  SettingsPatch,
  TaskKind,
  TaskSummary,
  TorrentDraft,
  TorrentFileRef,
} from "./types";

function bridge() {
  if (!window.dlv) throw new Error("Electron 下载引擎桥接不可用");
  return window.dlv;
}

export function getBootstrap(): Promise<BootstrapSnapshot> {
  return bridge().getBootstrap();
}

export function createHttpTask(input: CreateHttpTask): Promise<TaskSummary> {
  return bridge().createHttpTask(input);
}

export function pickDestination(): Promise<DirectoryRef | null> {
  return bridge().pickDestination();
}

export function pickTorrentFile(): Promise<TorrentFileRef | null> {
  return bridge().pickTorrentFile();
}

export function inspectMagnet(magnetUri: string): Promise<TorrentDraft> {
  return bridge().inspectMagnet(magnetUri);
}

export function inspectTorrentFile(torrentFileId: string): Promise<TorrentDraft> {
  return bridge().inspectTorrentFile(torrentFileId);
}

export function startTorrentDraft(
  draftId: string,
  destinationId: string,
  selectedFiles: number[],
): Promise<TaskSummary> {
  return bridge().startTorrentDraft({ draftId, destinationId, selectedFiles });
}

export function pauseTask(taskId: string, kind: TaskKind): Promise<void> {
  return bridge().pauseTask(taskId, kind);
}

export function resumeTask(taskId: string, kind: TaskKind): Promise<void> {
  return bridge().resumeTask(taskId, kind);
}

export function removeTask(taskId: string, kind: TaskKind, deleteData = false): Promise<void> {
  return bridge().removeTask(taskId, kind, deleteData);
}

export function updateSettings(patch: SettingsPatch): Promise<AppSettings> {
  return bridge().updateSettings(patch);
}

export function subscribeToTasks(callback: (task: TaskSummary) => void): Promise<() => void> {
  return Promise.resolve(bridge().onTaskUpsert(callback));
}
