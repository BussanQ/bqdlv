import { contextBridge, ipcRenderer } from "electron";

contextBridge.exposeInMainWorld("dlv", {
  getBootstrap: () => ipcRenderer.invoke("dlv:bootstrap"),
  createHttpTask: (input: unknown) => ipcRenderer.invoke("dlv:http-create", input),
  inspectMagnet: (magnetUri: string) => ipcRenderer.invoke("dlv:torrent-inspect-magnet", { magnetUri }),
  pickDestination: () => ipcRenderer.invoke("dlv:pick-destination"),
  pickTorrentFile: () => ipcRenderer.invoke("dlv:pick-torrent"),
  inspectTorrentFile: (torrentFileId: string) => ipcRenderer.invoke("dlv:torrent-inspect-file", { torrentFileId }),
  startTorrentDraft: (input: unknown) => ipcRenderer.invoke("dlv:torrent-start", input),
  pauseTask: (taskId: string, kind: string) => ipcRenderer.invoke("dlv:task-pause", { taskId, kind }),
  resumeTask: (taskId: string, kind: string) => ipcRenderer.invoke("dlv:task-resume", { taskId, kind }),
  removeTask: (taskId: string, kind: string, deleteData: boolean) => ipcRenderer.invoke("dlv:task-remove", { taskId, kind, deleteData }),
  updateSettings: (patch: unknown) => ipcRenderer.invoke("dlv:settings-update", patch),
  onTaskUpsert: (callback: (task: unknown) => void) => {
    const listener = (_event: Electron.IpcRendererEvent, task: unknown) => callback(task);
    ipcRenderer.on("dlv:task-upsert", listener);
    return () => ipcRenderer.removeListener("dlv:task-upsert", listener);
  },
});
