import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ConfirmProvider } from "../components/ConfirmDialog";
import { ToastProvider } from "../components/ToastProvider";
import type { CleanPreview, CleanReport } from "../types";
import { CleanerPage } from "./CleanerPage";

const { scanCleanerMock, executeCleanerMock } = vi.hoisted(() => ({
  scanCleanerMock: vi.fn<() => Promise<CleanPreview>>(),
  executeCleanerMock: vi.fn<(ids: string[]) => Promise<CleanReport>>(),
}));

vi.mock("../lib/tauri", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../lib/tauri")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      scanCleaner: scanCleanerMock,
      executeCleaner: executeCleanerMock,
    },
  };
});

const SAMPLE_PREVIEW: CleanPreview = {
  total_reclaimable_bytes: 15_000_000,
  total_files: 57,
  total_registry_issues: 0,
  categories: [
    {
      id: "user_temp",
      name: "Temporários do Usuário",
      description: "Arquivos temporários em %TEMP%",
      risk_level: "safe",
      item_count: 42,
      bytes: 5_000_000,
      requires_admin: false,
      selected_by_default: true,
      browser_running: false,
      paths: ["C:\\Users\\Test\\AppData\\Local\\Temp"],
    },
    {
      id: "win_update_cache",
      name: "Cache do Windows Update",
      description: "Arquivos baixados em SoftwareDistribution",
      risk_level: "safe",
      item_count: 15,
      bytes: 10_000_000,
      requires_admin: true,
      selected_by_default: true,
      browser_running: false,
      paths: ["C:\\Windows\\SoftwareDistribution\\Download"],
    },
  ],
  registry_findings: [],
};

const SAMPLE_REPORT: CleanReport = {
  bytes_freed: 5_000_000,
  files_deleted: 42,
  files_skipped_locked: 0,
  registry_removed: 0,
  registry_skipped: 0,
  reg_backup_id: null,
  messages: [],
};

function renderWithProviders(isElevated: boolean) {
  return render(
    <ToastProvider>
      <ConfirmProvider>
        <CleanerPage isElevated={isElevated} />
      </ConfirmProvider>
    </ToastProvider>,
  );
}

describe("CleanerPage", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    scanCleanerMock.mockResolvedValue(SAMPLE_PREVIEW);
    executeCleanerMock.mockResolvedValue(SAMPLE_REPORT);
  });

  afterEach(() => {
    cleanup();
  });

  it("gates admin categories when not elevated and selects them when isElevated becomes true", async () => {
    const { rerender } = renderWithProviders(false);

    const userCheckbox = await screen.findByLabelText("Selecionar Temporários do Usuário");
    const adminCheckbox = screen.getByLabelText("Selecionar Cache do Windows Update");

    expect(userCheckbox).toBeEnabled();
    expect(userCheckbox).toBeChecked();
    expect(adminCheckbox).toBeDisabled();
    expect(adminCheckbox).not.toBeChecked();

    rerender(
      <ToastProvider>
        <ConfirmProvider>
          <CleanerPage isElevated={true} />
        </ConfirmProvider>
      </ToastProvider>,
    );

    await waitFor(() => {
      expect(adminCheckbox).toBeEnabled();
      expect(adminCheckbox).toBeChecked();
    });
  });

  it("requires confirmation modal before executing clean and aborts on cancel", async () => {
    renderWithProviders(false);

    await screen.findByLabelText("Selecionar Temporários do Usuário");
    const cleanBtn = screen.getByRole("button", { name: /Limpar Selecionados/i });

    // Open modal and cancel
    fireEvent.click(cleanBtn);
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(executeCleanerMock).not.toHaveBeenCalled();

    // Open modal and confirm
    fireEvent.click(cleanBtn);
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Limpar agora" }));

    await waitFor(() => {
      expect(executeCleanerMock).toHaveBeenCalledTimes(1);
      expect(executeCleanerMock).toHaveBeenCalledWith(["user_temp"]);
    });
    expect(await screen.findByRole("status")).toHaveTextContent(/Limpeza concluída:/i);
  });

  it("shows an error toast when scanCleaner or executeCleaner fails", async () => {
    scanCleanerMock.mockRejectedValueOnce(new Error("Falha simulada no disco"));
    renderWithProviders(false);

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(/Falha simulada no disco/i);
  });
});
