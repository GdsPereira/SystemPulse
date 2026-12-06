# SystemPulse Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Construir a suíte **SystemPulse** em Rust + Tauri v2 + React 18 integrando manutenção completa do Windows (1-Click Care, Driver & Runtime Updater seguro, Deep Clean & Registro conservador, Startup/System Tuner, Caixa de Ferramentas) com o motor **GamePulse** como módulo nativo **Turbo / Game Boost**.

**Architecture:** Cargo Workspace modular em `src-tauri/crates/` (`pulse-common`, `pulse-safety`, `pulse-drivers`, `pulse-cleaner`, `pulse-tuner`, `pulse-gameboost`, `pulse-toolbox`) exposto via comandos IPC tipados e eventos streaming do Tauri v2 para uma UI React 18 + Tailwind inspirada no IObit Advanced SystemCare / Driver Booster (tema dark moderno). Toda operação destrutiva exige passagem prévia pela camada transacional `pulse-safety` (Ponto de Restauração, exportação `.inf`, backup `.reg` ou `snapshot.json`).

**Tech Stack:** Rust (2021 edition, `tokio`, `serde`, `serde_json`, `windows` 0.58+, `sysinfo`, `chrono`), Tauri v2 (`tray-icon`, `image-png`), React 18, TypeScript 5.6+, Vite 6, Tailwind CSS, `lucide-react`.

**Spec:** [`docs/superpowers/specs/2026-12-06-systempulse-design.md`](../specs/2026-12-06-systempulse-design.md)

## Global Constraints

- **Plataforma exclusiva:** Windows 10 (1909+) e Windows 11 (x64), toolchain `stable-x86_64-pc-windows-msvc`.
- **Zero "Snake Oil" e Zero Drivers Não Assinados:** Apenas drivers WHQL via Windows Update Agent COM, provedores oficiais NVIDIA/AMD/Intel e runtimes oficiais via `winget`.
- **Zero Injeção em Jogos:** O módulo `pulse-gameboost` nunca abre handles invasivos nem modifica processos de jogos (100% passivo com Vanguard, EAC, BattlEye, FACEIT).
- **Backup Antes de Mutar:** Nenhuma instalação de driver ou limpeza de registro ocorre sem registro em `pulse-safety` (com fallback transparente quando o usuário optar explicitamente por ignorar Ponto de Restauração ou quando UAC não estiver elevado).
- **Navegadores Seguros:** `pulse-cleaner` nunca apaga `Cookies`, `Login Data`, `Bookmarks` ou histórico na limpeza padrão, e trata arquivos bloqueados com navegador aberto sem falhar o lote inteiro.
- **Execução Oculta de Subprocessos:** Todo comando auxiliar (`pnputil`, `powercfg`, `winget`, `sfc`, `dism`, `netsh`) usa `CREATE_NO_WINDOW` (`0x08000000`) via `pulse_common::cmd`.

## Review Focus

- **Reparse Points & Symlinks no Disco (`pulse-cleaner` / `pulse-toolbox`):** Junções do Windows (ex.: `Documents and Settings`, `Application Data`, loops em `AppData\Local\Application Data`) causam recursão infinita ou deleção fora da pasta alvo se não filtrarmos `FILE_ATTRIBUTE_REPARSE_POINT` antes de descer diretórios.
- **Falha de COM / Windows Update Offline (`pulse-drivers`):** Máquinas sem internet, com serviço `wuauserv` desabilitado ou erro COM `0x8024002E` não podem travar a thread do Tauri nem dar `panic`; devem retornar lista local PnP completa com aviso estruturado de status offline.
- **Restrição de Frequência do Ponto de Restauração (`pulse-safety`):** O Windows 10/11 ignora silenciosamente ou falha `SRSetRestorePointW` se outro ponto foi criado nos últimos 1440 minutos (`SystemRestorePointCreationFrequency`); o backup `.inf` via `pnputil /export-driver` é obrigatório independentemente do sucesso do Restore Point.
- **Encoding UTF-16 LE / Idioma do Windows em CLI (`pulse-tuner` / `pulse-toolbox`):** Saídas de `pnputil`, `sfc`, `dism` e `powercfg` variam entre OEM CP850/CP1252 e UTF-16 LE em Windows PT-BR vs EN-US; parsers devem usar GUIDs, exit codes e detecção de BOM/decodificação lossy em vez de depender exclusivamente de strings em inglês.
- **Crash ou Queda de Energia Durante Game Boost / Tweaks (`pulse-safety`):** `snapshot.json` precisa persistência atômica (`.tmp` + `rename`) antes de modificar processos/energia/DNS e auto-reconciliação automática no próximo boot.

