import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  ArrowLeft,
  ArrowRight,
  Check,
  ChevronRight,
  ClipboardList,
  Copy,
  History,
  Keyboard,
  LockKeyhole,
  Pause,
  Play,
  Power,
  RotateCcw,
  Search,
  Settings2,
  ShieldCheck,
  Trash2,
  X,
  Zap,
} from "lucide-react";
import { type KeyboardEvent, useCallback, useEffect, useRef, useState } from "react";

type Status = {
  enabled: boolean;
  paused: boolean;
  denied: string[];
  shortcut: string;
  conflict: boolean;
  notice: string;
};
type Row = { id: string; text: string; time: string; uses: number };
type View = "history" | "bin" | "quick" | "settings";
const keys = [
  "CommandOrControl+Shift+Space",
  "Ctrl+Shift+V",
  "Ctrl+Shift+J",
  "Ctrl+Alt+Q",
  "Ctrl+Alt+Space",
];
const displayKey = (key: string) =>
  key.replace("CommandOrControl", "Ctrl").replace("Space", "空格").replaceAll("+", " + ");
const labels = { history: "剪贴历史", bin: "回收站", settings: "偏好设置", quick: "快速搜索" };
const warnings: Record<string, string> = {
  busy: "剪贴板正被占用，请稍后重试",
  unknown: "无法识别来源，本次已跳过",
  conflict: "快捷键被占用或不可用，请换一个组合",
  invalid: "请检查进程名或快捷键设置",
  missing: "此记录已移除，请重新选择",
  skipped: "内容超限或无法保存，本次已跳过",
  write: "无法写入剪贴板，请重试",
};
const confirms = {
  clear: "将全部历史移入回收站？",
  empty: "永久删除回收站中的全部记录？",
  delete: "永久删除这条记录？",
};
type Confirmation = { action: keyof typeof confirms; id: string };
type Run = (name: string, args: Record<string, unknown>, success?: string) => Promise<void>;
const control = (action: string) => invoke("win_control", { action });
// Only fixed stage labels can reach the page or accessibility provider.
class LoadFailure extends Error {}
function atStage(label: string) {
  return (cause: unknown): never => {
    throw new LoadFailure(cause === "startup" ? "本地服务初始化失败" : label);
  };
}
const formatTime = new Intl.DateTimeFormat("zh-CN", {
  month: "numeric",
  day: "numeric",
  hour: "2-digit",
  minute: "2-digit",
  hour12: false,
});

function Preferences({ state, run }: { state: Status; run: Run }) {
  const [key, setKey] = useState(state.shortcut);
  const [denied, setDenied] = useState(state.denied.join("\n"));
  const binding =
    key !== state.shortcut
      ? `待应用 ${displayKey(key)}`
      : state.conflict
        ? "当前快捷键不可用"
        : `已生效 ${displayKey(key)}`;
  return (
    <section className="preferences">
      <h2>
        <Keyboard /> 快速搜索快捷键
      </h2>
      <p>选中记录后按回车恢复到剪贴板，再到目标应用按 Ctrl + V。</p>
      <div className="line">
        <select aria-label="快捷键" value={key} onChange={(e) => setKey(e.target.value)}>
          {keys.map((k) => (
            <option key={k} value={k}>
              {displayKey(k)}
            </option>
          ))}
        </select>
        <button
          type="button"
          className="primary"
          onClick={() => run("win_shortcut", { shortcut: key }, "快捷键已生效")}
        >
          应用快捷键
        </button>
        <span className="binding" role="status" aria-label={binding}>
          {binding}
        </span>
      </div>
      {state.conflict && <p className="warning">{warnings.conflict}。仍可通过托盘搜索。</p>}
      <h2>
        <ShieldCheck /> 排除来源
      </h2>
      <p>
        每行填写一个进程名，例如
        ExampleVault.exe。留空表示不排除。设置后，来源未知的复制也会跳过。系统代理可能遮蔽真正来源，处理隐私信息前请暂停采集。
      </p>
      <textarea
        spellCheck={false}
        aria-label="排除来源"
        placeholder="进程名，每行一个"
        value={denied}
        onChange={(e) => setDenied(e.target.value)}
      />
      <button
        type="button"
        className="secondary"
        onClick={() =>
          run(
            "win_exclude",
            {
              denied: denied
                .split("\n")
                .map((n) => n.trim())
                .filter(Boolean),
            },
            "排除列表已保存",
          )
        }
      >
        保存排除列表
      </button>
      <h2>
        <LockKeyhole /> 本地数据
      </h2>
      <p>
        仅采集新复制的普通文本，自动跳过部分敏感格式。筛查可能遗漏。历史以未加密的 SQLite
        文件保存在本机，默认保留 30 天，最多 5,000 条。移入回收站的内容最多保留 7 天。
      </p>
      <button type="button" className="secondary" onClick={() => control("quit")}>
        <Power /> 退出 ClipRiva
      </button>
    </section>
  );
}

