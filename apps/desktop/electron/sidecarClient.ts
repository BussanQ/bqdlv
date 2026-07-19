import { spawn, type ChildProcessWithoutNullStreams } from "node:child_process";
import { createInterface } from "node:readline";
import { randomUUID } from "node:crypto";

export type TaskEventHandler = (task: unknown) => void;

type PendingRequest = {
  resolve: (value: unknown) => void;
  reject: (error: Error) => void;
  timer: NodeJS.Timeout;
};

type RpcMessage = {
  id?: string;
  result?: unknown;
  error?: { code: number; message: string };
  method?: string;
  params?: { task?: unknown };
};

export class SidecarClient {
  private process: ChildProcessWithoutNullStreams | null = null;
  private readonly pending = new Map<string, PendingRequest>();
  private readonly taskHandlers = new Set<TaskEventHandler>();

  async start(executable: string, dataDirectory: string) {
    if (this.process) return;
    const child = spawn(executable, ["--data-dir", dataDirectory], {
      shell: false,
      windowsHide: true,
      stdio: ["pipe", "pipe", "pipe"],
    });
    this.process = child;
    createInterface({ input: child.stdout }).on("line", (line) => this.handleLine(line));
    createInterface({ input: child.stderr }).on("line", (line) => console.error(`[sidecar] ${line}`));
    child.once("error", (error) => this.failAll(error));
    child.once("exit", (code, signal) => {
      this.process = null;
      this.failAll(new Error(`下载引擎已退出（code=${code ?? "null"}, signal=${signal ?? "null"}）`));
    });
    await this.request("system.hello", {}, 15_000);
  }

  request<T>(method: string, params: unknown, timeoutMs = 60_000): Promise<T> {
    const child = this.process;
    if (!child?.stdin.writable) return Promise.reject(new Error("下载引擎未运行"));
    const id = randomUUID();
    return new Promise<T>((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`下载引擎请求超时：${method}`));
      }, timeoutMs);
      this.pending.set(id, {
        resolve: resolve as (value: unknown) => void,
        reject,
        timer,
      });
      child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`, (error) => {
        if (!error) return;
        clearTimeout(timer);
        this.pending.delete(id);
        reject(error);
      });
    });
  }

  onTask(handler: TaskEventHandler) {
    this.taskHandlers.add(handler);
    return () => this.taskHandlers.delete(handler);
  }

  async shutdown() {
    const child = this.process;
    if (!child) return;
    try {
      await this.request("system.shutdown", {}, 15_000);
    } catch (error) {
      console.error("下载引擎安全退出失败", error);
    }
    await new Promise<void>((resolve) => {
      if (child.exitCode !== null) return resolve();
      const timeout = setTimeout(() => {
        child.kill();
        resolve();
      }, 15_000);
      child.once("exit", () => {
        clearTimeout(timeout);
        resolve();
      });
    });
  }

  private handleLine(line: string) {
    let message: RpcMessage;
    try {
      message = JSON.parse(line) as RpcMessage;
    } catch {
      console.error("下载引擎返回了无效 JSON");
      return;
    }
    if (message.method === "task.upsert" && message.params?.task) {
      for (const handler of this.taskHandlers) handler(message.params.task);
      return;
    }
    if (!message.id) return;
    const pending = this.pending.get(message.id);
    if (!pending) return;
    clearTimeout(pending.timer);
    this.pending.delete(message.id);
    if (message.error) pending.reject(new Error(message.error.message));
    else pending.resolve(message.result);
  }

  private failAll(error: Error) {
    for (const request of this.pending.values()) {
      clearTimeout(request.timer);
      request.reject(error);
    }
    this.pending.clear();
  }
}
