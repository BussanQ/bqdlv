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
} from "./api/types";

declare global {
  interface Window {
    dlv: {
      getBootstrap(): Promise<BootstrapSnapshot>;
      createHttpTask(input: CreateHttpTask): Promise<TaskSummary>;
      inspectMagnet(magnetUri: string): Promise<TorrentDraft>;
      pickDestination(): Promise<DirectoryRef | null>;
      pickTorrentFile(): Promise<TorrentFileRef | null>;
      inspectTorrentFile(torrentFileId: string): Promise<TorrentDraft>;
      startTorrentDraft(input: { draftId: string; destinationId: string; selectedFiles: number[] }): Promise<TaskSummary>;
      pauseTask(taskId: string, kind: TaskKind): Promise<void>;
      resumeTask(taskId: string, kind: TaskKind): Promise<void>;
      removeTask(taskId: string, kind: TaskKind, deleteData: boolean): Promise<void>;
      updateSettings(patch: SettingsPatch): Promise<AppSettings>;
      onTaskUpsert(callback: (task: TaskSummary) => void): () => void;
    };
  }
}

export {};