---

### Fase 1: Bootstrap do Workspace + `pulse-common`, `pulse-safety` e `pulse-gameboost`

**Objetivo da Fase:** Criar o esqueleto funcional do **SystemPulse** (Tauri v2 + Cargo Workspace + UI base com Sidebar e Tray Mode) com paridade total ao `GamePulse` existente, além do **Centro de Resgate** inicial.

**Files:**
- Create: `src-tauri/Cargo.toml` (workspace root + binário `systempulse`)
- Create: `src-tauri/tauri.conf.json`
- Create: `src-tauri/src/main.rs`
- Create: `src-tauri/src/lib.rs`
- Create: `src-tauri/src/commands.rs`
- Create: `src-tauri/crates/pulse-common/Cargo.toml` & `src/lib.rs` (utilitário `hidden_command`, tipos de erro, `is_elevated`, `relaunch_elevated`)
- Create: `src-tauri/crates/pulse-safety/Cargo.toml` & `src/lib.rs`, `src/restore_point.rs`, `src/snapshot.rs`, `src/reg_backup.rs`, `src/driver_backup.rs`
- Create: `src-tauri/crates/pulse-gameboost/Cargo.toml` & port modular de `../GamePulse/src-tauri/src/engine/*` (`analyzer.rs`, `game_watcher.rs`, `governor.rs`, `gpu.rs`, `network.rs`, `topology.rs`, `whitelist.rs`) + `profiles.rs` (`Game`, `WorkFocus`, `Passive`)
- Create: `package.json`, `vite.config.ts`, `tsconfig.json`, `index.html`, `src/App.tsx`, `src/components/Sidebar.tsx`, `src/pages/GamePulsePage.tsx`, `src/pages/RescueCenterPage.tsx`
- Test: `src-tauri/crates/pulse-safety/tests/snapshot_recovery.rs`, `src-tauri/crates/pulse-gameboost/tests/whitelist_and_profiles.rs`

**Steps:**
- [ ] **1.1 — Inicializar Workspace Cargo e Frontend Vite/Tauri v2:** Configurar `package.json` (React 18, Tailwind v3/v4, `lucide-react`, `@tauri-apps/api`), `src-tauri/Cargo.toml` com `members = ["crates/*"]` e dependências compartilhadas no `[workspace.dependencies]`.
- [ ] **1.2 — Implementar `pulse-common`:** Escrever `hidden_command(program)` com `creation_flags(0x08000000)`, helpers de elevação UAC (`privilege.rs` portado do GamePulse aceitando `--page=<tab>`) e tipos comuns de progresso (`ScanProgressEvent`).
- [ ] **1.3 — Implementar `pulse-safety` (Test-First):**
  - Escrever teste em `pulse-safety/tests/snapshot_recovery.rs` validando gravação atômica de `snapshot.json`, preservação idempotente do estado original e listagem/limpeza de metadados de backups.
  - Implementar `SnapshotManager` (diretório `%APPDATA%\SystemPulse`), `RestorePointGuard` (FFI `SrClient.dll` -> `SRSetRestorePointW` com tratamento explícito de `ERROR_SERVICE_DISABLED` e janela de frequência), `RegBackupManager` (`reg export` / gerador UTF-16 LE) e `DriverBackupManager` (`manifest.json` + `pnputil /export-driver`).
- [ ] **1.4 — Portar e evoluir `pulse-gameboost`:**
  - Trazer os módulos validados do `GamePulse` mantendo 100% dos testes unitários originais.
  - Adicionar `TurboProfile` (`Gaming`, `WorkFocus`, `Passive`) para que o modo Trabalho contenha apenas atualizadores/indexadores ociosos sem alterar plano de energia para Alto Desempenho.
