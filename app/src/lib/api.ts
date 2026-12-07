import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import doubao from "../assets/logos/doubao.png";
import wetype from "../assets/logos/wetype.png";
import qwen from "../assets/logos/qwen.png";
import baidu from "../assets/logos/baidu.png";
import sogou from "../assets/logos/sogou.png";
import iflytek from "../assets/logos/iflytek.png";
import chatterfly from "../assets/logos/chatterfly.png";
import qwenapp from "../assets/logos/qwenapp.png";
import bageshuo from "../assets/logos/bageshuo.png";

export type Channel = "doubao" | "wetype" | "qwen" | "baidu" | "sogou" | "iflytek" | "chatterfly" | "qwenapp" | "bageshuo" | "offline" | "wetypeoffline" | "all";
export interface Shortcut { code: number; mods: number; name: string }
export interface Combo { codes: number[]; name: string }
/** 个人词表的一条：错词 → 正确词；上屏前按最长匹配替换。source 缺省为手动添加 */
export interface Rule { from: string; to: string; source?: "manual" | "learned" }
/** 最近上屏的一句（at 为秒级时间戳）；桌面端 package 恒为空 */
export interface Insertion { text: string; at: number; package?: string | null }
export interface LearnRecent { enabled: boolean; items: Insertion[] }
export interface LearnCandidate { rule: Rule; occurrences: number }
export interface LearnDiff { candidates: LearnCandidate[]; too_large: boolean }
export interface JevConfig {
  mode: "off" | "official" | "yce"; key: string; endpoint: string; model: string; pool: string;
  selectionThreshold: "half" | "twoThirds" | "all"; selectionWaitMs: number;
}
export interface JevTested { index: number; text: string; alias: string; ms: number; key: string }
export interface LlmConfig {
  enabled: boolean; baseUrl: string; apiKey: string; model: string;
  autoInsert: boolean; stream: boolean; timeoutMs: number; systemPrompt: string;
  skipSimilar: boolean; similarityThreshold: number; minAgreeChannels: number;
}
export interface LlmUsage { promptTokens: number; completionTokens: number; totalTokens: number }
export interface LlmTested { text: string; ms: number; model: string; usage?: LlmUsage | null }
export interface PromptPreview {
  system: string; user: string; defaultSystem: string;
  estimatedTokens: number; source: string;
}
export type LlmState = "idle" | "busy" | "ready" | "skipped" | "failed";
export interface FinalizedRow {
  state: LlmState; text: string; ms: number | null; note?: string | null; sourceChannel?: Channel | null;
}
export interface Settings {
  channel: Channel; holdKey: string; holdCombo: Combo | null; tapShortcut: Shortcut | null; silence: number; silenceStop: boolean; streaming: boolean;
  liveText: boolean; mic: string; multi: Channel[]; lastPick: Channel | null; pickCounts: Partial<Record<Channel, number>>;
  pickPanelStart: "remember" | "collapsed" | "expanded";
  soundEnabled: boolean; soundStart: string; soundProcessing: string; soundError: string;
  autostart: boolean; showTrayIcon: boolean; theme: string; lowerSystemVolume: boolean; lowerSystemVolumePercent: number; onboarded: boolean;
  jev: JevConfig; llm: LlmConfig; historyEnabled: boolean; historyLimit: number; punctuationMode: "keep" | "trailing" | "strip";
  forcePasteWithoutTarget: boolean; copyOutput: boolean; replacements: Rule[];
  learnFromCorrections: boolean; recentInsertions: Insertion[];
}
export interface HistoryEntry { text: string; ts: number; channel: Channel; delivered: boolean }
export interface HistoryView { items: HistoryEntry[]; sel: number; enabled: boolean }
export interface OfflineStatus { state: "missing" | "downloading" | "ready" | "failed"; progress?: number; error?: string }
export interface Perms { accessibility: boolean; mic: "granted" | "denied" | "undetermined" }
export interface UpdateStatus { state: "idle" | "checking" | "latest" | "available" | "downloading" | "error"; version?: string; progress?: number; error?: string }
export interface AppInfo {
  settings: Settings; platform: "mac" | "win"; arch: string; version: string;
  holdKeys: { id: string; name: string }[]; channels: Channel[];
  offline: { supported: boolean }; models: Partial<Record<Channel, OfflineStatus>>; accounts: Partial<Record<Channel, boolean>>;
  perms: Perms; update: UpdateStatus;
}
export type RowState = "listen" | "wait" | "final" | "error" | "skip";
export interface Row { channel: Channel; text: string; state: RowState; ms: number | null }
export interface Model {
  recording: boolean; rows: Row[]; sel: number; jev?: "idle" | "busy" | "failed";
  finalized?: FinalizedRow | null; selFinal?: boolean; history?: HistoryView | null;
}

export interface PickModel extends Model { session: number; expanded: boolean }

