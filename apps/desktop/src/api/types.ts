export type TaskKind = "http" | "bittorrent";
export type TaskState =
  | "draft"
  | "probing"
  | "resolvingMetadata"
  | "awaitingFileSelection"
  | "queued"
  | "downloading"
  | "verifying"
  | "pausing"
  | "paused"
  | "interrupted"
  | "completed"
  | "seeding"
  | "failed"
  | "removing"
  | "removed";

export interface TaskSummary {
  id: string;
  revision: number;
  kind: TaskKind;
  state: TaskState;
  name: string;
  bytesDone: number;
  bytesTotal: number | null;
  downloadSpeed: number;
  uploadSpeed: number;
  etaSeconds: number | null;
  destination: string;
  error: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface AppSettings {
  defaultDestination: string | null;
  concurrentTasks: number;
  httpSegments: number;
  downloadLimitBps: number | null;
  uploadLimitBps: number | null;
  autoResume: boolean;
  notifyOnComplete: boolean;
  minimizeToTray: boolean;
  seedRatioLimit: number | null;
  seedTimeLimitMinutes: number | null;
}

export interface BootstrapSnapshot {
  tasks: TaskSummary[];
  settings: AppSettings;
  version: string;
}

export interface CreateHttpTask {
  url: string;
  destinationId: string;
  fileName: string | null;
}

export interface DirectoryRef {
  id: string;
  path: string;
}

export interface TorrentFileRef {
  id: string;
  name: string;
}

export interface SettingsPatch {
  defaultDestination?: string | null;
  concurrentTasks?: number;
  httpSegments?: number;
  downloadLimitBps?: number | null;
  uploadLimitBps?: number | null;
  autoResume?: boolean;
  notifyOnComplete?: boolean;
  minimizeToTray?: boolean;
  seedRatioLimit?: number | null;
  seedTimeLimitMinutes?: number | null;
}

export interface TorrentFileEntry {
  index: number;
  path: string;
  size: number;
  selected: boolean;
  priority: number;
}

export interface TorrentDraft {
  id: string;
  displayName: string;
  infoHash: string | null;
  totalSize: number;
  files: TorrentFileEntry[];
}
