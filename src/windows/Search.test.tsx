import { invoke } from "@tauri-apps/api/core";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { Workspace } from "./Workspace";

const callbacks = vi.hoisted(() => new Map<string, () => void>());
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name, fn) => {
    callbacks.set(name, fn);
    return () => callbacks.delete(name);
  }),
}));

const bridge = vi.mocked(invoke);
const latest = { id: "new", text: "示例甲", time: "2026-10-01T00:03:00Z", uses: 0 };
const older = { ...latest, id: "old", text: "示例乙" };
const failure = "本地数据读取失败，请重试";
let rows = [latest, older];
type Items = typeof rows;
const search = vi.fn<(query: string, offset: number) => Promise<Items>>();

beforeEach(() => {
  callbacks.clear();
  rows = [latest, older];
  search
    .mockReset()
    .mockImplementation(async (query, offset) =>
      rows.filter((row) => row.text.includes(query)).slice(offset, offset + 50),
    );
  bridge.mockReset().mockImplementation(async (name, args) => {
    if (name === "win_state") {
      return {
        enabled: true,
        paused: false,
        denied: [],
        shortcut: "Ctrl+Shift+J",
        conflict: false,
        notice: "",
      };
    }
    if (name === "win_search") {
      const { query, offset } = args as { query: string; offset: number };
      return search(query, offset);
    }
  });
});

// Resolve IPC calls explicitly. A slow runner must never race the test's timer.
function holdNext() {
  let resolve!: (items: Items) => void;
  let reject!: (error: Error) => void;
  const pending = new Promise<Items>((done, fail) => {
    resolve = done;
    reject = fail;
  });
  const start = vi.fn(() => pending);
  search.mockImplementationOnce(start);
  return {
    started: () => waitFor(() => expect(start).toHaveBeenCalledTimes(1)),
    finish: (items: Items) => act(async () => resolve(items)),
    fail: () => act(async () => reject(new Error("synthetic failure"))),
  };
}

const press = (box: HTMLElement, key = "Enter") => fireEvent.keyDown(box, { key });
const button = (name: string) => screen.getByRole("button", { name });
const reopen = () => act(() => callbacks.get("quick-paste-opened")?.());
const copies = () =>
  bridge.mock.calls.filter(([name]) => name === "win_copy").map(([, args]) => args);

async function filter(quick = true) {
  render(<Workspace quick={quick} />);
  await screen.findByText(latest.text);
  const box = screen.getByRole("textbox");
  fireEvent.change(box, { target: { value: "乙" } });
  await screen.findByText(older.text);
  expect(screen.queryByText(latest.text)).toBeNull();
  return box;
}

function assertUnavailable(box: HTMLElement) {
  press(box);
  expect(copies()).toEqual([]);
  expect(screen.queryByText(older.text)).toBeNull();
  expect(screen.queryByRole("button", { name: "恢复到剪贴板" })).toBeNull();
}

it("ignores IME Enter and restores only a confirmed match", async () => {
  const box = await filter();
  fireEvent.keyDown(box, { key: "Enter", isComposing: true });
  fireEvent.keyDown(box, { key: "Enter", keyCode: 229 });
  expect(copies()).toEqual([]);
  press(box);
  expect(copies()).toEqual([{ id: "old" }]);
  expect(navigator.clipboard.writeText).not.toHaveBeenCalled();
});

it("blocks the old selection during debounce and while a typed query is pending", async () => {
  const box = await filter();
  const next = holdNext();
  fireEvent.change(box, { target: { value: "甲" } });
  assertUnavailable(box);
  await next.started();
  assertUnavailable(box);
  press(box, "Escape");
  expect(bridge).toHaveBeenCalledWith("win_control", { action: "hide" });
  await next.finish([latest]);
});

it.each(["open", "clear", "escape"])("resets on %s and waits for fresh results", async (action) => {
  const box = await filter(action !== "escape");
  const next = holdNext();
  if (action === "open") reopen();
  else if (action === "clear") fireEvent.click(button("清除搜索"));
  else press(box, "Escape");
  expect(box).toHaveValue("");
  assertUnavailable(box);
  await next.started();
  expect(search).toHaveBeenLastCalledWith("", 0);
  assertUnavailable(box);
  await next.finish(rows);
  await screen.findByText(latest.text);
  press(box);
  expect(copies()).toEqual([{ id: "new" }]);
});

it("keeps a failed refresh inert and allows retrying the latest search", async () => {
  const box = await filter();
  search.mockRejectedValueOnce(new Error("synthetic failure"));
  reopen();
  await screen.findByText(failure);
  assertUnavailable(box);
  const next = holdNext();
  fireEvent.click(button("重试"));
  await next.started();
  assertUnavailable(box);
  await next.finish(rows);
  expect(screen.queryByText(failure)).toBeNull();
  fireEvent.click(screen.getByText(latest.text));
  expect(copies()).toEqual([{ id: "new" }]);
});

it("invalidates row, icon and keyboard handlers even before the new render", async () => {
  const box = await filter();
  const record = screen.getByText(older.text);
  const icon = button("恢复到剪贴板");
  const next = holdNext();
  act(() => {
    callbacks.get("history-changed")?.();
    fireEvent.click(record);
    fireEvent.click(icon);
    press(box);
  });
  expect(copies()).toEqual([]);
  await next.started();
  assertUnavailable(box);
  await next.finish([older]);
  fireEvent.click(button("恢复到剪贴板"));
  expect(copies()).toEqual([{ id: "old" }]);
});

it.each(["success", "error"])(
  "ignores late %s from an earlier identical query",
  async (outcome) => {
    const box = await filter();
    const stale = holdNext();
    reopen();
    await stale.started();
    const newer = holdNext();
    reopen();
    await newer.started();
    await newer.finish([latest]);
    if (outcome === "success") await stale.finish([older]);
    else await stale.fail();
    expect(screen.queryByText(failure)).toBeNull();
    expect(screen.queryByText(older.text)).toBeNull();
    press(box);
    expect(copies()).toEqual([{ id: "new" }]);
  },
);

it("rejects a late success after the current request failed", async () => {
  const box = await filter();
  const stale = holdNext();
  reopen();
  await stale.started();
  search.mockRejectedValueOnce(new Error("synthetic failure"));
  reopen();
  await screen.findByText(failure);
  await stale.finish([older]);
  expect(screen.getByText(failure)).toBeInTheDocument();
  assertUnavailable(box);
});

it("clears history selection on page changes and discards a superseded page", async () => {
  rows = Array.from({ length: 51 }, (_, i) => ({ ...latest, id: String(i), text: `记录 ${i}` }));
  render(<Workspace quick={false} />);
  const box = screen.getByRole("textbox");
  await screen.findByText("记录 0");
  press(box, "ArrowDown");
  const next = holdNext();
  fireEvent.click(button("下一页"));
  await next.started();
  expect(search).toHaveBeenLastCalledWith("", 50);
  assertUnavailable(box);
  await next.finish(rows.slice(50));
  await screen.findByText("记录 50");
  const previous = holdNext();
  fireEvent.click(button("上一页"));
  await previous.started();
  assertUnavailable(box);
  fireEvent.change(box, { target: { value: "记录 2" } });
  await screen.findByText("记录 2");
  expect(search).toHaveBeenLastCalledWith("记录 2", 0);
  await previous.finish(rows.slice(0, 50));
  press(box);
  expect(copies()).toEqual([{ id: "2" }]);
});