export function Workspace({ quick }: { quick: boolean }) {
  const [view, setView] = useState<View>(quick ? "quick" : "history");
  const [status, setStatus] = useState<Status>();
  const [query, setQuery] = useState("");
  const [offset, setOffset] = useState(0);
  const [rows, setRows] = useState<Row[]>([]);
  const [selected, setSelected] = useState(0);
  const [message, setMessage] = useState("");
  const [failure, setFailure] = useState("");
  const [confirmation, setConfirmation] = useState<Confirmation>();
  const [revision, setRevision] = useState(0);
  const [phase, setPhase] = useState<"loading" | "ready" | LoadFailure>("loading");
  const loaded = phase === "ready";
  const loadFailed = phase instanceof LoadFailure;
  const generation = useRef(0);
  const input = useRef<HTMLInputElement>(null);
  const active = useRef<HTMLButtonElement>(null);
  const ready = useRef(false);
  const copying = useRef(false);
  const inBin = view === "bin";
  const settings = view === "settings";
  const running = status?.enabled && !status.paused;
  const refresh = useCallback(() => {
    // Invalidate even same-query handlers immediately, before React commits
    // the next render or cleans up the last in-flight request.
    generation.current += 1;
    setRevision(generation.current);
    setPhase("loading");
    setRows([]);
    setSelected(0);
    setFailure("");
    setConfirmation(undefined);
  }, []);
  function page(start: number) {
    setOffset(start);
    refresh();
  }
  const search = useCallback(
    (value: string) => {
      setQuery(value);
      setOffset(0);
      refresh();
    },
    [refresh],
  );
  function navigate(next: View) {
    setView(next);
    search("");
  }
  const run: Run = async (name, args, success) => {
    try {
      setFailure("");
      await invoke(name, args);
      if (success) setMessage(success);
      if (name === "win_cleanup") setOffset(0);
      refresh();
    } catch (err) {
      setFailure(warnings[String(err)] ?? "操作未完成，请重试");
    }
  };
  useEffect(() => {
    const listeners = [listen("history-changed", refresh)];
    if (quick)
      listeners.push(
        listen("quick-paste-opened", () => {
          search("");
          requestAnimationFrame(() => input.current?.focus());
        }),
      );
    return () => {
      for (const listener of listeners) void listener.then((stop) => stop());
    };
  }, [quick, refresh, search]);
  useEffect(() => {
    if (!message) return;
    const timer = window.setTimeout(() => setMessage(""), 2600);
    return () => window.clearTimeout(timer);
  }, [message]);
  useEffect(() => {
    let disposed = false;
    const current = () => !disposed && revision === generation.current;
    const load = async () => {
      try {
        const [state, items] = await Promise.all([
          invoke<Status>("win_state").catch(atStage("采集状态读取失败")),
          view === "settings"
            ? Promise.resolve([])
            : invoke<Row[]>("win_search", { view, query, offset }).catch(atStage("历史查询失败")),
        ]);
        if (!current()) return;
        if (!ready.current) {
          await control("ready").catch(atStage("窗口就绪确认失败"));
          ready.current = true;
          if (!current()) return;
        }
        setStatus(state);
        setRows(items);
        setPhase("ready");
      } catch (error) {
        if (!current()) return;
        setRows([]);
        setSelected(0);
        setPhase(error instanceof LoadFailure ? error : new LoadFailure("本地加载失败"));
      }
    };
    const timer = window.setTimeout(load, query ? 80 : 0);
    return () => {
      disposed = true;
      window.clearTimeout(timer);
    };
  }, [view, query, offset, revision]);
  useEffect(() => {
    if (selected >= 0 && loaded) active.current?.scrollIntoView?.({ block: "nearest" });
  }, [selected, loaded]);
  // Some accessibility edits update the DOM before React observes an event.
  // An unconfirmed edit must never apply an action to the previous query.
  function queryIsCurrent() {
    const value = input.current?.value;
    if (value === undefined || value === query) return true;
    search(value);
    return false;
  }
  async function copy(row: Row) {
    if (!loaded || inBin || revision !== generation.current || copying.current || !queryIsCurrent())
      return;
    copying.current = true;
    await run("win_copy", { id: row.id }, quick ? undefined : "已恢复到剪贴板，请按 Ctrl + V 粘贴");
    copying.current = false;
  }
  function keydown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.nativeEvent.isComposing || event.keyCode === 229) return;
    const row = rows[selected];
    if (event.key === "Escape") {
      if (quick) void control("hide");
      else search("");
    } else if (event.key === "Enter" && !queryIsCurrent()) {
      event.preventDefault();
      return;
    } else if (row && loaded && revision === generation.current) {
      if (event.key === "Enter") void copy(row);
      else if (event.key === "ArrowDown") setSelected(Math.min(rows.length - 1, selected + 1));
      else if (event.key === "ArrowUp") setSelected(Math.max(0, selected - 1));
      else return;
    } else return;
    event.preventDefault();
  }
  const opt = status && !status.enabled;
  const notice = loadFailed
    ? "本地数据读取失败，请重试"
    : failure || message || warnings[status?.notice ?? ""] || (phase === "loading" && "正在读取…");
  return (
    <div className={quick ? "shell quick" : "shell"}>
      {!quick && (
        <aside>
          <div className="brand">
            <span>
              <ClipboardList />
            </span>
            ClipRiva
          </div>
          <nav>
            <button
              type="button"
              className={view === "history" ? "chosen" : ""}
              onClick={() => navigate("history")}
            >
              <History />
              剪贴历史
            </button>
            <button type="button" className={inBin ? "chosen" : ""} onClick={() => navigate("bin")}>
              <Trash2 />
              回收站
            </button>
          </nav>
          <div className="spacer" />
          {status && (
            <div className="capture">
              <span>
                <i className={running ? "live" : ""} />
                {opt ? "尚未启用" : running ? "正在采集" : "采集已暂停"}
              </span>
              {status.enabled && (
                <button type="button" onClick={() => run("win_capture", { action: "toggle" })}>
                  {running ? <Pause /> : <Play />}
                  {running ? "暂停采集" : "恢复采集"}
                </button>
              )}
            </div>
          )}
          <button
            type="button"
            className={settings ? "chosen" : ""}
            onClick={() => navigate("settings")}
          >
            <Settings2 />
            偏好设置
          </button>
        </aside>
      )}
      <main>
        {!quick && (
          <header>
            <h1>{labels[view]}</h1>
            <div className="spacer" />
            {!settings && (
              <button type="button" className="secondary" onClick={() => control("quick")}>
                <Zap />
                快速搜索 {status && !status.conflict && <kbd>{displayKey(status.shortcut)}</kbd>}
              </button>
            )}
          </header>
        )}
        {opt && !quick && !settings && !inBin && (
          <section className="consent">
            <LockKeyhole />
            <div>
              <strong>由你决定何时开始记录</strong>
              <p>
                启用后只收录新复制的普通文本。本机历史未加密，敏感过滤可能遗漏。默认保存 30
                天，可随时暂停。
              </p>
            </div>
            <button
              type="button"
              className="primary"
              onClick={() => run("win_capture", { action: "enable" })}
            >
              启用采集
            </button>
          </section>
        )}
        {status?.conflict && !settings && !quick && (
          <button type="button" className="warning" onClick={() => navigate("settings")}>
            快捷键不可用，点此更改 <ChevronRight />
          </button>
        )}
        {settings && status && <Preferences state={status} run={run} />}
        {!settings && (
          <>
            {!inBin && (
              <div className="search">
                <Search />
                <input
                  ref={input}
                  type="text"
                  value={query}
                  spellCheck={false}
                  autoComplete="off"
                  maxLength={500}
                  aria-label="搜索历史"
                  placeholder={quick ? "快速搜索剪贴历史" : "搜索文本…"}
                  onKeyDown={keydown}
                  onInput={(e) => search(e.currentTarget.value)}
                  onChange={(e) => {
                    // React dispatches onChange for native input events too.
                    if (e.nativeEvent.type === "change" && e.currentTarget.value !== query) {
                      search(e.currentTarget.value);
                    }
                  }}
                />
                {query && (
                  <button
                    type="button"
                    aria-label="清除搜索"
                    onClick={() => {
                      search("");
                      input.current?.focus();
                    }}
                  >
                    <X />
                  </button>
                )}
                {quick && (
                  <button type="button" onClick={() => control("hide")}>
                    <kbd>Esc</kbd>
                  </button>
                )}
              </div>
            )}
            {!quick && (
              <div className="tools">
                <span>
                  {inBin ? "最近 500 条 · 最多保留 7 天" : query ? "搜索结果" : "最近复制"}
                </span>
                <div className="spacer" />
                <button
                  type="button"
                  disabled={!rows.length && !offset}
                  onClick={() => setConfirmation({ action: inBin ? "empty" : "clear", id: "" })}
                >
                  {inBin ? "清空回收站" : "清空历史"}
                </button>
              </div>
            )}
            {confirmation && (
              <div className="confirm">
                <strong>{confirms[confirmation.action]}</strong>
                <div className="spacer" />
                <button type="button" onClick={() => setConfirmation(undefined)}>
                  取消
                </button>
                <button
                  type="button"
                  className="danger"
                  onClick={() => {
                    void run("win_cleanup", confirmation);
                    setConfirmation(undefined);
                  }}
                >
                  {confirmation.action === "clear" ? "全部移入回收站" : "确认永久删除"}
                </button>
              </div>
            )}
            <section
              className="results"
              aria-label={
                loaded
                  ? `${query ? "匹配结果" : labels[view]}，${rows.length} 条`
                  : loadFailed
                    ? "读取失败"
                    : "正在读取"
              }
              aria-busy={phase === "loading"}
            >
              {loadFailed && (
                <div className="empty">
                  <h2>{phase.message}</h2>
                </div>
              )}
              {loaded && rows.length === 0 && (
                <div className="empty">
                  {inBin ? <Trash2 /> : <ClipboardList />}
                  <h2>
                    {inBin
                      ? "回收站为空"
                      : query
                        ? "没有匹配的记录"
                        : offset
                          ? "已到最后一页"
                          : "暂无剪贴历史"}
                  </h2>
                  {!inBin && !query && !offset && (
                    <p>
                      {opt
                        ? "请在主窗口启用采集"
                        : running
                          ? "复制一段普通文本，它会出现在这里"
                          : "恢复采集后，新复制的文本会出现在这里"}
                    </p>
                  )}
                  {quick && (
                    <button type="button" onClick={() => control("main")}>
                      打开主窗口 <ChevronRight />
                    </button>
                  )}
                </div>
              )}
              {rows.map((row, i) => (
                <article className={selected === i && !inBin ? "selected" : ""} key={row.id}>
                  <button
                    type="button"
                    className="record"
                    ref={i === selected ? active : null}
                    disabled={inBin}
                    onClick={() => copy(row)}
                  >
                    <span dir="auto">{row.text}</span>
                    <small>
                      {formatTime.format(new Date(row.time))}
                      {row.uses > 0 && `  ·  已使用 ${row.uses} 次`}
                    </small>
                  </button>
                  {inBin ? (
                    <button
                      type="button"
                      aria-label="还原"
                      onClick={() => run("win_cleanup", { action: "undo", id: row.id }, "已还原")}
                    >
                      <RotateCcw />
                    </button>
                  ) : (
                    <button
                      type="button"
                      aria-label="恢复到剪贴板"
                      title="恢复到剪贴板"
                      onClick={() => copy(row)}
                    >
                      <Copy />
                    </button>
                  )}
                  {!quick && (
                    <button
                      type="button"
                      aria-label={inBin ? "永久删除" : "移入回收站"}
                      onClick={() =>
                        inBin
                          ? setConfirmation({ action: "delete", id: row.id })
                          : run("win_cleanup", { action: "trash", id: row.id }, "已移入回收站")
                      }
                    >
                      <Trash2 />
                    </button>
                  )}
                </article>
              ))}
            </section>
          </>
        )}
        <footer>
          <span role="status">
            {message && !failure && loaded && <Check />}
            {notice ||
              (quick
                ? "↑ ↓ 选择　回车恢复　Ctrl + V 手动粘贴"
                : settings
                  ? "Windows 纯文本预览版 · 仅限本机"
                  : inBin
                    ? "永久删除后无法从应用恢复"
                    : "点击记录恢复到剪贴板，再按 Ctrl + V 粘贴")}
          </span>
          <div className="spacer" />
          {loadFailed && (
            <button type="button" onClick={refresh}>
              重试
            </button>
          )}
          {view === "history" && (offset > 0 || rows.length === 50) && (
            <>
              <button
                type="button"
                aria-label="上一页"
                disabled={offset === 0}
                onClick={() => page(offset - 50)}
              >
                <ArrowLeft />
              </button>
              {offset / 50 + 1}
              <button
                type="button"
                aria-label="下一页"
                disabled={rows.length < 50}
                onClick={() => page(offset + 50)}
              >
                <ArrowRight />
              </button>
            </>
          )}
          {quick && (
            <button type="button" onClick={() => control("main")}>
              主窗口 <ChevronRight />
            </button>
          )}
        </footer>
      </main>
    </div>
  );
}