- [ ] **1.5 — Implementar UI Shell + Tray Mode + Self-Test:**
  - Configurar `tauri.conf.json` com tray icon e comportamento de fechar `[X]` descarregando a WebView (mantendo daemon ativo).
  - Implementar `--self-test` em `main.rs` validando `pulse-safety` e `pulse-gameboost`.
- [ ] **1.6 — Verificação da Fase 1:**
  - Rodar `cargo test --workspace --manifest-path src-tauri/Cargo.toml`
  - Rodar `npm run build` e `npx tauri build --no-bundle`
  - Executar `target\release\systempulse.exe --self-test` e confirmar `self_test_report.json` com status `ok`.

---

### Fase 2: `pulse-cleaner` — Limpeza Profunda & Registro Seguro

**Objetivo da Fase:** Implementar varredura assíncrona (`dry-run`) e limpeza auditável de temporários, shaders, `SoftwareDistribution\Download`, caches de navegadores (preservando dados do usuário), Lixeira e Registro conservador com backup `.reg` automático.

**Files:**
- Create: `src-tauri/crates/pulse-cleaner/Cargo.toml`
- Create: `src-tauri/crates/pulse-cleaner/src/lib.rs` (`CleanCategory`, `CleanFinding`, `CleanPreview`, `CleanReport`)
- Create: `src-tauri/crates/pulse-cleaner/src/disk_walk.rs` (travessia segura ignorando `FILE_ATTRIBUTE_REPARSE_POINT` e respeitando `min_age_hours`)
- Create: `src-tauri/crates/pulse-cleaner/src/browsers.rs` (detecção de perfis Chrome/Edge/Brave/Opera/Firefox + lock check por processo ativo)
- Create: `src-tauri/crates/pulse-cleaner/src/registry_safe.rs` (4 regras conservadoras: `App Paths`, `Uninstall` sem MSI válido, `Run` quebrado, `.lnk` órfãos)
- Create: `src-tauri/crates/pulse-cleaner/src/recycle_bin.rs` (`SHQueryRecycleBinW` / `SHEmptyRecycleBinW`)
- Modify: `src-tauri/src/commands.rs` (adicionar `scan_cleaner`, `execute_cleaner`)
- Create: `src/pages/CleanerPage.tsx`
- Test: `src-tauri/crates/pulse-cleaner/tests/safe_walk_and_registry.rs`

**Steps:**
- [ ] **2.1 — Escrever testes de segurança de travessia (`disk_walk`):**
  - Criar diretório temporário com arquivos recentes (< 1h), arquivos antigos (> 24h) e uma junction/symlink apontando para fora; garantir que o scanner só contabilize arquivos elegíveis e **nunca** siga o reparse point.
- [ ] **2.2 — Implementar `disk_walk.rs` e categorias do Windows:**
  - Implementar alvos configuráveis (`UserTemp`, `WindowsTemp`, `WindowsLogs`, `CrashDumps`, `UpdateCache`, `GpuShaderCache`).
  - Registrar contagem de bytes, quantidade de arquivos e flag `requires_admin`.
- [ ] **2.3 — Implementar `browsers.rs` com proteção estrita de sessão:**
  - Mapear apenas subpastas seguras (`Cache`, `Code Cache`, `GPUCache`, `DawnCache`, `cache2\entries`).
  - Nunca enumerar `Cookies`, `Login Data`, `Web Data`, `History`, `Bookmarks`.
  - Verificar processos ativos (`chrome.exe`, `msedge.exe`, `brave.exe`, `firefox.exe`) via `sysinfo` para exibir aviso na UI e tratar `ERROR_SHARING_VIOLATION` sem abortar o lote.
- [ ] **2.4 — Implementar `registry_safe.rs` integrado ao `pulse-safety`:**
  - Validar caminhos extraídos com parser seguro de aspas e variáveis de ambiente (`ExpandEnvironmentStringsW`).
  - Antes de remover qualquer chave selecionada, gerar arquivo `.reg` em `pulse-safety`.
