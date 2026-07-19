import {
  app,
  BrowserWindow,
  dialog,
  ipcMain,
  Menu,
  nativeImage,
  Notification,
  Tray,
  type OpenDialogOptions,
} from "electron";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { Capabilities } from "./capabilities";
import { SidecarClient } from "./sidecarClient";
import type { AppSettings, BootstrapSnapshot, TaskKind, TaskSummary } from "../src/api/types";

const desktopDirectory = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const localRoot = path.join(process.env.LOCALAPPDATA || app.getPath("appData"), "DLV");
const electronData = path.join(localRoot, "electron");
const engineData = path.join(localRoot, "engine");
app.setPath("userData", electronData);

const gotLock = app.requestSingleInstanceLock();
if (!gotLock) app.quit();

const sidecar = new SidecarClient();
const capabilities = new Capabilities();
let mainWindow: BrowserWindow | null = null;
let tray: Tray | null = null;
let settings: AppSettings | null = null;
let quitting = false;
let shutdownStarted = false;
const taskStates = new Map<string, string>();

app.on("second-instance", () => showMainWindow());
app.on("window-all-closed", () => undefined);
app.on("before-quit", (event) => {
  if (quitting) return;
  event.preventDefault();
  if (shutdownStarted) return;
  shutdownStarted = true;
  void sidecar.shutdown().finally(() => {
    quitting = true;
    app.quit();
  });
});

if (gotLock) {
  void app.whenReady().then(async () => {
    await sidecar.start(sidecarExecutable(), engineData);
    registerIpc();
    createMainWindow();
    createTray();
    sidecar.onTask((task) => handleTaskEvent(task as TaskSummary));
    const snapshot = await sidecar.request<BootstrapSnapshot>("bootstrap.get", {}, 15_000);
    settings = snapshot.settings;
  }).catch((error) => {
    dialog.showErrorBox("DLV 启动失败", error instanceof Error ? error.message : String(error));
    quitting = true;
    app.quit();
  });
}

function sidecarExecutable() {
  if (app.isPackaged) return path.join(process.resourcesPath, "bin", "dlv-sidecar.exe");
  return path.resolve(
    desktopDirectory,
    "../../target/x86_64-pc-windows-gnu/release/dlv-sidecar.exe",
  );
}

function createMainWindow() {
  mainWindow = new BrowserWindow({
    title: "DLV · 传输控制台",
    width: 1280,
    height: 800,
    minWidth: 960,
    minHeight: 640,
    show: false,
    backgroundColor: "#090b0d",
    webPreferences: {
      preload: path.join(desktopDirectory, "dist-electron", "preload.cjs"),
      contextIsolation: true,
      sandbox: true,
      nodeIntegration: false,
      webSecurity: true,
      webviewTag: false,
    },
  });
  mainWindow.webContents.setWindowOpenHandler(() => ({ action: "deny" }));
  mainWindow.webContents.on("will-navigate", (event) => event.preventDefault());
  mainWindow.on("close", (event) => {
    if (quitting || settings?.minimizeToTray === false) return;
    event.preventDefault();
    mainWindow?.hide();
  });
  mainWindow.once("ready-to-show", () => mainWindow?.show());
  const developmentUrl = process.env.DLV_DEV_SERVER_URL;
  if (developmentUrl) void mainWindow.loadURL(developmentUrl);
  else void mainWindow.loadFile(path.join(desktopDirectory, "dist", "index.html"));
}

function createTray() {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><rect width="32" height="32" rx="7" fill="#fab219"/><path d="M16 6v14m-6-6 6 6 6-6M8 25h16" fill="none" stroke="#17130a" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"/></svg>`;
  const image = nativeImage.createFromDataURL(`data:image/svg+xml;base64,${Buffer.from(svg).toString("base64")}`);
  tray = new Tray(image.resize({ width: 18, height: 18 }));
  tray.setToolTip("DLV 传输控制台");
  tray.setContextMenu(Menu.buildFromTemplate([
    { label: "显示 DLV", click: showMainWindow },
    { type: "separator" },
    { label: "退出", click: () => app.quit() },
  ]));
  tray.on("double-click", showMainWindow);
}

