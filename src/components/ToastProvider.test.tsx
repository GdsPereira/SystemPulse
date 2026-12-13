import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ToastProvider, useToast } from "./ToastProvider";

function ToastHarness() {
  const toast = useToast();
  return (
    <div>
      <button
        type="button"
        onClick={() => toast.success("Operação concluída", { durationMs: 2000 })}
      >
        Success
      </button>
      <button type="button" onClick={() => toast.error("Falha crítica", { durationMs: 0 })}>
        Error
      </button>
    </div>
  );
}

describe("ToastProvider", () => {
  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  it("shows toasts in an aria-live polite region and auto-dismisses", () => {
    vi.useFakeTimers();

    render(
      <ToastProvider>
        <ToastHarness />
      </ToastProvider>,
    );

    fireEvent.click(screen.getByRole("button", { name: "Success" }));
    expect(screen.getByText("Operação concluída")).toBeInTheDocument();
    expect(screen.getByRole("status")).toBeInTheDocument();

    act(() => {
      vi.advanceTimersByTime(2000);
    });
    expect(screen.queryByText("Operação concluída")).not.toBeInTheDocument();
  });

  it("allows manual dismissal of error toasts", () => {
    render(
      <ToastProvider>
        <ToastHarness />
      </ToastProvider>,
    );

    fireEvent.click(screen.getByRole("button", { name: "Error" }));
    expect(screen.getByRole("alert")).toHaveTextContent("Falha crítica");

    fireEvent.click(screen.getByRole("button", { name: "Fechar notificação" }));
    expect(screen.queryByText("Falha crítica")).not.toBeInTheDocument();
  });
});