- [ ] **2.5 — Integrar IPC e UI `CleanerPage.tsx`:**
  - Lista agrupada por risco (*Seguro*, *Navegadores*, *Opcional/Shaders*, *Registro*), resumo de GB recuperáveis e botão de restaurar backup `.reg` direto pelo Centro de Resgate.
- [ ] **2.6 — Verificação da Fase 2:**
  - `cargo test -p pulse-cleaner --manifest-path src-tauri/Cargo.toml`
  - `npm run build`

---

### Fase 3: `pulse-drivers` — Inventário PnP, Drivers WHQL & Game Runtimes

**Objetivo da Fase:** Entregar o módulo estilo *Driver Booster* 100% baseado em fontes oficiais: leitura nativa de hardware via `SetupAPI`/`CfgMgr32`, busca de updates via Windows Update Agent COM, verificação direta de GPU e gerenciador de Game Runtimes (`VC++`, `DirectX`, `.NET`, `OpenAL`).

**Files:**
- Create: `src-tauri/crates/pulse-drivers/Cargo.toml`
- Create: `src-tauri/crates/pulse-drivers/src/lib.rs` (`DriverDevice`, `DriverUpdateCandidate`, `DriverProblemCode`, `RuntimeItem`, `DriverScanResult`)
- Create: `src-tauri/crates/pulse-drivers/src/pnp_inventory.rs` (`SetupDiGetClassDevsW`, `SetupDiGetDevicePropertyW`, `CM_Get_DevNode_Status`)
- Create: `src-tauri/crates/pulse-drivers/src/wua_com.rs` (thread STA dedicada usando `windows::Win32::System::UpdateAgent` / `IUpdateSession` -> `IUpdateSearcher` com filtro `IsInstalled=0 and Type='Driver'`)
- Create: `src-tauri/crates/pulse-drivers/src/gpu_vendors.rs` (comparador leve de versão NVIDIA/AMD/Intel contra feed oficial com timeout 4s e fallback offline)
- Create: `src-tauri/crates/pulse-drivers/src/runtimes.rs` (detecção de VC++ 2005–2022, DirectX DLLs, .NET Desktop, WebView2 + execução via `winget`)
- Create: `src-tauri/crates/pulse-drivers/src/installer.rs` (orquestra: `RestorePoint` -> `pnputil /export-driver` -> instalação WUA/`pnputil` -> registro no histórico de rollback)
- Modify: `src-tauri/src/commands.rs` (`scan_drivers`, `install_driver_updates`, `rollback_driver`, `scan_runtimes`, `install_runtime`)
- Create: `src/pages/DriversPage.tsx`
- Test: `src-tauri/crates/pulse-drivers/tests/pnp_and_matching.rs`

**Steps:**
- [ ] **3.1 — Implementar `pnp_inventory.rs` e testes de parsing/classificação:**
  - Enumerar dispositivos presentes, extrair `HardwareIds`, `DriverVersion`, `DriverDate`, `InfName` (`oemXX.inf` vs in-box), `IsSigned` e `CM_PROB_*`.
  - Escrever testes unitários para normalização e matching de `HardwareID` (ex.: `PCI\VEN_10DE&DEV_...`) e comparação semântica de `DriverVersion` (`32.0.15.6636` vs `32.0.15.5186`).
- [ ] **3.2 — Implementar `wua_com.rs` em thread STA isolada:**
  - Usar canal `tokio::sync::oneshot` para isolar chamadas COM bloqueantes sem travar o runtime async.
  - Tratar graciosamente erros de rede, serviço `wuauserv` parado ou ambiente de sandbox/CI retornando `WuaStatus::Unavailable(reason)` em vez de falhar o inventário PnP.
- [ ] **3.3 — Implementar `gpu_vendors.rs` e `runtimes.rs`:**
  - Implementar checagem de versões NVIDIA/AMD/Intel e scanner local de runtimes gamer com ações 1-clique via `winget`.
