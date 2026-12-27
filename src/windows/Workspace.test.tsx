import { invoke } from "@tauri-apps/api/core";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { Workspace } from "./Workspace";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

const bridge = vi.mocked(invoke);
const state = {
  enabled: true,
  paused: false,
  denied: [],
  shortcut: "Ctrl+Shift+J",
  conflict: false,
  notice: "",
};
const samples = ["橙色纸船 07", "蓝色笔记 12"].map((text, id) => ({
  text,
  id: String(id),
  time: "2026-01-01T08:00:00Z",
  uses: 0,
}));

beforeEach(() => {
  bridge.mockReset();
  bridge.mockImplementation(async (command, args) => {
    if (command === "win_state") return state;
    if (command === "win_search") {
      const { query } = args as { query: string };
      return samples.filter((item) => item.text.includes(query));
    }
  });
});

describe("Windows preview", () => {
  it("C01 searches and sends only the selected id after composition", async () => {
    render(<Workspace quick />);
    const input = screen.getByRole("textbox");
    await screen.findByText(samples[1]?.text ?? "");
    expect(screen.getByRole("region", { name: "快速搜索，2 条" })).toBeInTheDocument();
    fireEvent.keyDown(input, { key: "ArrowDown" });
    fireEvent.keyDown(input, { key: "Enter", isComposing: true, keyCode: 229 });
    expect(bridge).not.toHaveBeenCalledWith("win_copy", expect.anything());
    fireEvent.input(input, { target: { value: "纸船" } });
    await screen.findByText(samples[0]?.text ?? "");
    expect(screen.getByRole("region", { name: "匹配结果，1 条" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "恢复到剪贴板" })).toBeEnabled();
    expect(screen.queryByText("蓝色笔记 12")).toBeNull();
    expect(bridge).toHaveBeenCalledWith("win_search", { view: "quick", query: "纸船", offset: 0 });
    fireEvent.keyDown(input, { key: "Enter" });
    await waitFor(() => expect(bridge).toHaveBeenCalledWith("win_copy", { id: "0" }));
    expect(navigator.clipboard.writeText).not.toHaveBeenCalled();
  });
  it("C01 waits for React to observe a programmatic input event before copying", async () => {
    render(<Workspace quick />);
    const input = screen.getByRole<HTMLInputElement>("textbox");
    await screen.findByText("蓝色笔记 12");
    expect(screen.getAllByRole("button", { name: "恢复到剪贴板" })).toHaveLength(2);
    // An automation client can update the DOM value tracker before input.
    // fireEvent.change alone bypasses this particular React failure mode.
    input.value = "笔记";
    fireEvent.input(input);
    await waitFor(() =>
      expect(bridge).toHaveBeenCalledWith("win_search", {
        view: "quick",
        query: "笔记",
        offset: 0,
      }),
    );
    expect(await screen.findByText("蓝色笔记 12")).toBeInTheDocument();
    expect(screen.queryByText("橙色纸船 07")).toBeNull();
    expect(screen.getAllByRole("button", { name: "恢复到剪贴板" })).toHaveLength(1);
    fireEvent.keyDown(input, { key: "Enter" });
    expect(bridge).toHaveBeenCalledWith("win_copy", { id: "1" });
  });

  it.each(["Enter", "button", "row"])(
    "blocks %s on a DOM-only edit until the query is refreshed",
    async (action) => {
      render(<Workspace quick />);
      const input = screen.getByRole<HTMLInputElement>("textbox");
      const first = await screen.findByText("橙色纸船 07");
      input.value = "笔记";
      if (action === "Enter") fireEvent.keyDown(input, { key: "Enter" });
      else if (action === "row") fireEvent.click(first);
      else
        fireEvent.click(screen.getAllByRole("button", { name: "恢复到剪贴板" })[0] as HTMLElement);
      expect(bridge).not.toHaveBeenCalledWith("win_copy", expect.anything());
      await waitFor(() =>
        expect(bridge).toHaveBeenCalledWith("win_search", {
          view: "quick",
          query: "笔记",
          offset: 0,
        }),
      );
    },
  );

  it("allows explicit keyboard selection and Escape without a write", async () => {
    render(<Workspace quick />);
    const input = screen.getByRole("textbox");
    await screen.findByText(samples[1]?.text ?? "");
    fireEvent.keyDown(input, { key: "Escape" });
    expect(bridge).toHaveBeenCalledWith("win_control", { action: "hide" });
    fireEvent.keyDown(input, { key: "ArrowDown" });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(bridge).toHaveBeenCalledWith("win_copy", { id: "1" });
  });
  it("requires an explicit opt-in and presents storage limits first", async () => {
    bridge.mockResolvedValueOnce({ ...state, enabled: false }).mockResolvedValueOnce([]);
    render(<Workspace quick={false} />);
    const enable = await screen.findByRole("button", { name: "启用采集" });
    expect(screen.getByText(/本机历史未加密/)).toBeInTheDocument();
    expect(bridge).not.toHaveBeenCalledWith("win_capture", expect.anything());
    fireEvent.click(enable);
    expect(bridge).toHaveBeenCalledWith("win_capture", { action: "enable" });
  });
  it("C06 requires confirmation for bulk removal", async () => {
    render(<Workspace quick={false} />);
    await screen.findByText(samples[0]?.text ?? "");
    fireEvent.click(screen.getByText("清空历史"));
    expect(bridge).not.toHaveBeenCalledWith("win_cleanup", expect.anything());
    fireEvent.click(screen.getByText("取消"));
    expect(bridge).not.toHaveBeenCalledWith("win_cleanup", expect.anything());
  });
  it("C06 exposes a loaded empty history after restart, distinct from loading", async () => {
    bridge.mockResolvedValueOnce(state).mockResolvedValueOnce([]);
    render(<Workspace quick={false} />);
    expect(screen.queryByRole("heading", { name: "暂无剪贴历史" })).toBeNull();
    expect(await screen.findByRole("heading", { name: "暂无剪贴历史" })).toBeVisible();
    expect(screen.getByRole("region", { name: "剪贴历史，0 条" })).toBeVisible();
    expect(screen.getByRole("button", { name: "清空历史" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "暂停采集" })).toBeEnabled();
    expect(screen.queryByRole("button", { name: "恢复到剪贴板" })).toBeNull();
  });
  it("C06 distinguishes the single bulk action from every individual trash button", async () => {
    let cleared = false;
    bridge.mockImplementation(async (command) => {
      if (command === "win_state") return state;
      if (command === "win_search") return cleared ? [] : samples;
      if (command === "win_cleanup") cleared = true;
    });
    render(<Workspace quick={false} />);
    await screen.findByText("橙色纸船 07");
    fireEvent.click(screen.getByRole("button", { name: "清空历史" }));
    expect(screen.getByText("将全部历史移入回收站？")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "移入回收站" })).toHaveLength(2);
    fireEvent.click(screen.getByRole("button", { name: "全部移入回收站" }));
    expect(screen.queryByRole("button", { name: "全部移入回收站" })).toBeNull();
    expect(await screen.findByText("暂无剪贴历史")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "移入回收站" })).toBeNull();
    expect(bridge.mock.calls.filter(([name]) => name === "win_cleanup")).toEqual([
      ["win_cleanup", { action: "clear", id: "" }],
    ]);
  });
  it.each([
    ["win_state", "startup", "本地服务初始化失败"],
    ["win_state", "synthetic private detail", "采集状态读取失败"],
    ["win_search", "synthetic private detail", "历史查询失败"],
    ["win_control", "synthetic private detail", "窗口就绪确认失败"],
  ])("C06 keeps a failed %s inert until manual retry (%s)", async (failed, cause, label) => {
    let fail = true;
    bridge.mockImplementation(async (command) => {
      if (fail && command === failed) throw new Error(cause);
      if (command === "win_state") return state;
      if (command === "win_search") return [];
    });
    if (cause === "startup") bridge.mockRejectedValueOnce(cause);
    render(<Workspace quick={false} />);
    expect(await screen.findByRole("heading", { name: label })).toBeVisible();
    expect(screen.getByText("本地数据读取失败，请重试")).toBeVisible();
    expect(screen.queryByText(/synthetic private detail/)).toBeNull();
    expect(screen.queryByText("暂无剪贴历史")).toBeNull();
    expect(bridge.mock.calls.filter(([command]) => command === failed)).toHaveLength(1);
    fail = false;
    fireEvent.click(screen.getByRole("button", { name: "重试" }));
    expect(await screen.findByText("暂无剪贴历史")).toBeVisible();
    expect(bridge.mock.calls.filter(([command]) => command === failed)).toHaveLength(2);
    expect(screen.queryByText(label)).toBeNull();
  });
  it("C06 both windows wait for acknowledgement and ignore superseded startup rows", async () => {
    const acks: (() => void)[] = [];
    bridge.mockImplementation(async (command, args) => {
      if (command === "win_state") return state;
      if (command === "win_search") return (args as { query: string }).query ? [] : samples;
      if (command === "win_control") return new Promise<void>((done) => acks.push(done));
    });
    render(<Workspace quick={false} />);
    render(<Workspace quick />);
    await waitFor(() => expect(acks).toHaveLength(2));
    expect(screen.queryByText("蓝色笔记 12")).toBeNull();
    fireEvent.change(screen.getAllByRole("textbox")[0] as HTMLElement, { target: { value: "新" } });
    await act(async () => {
      for (const done of acks.splice(0)) done();
    });
    await screen.findByText("没有匹配的记录");
    expect(screen.getAllByText("蓝色笔记 12")).toHaveLength(1);
    expect(screen.getByRole("region", { name: "快速搜索，2 条" })).toBeVisible();
    expect(screen.queryByRole("region", { name: "匹配结果，2 条" })).toBeNull();
  });

  it("C07 still opens Quick Paste and offers a new key after conflict", async () => {
    bridge.mockResolvedValueOnce({ ...state, conflict: true }).mockResolvedValueOnce([]);
    render(<Workspace quick={false} />);
    const warning = await screen.findByText(/快捷键不可用/);
    fireEvent.click(screen.getByText("快速搜索"));
    expect(bridge).toHaveBeenCalledWith("win_control", { action: "quick" });
    fireEvent.click(warning);
    fireEvent.change(screen.getByLabelText("快捷键"), { target: { value: "Ctrl+Alt+Q" } });
    fireEvent.click(screen.getByText("应用快捷键"));
    expect(bridge).toHaveBeenCalledWith("win_shortcut", { shortcut: "Ctrl+Alt+Q" });
  });
  it("C07 distinguishes a pending selection from a saved binding across navigation", async () => {
    let saved = false;
    bridge.mockImplementation(async (command) => {
      if (command === "win_state")
        return saved
          ? state
          : { ...state, conflict: true, shortcut: "CommandOrControl+Shift+Space" };
      if (command === "win_search") return [];
      if (command === "win_shortcut") saved = true;
    });
    render(<Workspace quick={false} />);
    fireEvent.click(await screen.findByRole("button", { name: /快捷键不可用/ }));
    fireEvent.change(screen.getByRole("combobox", { name: "快捷键" }), {
      target: { value: "Ctrl+Shift+J" },
    });
    const binding = { name: "已生效 Ctrl + Shift + J" };
    expect(screen.getByRole("status", { name: "待应用 Ctrl + Shift + J" })).toBeVisible();
    expect(screen.queryByRole("status", binding)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "应用快捷键" }));
    expect(await screen.findByRole("status", binding)).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "剪贴历史" }));
    expect(
      await screen.findByRole("button", { name: /快速搜索 Ctrl \+ Shift \+ J/ }),
    ).toBeEnabled();
    expect(screen.queryByText(/快捷键不可用/)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "偏好设置" }));
    expect(await screen.findByRole("status", binding)).toBeVisible();
    expect(bridge.mock.calls.filter(([name]) => name === "win_shortcut")).toEqual([
      ["win_shortcut", { shortcut: "Ctrl+Shift+J" }],
    ]);
  });
});
