import { invoke } from "@tauri-apps/api/core";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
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
    fireEvent.keyDown(input, { key: "ArrowDown" });
    fireEvent.keyDown(input, { key: "Enter", isComposing: true, keyCode: 229 });
    expect(bridge).not.toHaveBeenCalledWith("win_copy", expect.anything());
    fireEvent.change(input, { target: { value: "纸船" } });
    await screen.findByText(samples[0]?.text ?? "");
    fireEvent.keyDown(input, { key: "Enter" });
    await waitFor(() => expect(bridge).toHaveBeenCalledWith("win_copy", { id: "0" }));
    expect(navigator.clipboard.writeText).not.toHaveBeenCalled();
  });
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
});
