import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ErrorBoundary } from "./ErrorBoundary";

const crashState = { shouldThrow: true };

function DynamicBoom() {
  if (crashState.shouldThrow) {
    throw new Error("Simulated render crash");
  }
  return <div>Conteúdo saudável</div>;
}

describe("ErrorBoundary", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    crashState.shouldThrow = true;
  });

  it("catches render errors, shows details, and recovers on reload click", () => {
    const consoleError = vi.spyOn(console, "error").mockImplementation(() => {});

    crashState.shouldThrow = true;

    render(
      <ErrorBoundary sectionName="Limpeza">
        <DynamicBoom />
      </ErrorBoundary>,
    );

    expect(screen.getByRole("alert")).toBeInTheDocument();
    expect(screen.getByText(/Ocorreu um erro em Limpeza/i)).toBeInTheDocument();
    expect(screen.getByText(/Simulated render crash/i)).toBeInTheDocument();
    expect(consoleError).toHaveBeenCalled();

    crashState.shouldThrow = false;
    fireEvent.click(screen.getByRole("button", { name: "Recarregar seção" }));

    expect(screen.getByText("Conteúdo saudável")).toBeInTheDocument();
  });
});
