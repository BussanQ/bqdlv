import { randomUUID } from "node:crypto";
import { realpath, readFile, stat } from "node:fs/promises";
import path from "node:path";

const MAX_TORRENT_BYTES = 4 * 1024 * 1024;

export type DirectoryRef = { id: string; path: string };
export type TorrentFileRef = { id: string; name: string };

export class Capabilities {
  private readonly directories = new Map<string, string>();
  private readonly torrentFiles = new Map<string, string>();

  async registerDirectory(selectedPath: string): Promise<DirectoryRef> {
    const canonical = await realpath(selectedPath);
    if (!(await stat(canonical)).isDirectory()) throw new Error("选择的下载目录无效");
    const id = randomUUID();
    this.directories.set(id, canonical);
    return { id, path: canonical };
  }

  resolveDirectory(id: string) {
    const directory = this.directories.get(id);
    if (!directory) throw new Error("下载目录授权已失效，请重新选择目录");
    return directory;
  }

  async registerTorrentFile(selectedPath: string): Promise<TorrentFileRef> {
    const canonical = await realpath(selectedPath);
    if (path.extname(canonical).toLocaleLowerCase() !== ".torrent") {
      throw new Error("请选择 .torrent 文件");
    }
    const metadata = await stat(canonical);
    if (!metadata.isFile() || metadata.size > MAX_TORRENT_BYTES) {
      throw new Error("Torrent 文件无效或超过 4 MiB 限制");
    }
    const id = randomUUID();
    this.torrentFiles.set(id, canonical);
    return { id, name: path.basename(canonical) };
  }

  async readTorrentBase64(id: string) {
    const file = this.torrentFiles.get(id);
    if (!file) throw new Error("Torrent 文件授权已失效，请重新选择文件");
    const bytes = await readFile(file);
    if (bytes.length > MAX_TORRENT_BYTES) throw new Error("Torrent 文件超过 4 MiB 限制");
    return bytes.toString("base64");
  }
}
