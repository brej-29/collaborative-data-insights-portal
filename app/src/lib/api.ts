import type { AiSettings, AiStatus, AiUsage, AskOutcome, Check, DatasetInfo, ImportResult, Insights, Meaning, Note, Preview, Profile } from "./types";
import { mockApi } from "./mock";

/** True inside the desktop app; false in a plain browser (`npm run dev`), where a mock backend is used. */
export const inDesktop = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

export interface Api {
  aiSettings(): Promise<AiStatus>;
  saveAiSettings(settings: AiSettings, key?: string): Promise<AiStatus>;
  aiModels(settings: AiSettings, key?: string): Promise<string[]>;
  openrouterSignIn(limit: number | null): Promise<AiStatus>;
  openrouterUsage(): Promise<AiUsage>;
  ask(name: string, question: string): Promise<AskOutcome>;
  appendFile(name: string, path: string): Promise<{ rowsAdded: number; unreadableCells: number; overlapDates: string[] }>;
  saveNoteCsv(name: string): Promise<boolean>;
  listDatasets(): Promise<DatasetInfo[]>;
  importFiles(paths: string[]): Promise<ImportResult[]>;
  preview(name: string, limit?: number): Promise<Preview>;
  profile(name: string): Promise<Profile>;
  insights(name: string): Promise<Insights | null>;
  check(name: string): Promise<Check>;
  /** See what a choice would do, without saving it. */
  tryMeaning(name: string, meaning: Meaning): Promise<Check>;
  confirmMeaning(name: string, meaning: Meaning): Promise<Check>;
  /** The latest full period, or the one starting on `period`. */
  note(name: string, period?: string): Promise<Note | null>;
  importExample(): Promise<DatasetInfo>;
  setTitleBar(dark: boolean): Promise<void>;
  removeDataset(name: string): Promise<void>;
  pickFiles(multiple?: boolean): Promise<string[]>;
  onFileDrop(handlers: { over: (on: boolean) => void; drop: (paths: string[]) => void }): Promise<() => void>;
}

const desktopApi: Api = {
  aiSettings: () => call("ai_settings"),
  saveAiSettings: (settings, key) => call("save_ai_settings", { settings, key }),
  aiModels: (settings, key) => call("ai_models", { settings, key }),
  openrouterSignIn: (limit) => call("openrouter_sign_in", { limit }),
  openrouterUsage: () => call("openrouter_usage"),
  ask: (name, question) => call("ask_question", { name, question }),
  appendFile: (name, path) => call("append_file", { name, path }),
  saveNoteCsv: (name) => call("save_note_csv", { name }),
  listDatasets: () => call("list_datasets"),
  importFiles: (paths) => call("import_files", { paths }),
  preview: (name, limit) => call("preview_dataset", { name, limit }),
  profile: (name) => call("profile_dataset", { name }),
  insights: (name) => call("dataset_insights", { name }),
  check: (name) => call("check_dataset", { name }),
  tryMeaning: (name, meaning) => call("try_meaning", { name, meaning }),
  confirmMeaning: (name, meaning) => call("confirm_meaning", { name, meaning }),
  note: (name, period) => call("dataset_note", { name, period }),
  importExample: () => call("import_example"),
  setTitleBar: (dark) => call("set_title_bar", { dark }),
  removeDataset: (name) => call("remove_dataset", { name }),
  async pickFiles(multiple = true) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({
      multiple,
      filters: [{ name: "Spreadsheets", extensions: ["xlsx", "xls", "csv", "tsv", "txt"] }],
    });
    if (!picked) return [];
    return Array.isArray(picked) ? picked : [picked];
  },
  async onFileDrop({ over, drop }) {
    const { getCurrentWebview } = await import("@tauri-apps/api/webview");
    return getCurrentWebview().onDragDropEvent((event) => {
      const p = event.payload;
      if (p.type === "enter" || p.type === "over") over(true);
      else if (p.type === "leave") over(false);
      else if (p.type === "drop") {
        over(false);
        drop(p.paths);
      }
    });
  },
};

export const api: Api = inDesktop ? desktopApi : mockApi;
