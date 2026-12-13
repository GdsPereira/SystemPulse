import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ConfirmDialog, ConfirmProvider, useConfirm } from "./ConfirmDialog";

function HookHarness() {
  const confirm = useConfirm();
  const [result, setResult] = useState("idle");

  const run = async () => {
    const accepted = await confirm({
      title: "Remover arquivo",
      description: "Esta ação moverá o item para a lixeira.",
      confirmLabel: "Remover",
      variant: "destructive",
    });
    setResult(accepted ? "confirmed" : "cancelled");
  };

  return (
    <div>
      <button type="button" onClick={() => void run()}>
        Abrir confirmação
      </button>
      <span data-testid="result">{result}</span>
    </div>
  );
}

describe("ConfirmDialog", () => {
  afterEach(() => {
    cleanup();
  });

  it("renders alertdialog, closes on Escape, and handles confirm/cancel", () => {
    const onConfirm = vi.fn();
    const onCancel = vi.fn();

    render(
      <ConfirmDialog
        open={true}
        title="Confirmar limpeza"
        description="Deseja continuar?"
        confirmLabel="Executar"
        cancelLabel="Voltar"
        variant="destructive"
        onConfirm={onConfirm}
        onCancel={onCancel}
      />,
    );

    const dialog = screen.getByRole("alertdialog");
    expect(dialog).toHaveAttribute("aria-modal", "true");
    expect(screen.getByText("Confirmar limpeza")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Executar" })).toHaveClass("btn-danger");

    // Destructive variant focuses cancel button by default
    expect(screen.getByRole("button", { name: "Voltar" })).toHaveFocus();

    fireEvent.keyDown(document, { key: "Escape" });
    expect(onCancel).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole("button", { name: "Executar" }));
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it("supports async useConfirm() hook via ConfirmProvider", async () => {
    render(
      <ConfirmProvider>
        <HookHarness />
      </ConfirmProvider>,
    );

    fireEvent.click(screen.getByRole("button", { name: "Abrir confirmação" }));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Remover" }));
    expect(await screen.findByTestId("result")).toHaveTextContent("confirmed");
  });
});