function showMainWindow() {
  if (!mainWindow) return;
  if (mainWindow.isMinimized()) mainWindow.restore();
  mainWindow.show();
  mainWindow.focus();
}

function handleTaskEvent(task: TaskSummary) {
  const previous = taskStates.get(task.id);
  taskStates.set(task.id, task.state);
  if (settings?.notifyOnComplete && task.state === "completed" && previous !== "completed") {
    new Notification({ title: "下载完成", body: task.name }).show();
  }
  mainWindow?.webContents.send("dlv:task-upsert", task);
}

function showOpenDialog(options: OpenDialogOptions) {
  return mainWindow
    ? dialog.showOpenDialog(mainWindow, options)
    : dialog.showOpenDialog(options);
}

function registerIpc() {
  ipcMain.handle("dlv:bootstrap", async () => {
    const snapshot = await sidecar.request<BootstrapSnapshot>("bootstrap.get", {}, 15_000);
    settings = snapshot.settings;
    return snapshot;
  });
  ipcMain.handle("dlv:pick-destination", async () => {
    const result = await showOpenDialog({
      title: "选择下载目录",
      properties: ["openDirectory", "createDirectory"],
    });
    if (result.canceled || !result.filePaths[0]) return null;
    return capabilities.registerDirectory(result.filePaths[0]);
  });
  ipcMain.handle("dlv:pick-torrent", async () => {
    const result = await showOpenDialog({
      title: "选择 Torrent 文件",
      properties: ["openFile"],
      filters: [{ name: "BitTorrent metainfo", extensions: ["torrent"] }],
    });
    if (result.canceled || !result.filePaths[0]) return null;
    return capabilities.registerTorrentFile(result.filePaths[0]);
  });
  ipcMain.handle("dlv:http-create", (_event, input: { url: string; destinationId: string; fileName: string | null }) => sidecar.request(
    "http.create",
    { url: input.url, destination: capabilities.resolveDirectory(input.destinationId), fileName: input.fileName },
    90_000,
  ));
  ipcMain.handle("dlv:torrent-inspect-magnet", (_event, input: { magnetUri: string }) => sidecar.request(
    "torrent.inspectMagnet",
    input,
    11 * 60_000,
  ));
  ipcMain.handle("dlv:torrent-inspect-file", async (_event, input: { torrentFileId: string }) => sidecar.request(
    "torrent.inspectBytes",
    { bytesBase64: await capabilities.readTorrentBase64(input.torrentFileId) },
    90_000,
  ));
  ipcMain.handle("dlv:torrent-start", (_event, input: { draftId: string; destinationId: string; selectedFiles: number[] }) => sidecar.request(
    "torrent.startDraft",
    {
      draftId: input.draftId,
      destination: capabilities.resolveDirectory(input.destinationId),
      selectedFiles: input.selectedFiles,
    },
    60_000,
  ));
  ipcMain.handle("dlv:task-pause", (_event, input: { taskId: string; kind: TaskKind }) => sidecar.request(
    input.kind === "bittorrent" ? "torrent.pause" : "http.pause",
    { taskId: input.taskId },
    30_000,
  ));
  ipcMain.handle("dlv:task-resume", (_event, input: { taskId: string; kind: TaskKind }) => sidecar.request(
    input.kind === "bittorrent" ? "torrent.resume" : "http.resume",
    { taskId: input.taskId },
    30_000,
  ));
  ipcMain.handle("dlv:task-remove", (_event, input: { taskId: string; kind: TaskKind; deleteData: boolean }) => sidecar.request(
    input.kind === "bittorrent" ? "torrent.remove" : "http.remove",
    input.kind === "bittorrent"
      ? { taskId: input.taskId, deleteFiles: input.deleteData }
      : { taskId: input.taskId, deleteData: input.deleteData },
    60_000,
  ));
  ipcMain.handle("dlv:settings-update", async (_event, patch: unknown) => {
    settings = await sidecar.request<AppSettings>("settings.update", patch, 15_000);
    return settings;
  });
}