- [ ] **3.4 — Implementar `installer.rs` com trava de segurança dupla:**
  - Bloquear instalação em lote sem elevação Admin.
  - Executar obrigatoriamente `pulse_safety::create_restore_point` (best-effort se frequência bloqueada) + `pulse_safety::export_driver_backup` (obrigatório quando houver `.inf` OEM) antes de instalar.
  - Detectar `ERROR_SUCCESS_REBOOT_REQUIRED` (`3010`) e sinalizar na UI badge **"Reinicialização Necessária"**.
- [ ] **3.5 — UI `DriversPage.tsx`:**
  - Abas internas: *Atualizações Disponíveis*, *Dispositivos com Erro*, *Drivers Instalados & Backup* e *Game Runtimes (VC++ / DirectX)*.
- [ ] **3.6 — Verificação da Fase 3:**
  - `cargo test -p pulse-drivers --manifest-path src-tauri/Cargo.toml`
  - Teste manual/smoke local listando dispositivos reais PnP e runtimes instalados na máquina.

---

### Fase 4: `pulse-tuner` — Startup Manager & Tweaks Reversíveis

**Objetivo da Fase:** Implementar controle real de inicialização (compatível com o estado `StartupApproved` do Gerenciador de Tarefas do Windows) e painel de otimizações reversíveis de sistema, energia, GPU e privacidade.

**Files:**
- Create: `src-tauri/crates/pulse-tuner/Cargo.toml`
- Create: `src-tauri/crates/pulse-tuner/src/lib.rs`
- Create: `src-tauri/crates/pulse-tuner/src/startup.rs` (leitura/toggle de `HKCU`/`HKLM` `Run`, `StartupApproved\Run`, pastas Startup e Tarefas Agendadas não-Microsoft)
- Create: `src-tauri/crates/pulse-tuner/src/tweaks.rs` (catálogo declarativo de tweaks com `read_state()`, `apply()`, `revert()`, nível de risco e descrição técnica)
- Modify: `src-tauri/src/commands.rs` (`list_startup_items`, `set_startup_enabled`, `list_system_tweaks`, `apply_system_tweak`)
- Create: `src/pages/TunerPage.tsx`
- Test: `src-tauri/crates/pulse-tuner/tests/startup_approved_codec.rs`

**Steps:**
- [ ] **4.1 — Implementar codec `StartupApproved` (Test-First):**
  - Escrever testes validando leitura e escrita dos 12 bytes binários de `StartupApproved\Run` (`0x02`/`0x06` ativo, `0x03`/`0x07` desativado + `FILETIME` Windows).
  - Implementar leitura unificada de Registry Run (x64 + WOW6432Node), pastas Startup e `schtasks /Query /FO CSV /V` filtrado.
- [ ] **4.2 — Implementar catálogo `tweaks.rs`:**
  - Incluir: Plano *Ultimate Performance*, HAGS (`HwSchMode`), Game Mode (`AllowAutoGameMode`), Hibernação (`hiberfil.sys` com cálculo de tamanho em GB), `SysMain` (com detecção de SSD vs HDD via `DeviceIoControl` / `Get-PhysicalDisk` fallback), Telemetria Segura e Network MMCSS/DNS (delegando rede para `pulse-gameboost`).
  - Todo tweak salva estado anterior no `pulse-safety` antes de alterar.
- [ ] **4.3 — UI `TunerPage.tsx`:**
  - Tabela de Startup com filtro por impacto/origem e toggle instantâneo + grid de Tweaks com badge "Aplicado / Padrão Windows / Requer Reboot".
- [ ] **4.4 — Verificação da Fase 4:**
  - `cargo test -p pulse-tuner --manifest-path src-tauri/Cargo.toml`

---

### Fase 5: `pulse-toolbox` — Reparador do Windows & Analisador de Disco

**Objetivo da Fase:** Entregar as utilidades de bancada estilo *IObit Toolbox*: execução guiada de `SFC` / `DISM` com log ao vivo, Reset de Rede completo, Rebuild de Cache de Ícones e Analisador de Arquivos Grandes.

