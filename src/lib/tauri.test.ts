import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const { invokeMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: invokeMock,
}));

import { formatBytes, IpcError, invokeWithTimeout, parseIpcError } from "./tauri";

describe("tauri IPC client", () => {
  beforeEach(() => {
    invokeMock.mockReset();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("resolves with backend value when invoke succeeds", async () => {
    invokeMock.mockResolvedValueOnce({ ok: true });
    const result = await invokeWithTimeout<{ ok: boolean }>("cmd_test", {
      id: 1,
    });
    expect(result).toEqual({ ok: true });
    expect(invokeMock).toHaveBeenCalledWith("cmd_test", { id: 1 });
  });

  it("rejects with IpcError TIMEOUT when command exceeds timeoutMs", async () => {
    vi.useFakeTimers();
    invokeMock.mockImplementationOnce(() => new Promise(() => {}));

    const promise = invokeWithTimeout("cmd_slow", undefined, 2500);
    const expectation = expect(promise).rejects.toMatchObject({
      name: "IpcError",
      code: "TIMEOUT",
      command: "cmd_slow",
    });

    await vi.advanceTimersByTimeAsync(2500);
    await expectation;
  });

  it("wraps backend string and structured errors into IpcError", async () => {
    invokeMock.mockRejectedValueOnce("Access is denied while writing registry");
    await expect(invokeWithTimeout("cmd_tweak")).rejects.toMatchObject({
      name: "IpcError",
      code: "PERMISSION_DENIED",
      command: "cmd_tweak",
      message: "Access is denied while writing registry",
    });

    invokeMock.mockRejectedValueOnce({
      code: "NOT_FOUND",
      message: "Backup id missing",
    });
    await expect(invokeWithTimeout("cmd_restore")).rejects.toMatchObject({
      name: "IpcError",
      code: "NOT_FOUND",
      command: "cmd_restore",
      message: "Backup id missing",
    });
  });

  it("returns existing IpcError untouched from parseIpcError", () => {
    const existing = new IpcError("cancelled", {
      code: "CANCELLED",
      command: "cmd_scan",
    });
    expect(parseIpcError("cmd_other", existing)).toBe(existing);
  });

  it("formats byte sizes cleanly", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1024)).toBe("1.0 KB");
    expect(formatBytes(1024 * 1024 * 2.5)).toBe("2.5 MB");
  });
});