export const call = invoke;
export const previewSound = (id: string) => call("preview_sound", { id });
export const listSounds = () => call<{ id: string; name: string }[]>("list_sounds");
export const holdName = (s: Settings, keys: AppInfo["holdKeys"]) =>
  s.holdKey === "custom" ? (s.holdCombo?.name ?? "") : (keys.find((k) => k.id === s.holdKey)?.name ?? "");
export const on = <T>(name: string, f: (p: T) => void): Promise<UnlistenFn> => listen<T>(name, (e) => f(e.payload));

export const CH: Record<Channel, { name: string; short: string; desc: string; tags: string[]; logo: string }> = {
  doubao: { name: "豆包输入法", short: "豆包", desc: "响应快、中英混说准确，适合日常输入。", tags: ["在线", "流式", "推荐"], logo: doubao },
  wetype: { name: "微信输入法", short: "微信", desc: "口语化表达识别稳定，数字自动规整。", tags: ["在线", "流式"], logo: wetype },
  qwen: { name: "千问输入法", short: "千问", desc: "千问输入法官方云端识别，中文流式出字。", tags: ["在线", "流式"], logo: qwen },
  baidu: { name: "百度输入法", short: "百度", desc: "百度输入法官方云端识别，中文流式出字。", tags: ["在线", "流式"], logo: baidu },
  sogou: { name: "搜狗输入法", short: "搜狗", desc: "搜狗输入法官方云端识别，中文流式出字。", tags: ["在线", "流式"], logo: sogou },
  iflytek: { name: "讯飞输入法", short: "讯飞", desc: "讯飞输入法官方云端识别，中文流式出字。", tags: ["在线", "流式"], logo: iflytek },
  chatterfly: { name: "Chatterfly", short: "Chatterfly", desc: "Chatterfly 官方云端识别，中文流式出字。", tags: ["在线", "流式"], logo: chatterfly },
  qwenapp: { name: "千问 App", short: "千问 App", desc: "千问 App 官方云端识别，中文流式出字，需登录千问账号。", tags: ["在线", "流式", "需登录"], logo: qwenapp },
  bageshuo: { name: "叭哥说", short: "叭哥说", desc: "网易叭哥说官方云端识别，中文流式出字，需登录有道账号。", tags: ["在线", "流式", "需登录"], logo: bageshuo },
  offline: { name: "豆包离线", short: "豆包离线", desc: "豆包输入法离线引擎，本机运行，断网可用，不上传音频。", tags: ["离线", "约 190MB"], logo: doubao },
  wetypeoffline: { name: "微信离线", short: "微信离线", desc: "微信输入法官方离线模型，本机运行，断网可用，不上传音频。", tags: ["离线", "约 100MB"], logo: wetype },
  all: { name: "多渠道", short: "多渠道", desc: "勾选的渠道同时识别、实时出字，说完在光标处挑选最满意的一条上屏。", tags: ["并行", "流式候选"], logo: "" },
};

/** 需要下载模型的本地渠道及下载体积 */
export const LOCAL: Partial<Record<Channel, string>> = { offline: "约 190MB", wetypeoffline: "约 100MB" };

/** 需要登录官方账号的渠道：账号名与手动粘贴时要找的 Cookie */
export const LOGIN: Partial<Record<Channel, { account: string; cookie: string }>> = {
  qwenapp: { account: "千问", cookie: "浏览器登录 qianwen.com 后，从开发者工具的 Cookie 里复制 tongyi_sso_ticket 的值" },
  bageshuo: { account: "有道", cookie: "浏览器登录有道后，从开发者工具的 Cookie 里复制 DICT_PERS 的值" },
};

/** 根据平台与主题设置 html class */
export function applyLook(platform: string, theme: string) {
  const root = document.documentElement;
  root.classList.toggle("mac", platform === "mac");
  root.classList.toggle("win", platform === "win");
  const dark = theme === "dark" || (theme === "system" && matchMedia("(prefers-color-scheme: dark)").matches);
  root.classList.toggle("dark", dark);
}

export function esc(s: string) {
  return s.replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c]!);
}

/** 定稿与中间结果比对，标出新增/改动的字 */
export function diffMark(a: string, b: string): string {
  const A = [...a], B = [...b], n = A.length, m = B.length;
  const d = Array.from({ length: n + 1 }, () => new Uint16Array(m + 1));
  for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--)
    d[i][j] = A[i] === B[j] ? d[i + 1][j + 1] + 1 : Math.max(d[i + 1][j], d[i][j + 1]);
  const keep = new Set<number>();
  let i = 0, j = 0;
  while (i < n && j < m) {
    if (A[i] === B[j]) { keep.add(j); i++; j++; } else if (d[i + 1][j] >= d[i][j + 1]) i++; else j++;
  }
  return B.map((c, k) => (keep.has(k) || /[，。、,. ]/.test(c) ? esc(c) : `<span class="chg">${esc(c)}</span>`)).join("");
}