**Files:**
- Create: `src-tauri/crates/pulse-toolbox/Cargo.toml`
- Create: `src-tauri/crates/pulse-toolbox/src/lib.rs`
- Create: `src-tauri/crates/pulse-toolbox/src/repair.rs` (runner streaming async para `sfc /scannow`, `dism /RestoreHealth`, `netsh winsock reset`, `netsh int ip reset`, `ipconfig /flushdns`, rebuild de `IconCache`)
- Create: `src-tauri/crates/pulse-toolbox/src/disk_analyzer.rs` (scanner multi-thread seguro de arquivos > 100 MB e top diretórios com cancelamento via `AtomicBool`)
- Modify: `src-tauri/src/commands.rs` (`run_repair_tool`, `cancel_toolbox_task`, `scan_large_files`, `trash_file`)
- Create: `src/pages/ToolboxPage.tsx`
- Test: `src-tauri/crates/pulse-toolbox/tests/disk_analyzer.rs`

**Steps:**
- [ ] **5.1 — Implementar `disk_analyzer.rs` com cancelamento e proteção contra reparse points:**
  - Testar ordenação Top-N, limite mínimo de tamanho (`min_bytes`) e cancelamento imediato.
- [ ] **5.2 — Implementar `repair.rs` com decodificação segura UTF-16/OEM e streaming Tauri:**
  - Emitir evento `toolbox://log` linha a linha para um terminal estilizado na UI; impedir execução simultânea de dois reparos pesados (`DISM` + `SFC`) via mutex de tarefa.
- [ ] **5.3 — UI `ToolboxPage.tsx`:**
  - Cards de ação rápida + console ao vivo retrátil + tabela de arquivos grandes com ações *"Abrir Pasta"* e *"Mover para Lixeira"*.
- [ ] **5.4 — Verificação da Fase 5:**
  - `cargo test -p pulse-toolbox --manifest-path src-tauri/Cargo.toml`

---

### Fase 6: Dashboard `1-Click Care`, Health Score Unificado & CI/CD

**Objetivo da Fase:** Unificar todos os módulos no painel principal **1-Click Care** com botão circular de **SCAN & CARE**, cálculo determinístico do **Health Score (0–100)**, polimento visual final e pipeline de build no GitHub Actions.

**Files:**
- Create: `src-tauri/src/care_orchestrator.rs` (dispara `pulse-drivers`, `pulse-cleaner`, `pulse-tuner`, `pulse-safety` em paralelo via `tokio::join!` e calcula `HealthScoreBreakdown`)
- Modify: `src-tauri/src/commands.rs` (`run_one_click_scan`, `apply_one_click_care`)
- Create: `src/components/HealthGauge.tsx`
- Create: `src/pages/CareDashboard.tsx`
- Create: `.github/workflows/build-windows.yml` (testes do workspace + `npm run build` + `tauri build --no-bundle` + `--self-test` + `SHA256SUMS.txt`)
- Test: `src-tauri/tests/health_score_contract.rs`

**Steps:**
- [ ] **6.1 — Implementar `care_orchestrator.rs` (Test-First):**
  - Escrever testes unitários cobrindo a fórmula exata de pesos (Drivers 30 + Limpeza 20 + Boot/Perf 25 + Rede/Segurança 25 = 100) e garantindo que o score nunca caia abaixo de `0` nem passe de `100`.
  - Implementar `run_one_click_scan` emitindo progresso incremental (`care://progress`) conforme cada módulo termina.
- [ ] **6.2 — Implementar `HealthGauge.tsx` e `CareDashboard.tsx`:**
  - Botão central circular estilo IObit com anel de progresso animado, cards resumidos clicáveis por categoria (com checkboxes de seleção antes do botão **"Otimizar Agora"**) e atalho de ativação rápida para o **GamePulse Turbo**.
- [ ] **6.3 — Configurar Pipeline `.github/workflows/build-windows.yml` e expandir `--self-test`:**
  - Expandir `--self-test` para validar os 6 módulos em modo somente-leitura e gravar relatório completo.
- [ ] **6.4 — Verificação Final da Suíte:**
  - `cargo test --workspace --manifest-path src-tauri/Cargo.toml`
  - `npm run build`
  - `npx tauri build --no-bundle`
  - `.\src-tauri\target\release\systempulse.exe --self-test`
