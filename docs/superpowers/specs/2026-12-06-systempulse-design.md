# SystemPulse — Especificação de Arquitetura e Design

**Data:** 2026-12-06
**Status:** Aprovado para Planejamento Executivo
**Plataforma Alvo:** Windows 10 (1909+) e Windows 11 (x64)
**Stack Principal:** Rust (Cargo Workspace) + Tauri v2 + React 18 + TypeScript + Tailwind CSS

---

## 1. Intenção e Visão do Produto

Construir uma suíte unificada de manutenção, otimização e atualização segura de drivers para Windows 10/11 — inspirada na experiência integrada de **"1-Click Care" do IObit Advanced SystemCare + Driver Booster PRO** — porém construída como engenharia nativa transparente em **Rust + Tauri v2**, incorporando o motor de otimização gamer em tempo real do **[GamePulse](../../../../GamePulse/README.md)** como módulo **Turbo / Game Boost**.

### Objetivos
1. **Experiência Unificada em 1 Clique:** Dashboard principal com varredura paralela e cálculo transparente de **Health Score (0–100)**.
2. **Atualização Segura de Drivers e Game Runtimes:** Descobrir dispositivos com falha (`CM_PROB_*`), drivers genéricos ou desatualizados e atualizar exclusivamente por fontes oficiais verificadas (Windows Update WHQL + APIs/manifestos NVIDIA/AMD/Intel + `winget` para VC++/DirectX/.NET/OpenAL).
3. **Limpeza Profunda sem Riscos:** Limpeza com pré-visualização (*dry-run* obrigatório) de arquivos temporários, caches de shaders, dumps, caches de navegadores (preservando sessões e credenciais) e entradas de registro comprovadamente órfãs.
4. **Otimização Real de Boot e Sistema:** Controle não-destrutivo de inicialização (`StartupApproved`), energia, HAGS, serviços opcionais e rede.
5. **GamePulse Integrado (Zero Intervenção no Jogo):** Manter 100% da compatibilidade com Anti-Cheats (**Vanguard, EasyAntiCheat, BattlEye, FACEIT**) com rollback automático via `snapshot.json`.
6. **Pegada Mínima em Segundo Plano:** Tray Mode nativo descarregando a interface WebView2 ao fechar no `[X]`, mantendo apenas o daemon Rust ativo (~5–15 MB RAM).

### Non-Goals & Anti-Goals
- **Proibido "Snake Oil":** Nada de "desfragmentar RAM" agressivamente, limpar `Prefetch` inteiro a cada boot ou apagar chaves de registro válidas por heurísticas genéricas (ex.: chaves vazias de COM/CLSID que o Windows recria).
- **Zero Drivers Piratas ou Não Assinados:** Nunca baixar pacotes `.cab`/`.inf` de servidores de terceiros sem assinatura WHQL/Authenticode válida.
- **Zero Quebra de Windows Update / Defender:** Nunca desativar o Windows Defender ou quebrar o Windows Update permanentemente (apenas pausa reversível de `BITS`/`DoSvc` durante sessões gamer).
- **Zero Injeção em Processos de Jogos:** Herdado estritamente do GamePulse.

---

## 2. Abordagens Avaliadas

| Critério | Abordagem 1: Rust + Tauri v2 + Provedores Oficiais Híbridos *(Escolhida)* | Abordagem 2: Cliente + Crawler/Backend Próprio de `.INF` | Abordagem 3: C# / .NET 8 (WinUI/WPF) + Wrappers CLI |
| :--- | :--- | :--- | :--- |
| **Tamanho & Consumo** | ~8–12 MB portátil; WebView2 descarrega na bandeja | ~12 MB cliente + infraestrutura em nuvem cara | 60–150 MB self-contained; maior footprint |
| **Segurança de Drivers** | 100% WHQL (WUA COM) + GPU oficial + `winget` | Alto risco de BSOD/cadeia de suprimentos se um `.inf` falhar | Depende da mesma fonte escolhida |
| **Reuso do GamePulse** | 100% nativo (port direto dos módulos `engine/*`) | Requer separação de contratos | Descarta o código Rust do GamePulse |
| **Custo de Manutenção** | Zero infraestrutura de servidor obrigatória | Crawler contínuo + storage R2/CDN pesado | Médio |

**Decisão:** **Abordagem 1**. Oferece máxima segurança contra BSOD, custo zero de backend, binário compacto e reuso integral do código já validado do `GamePulse`.

---

## 3. Arquitetura do Workspace (Cargo Workspace + Frontend)

O projeto será estruturado como um **monorepo** com backend modular em **Cargo Workspace** dentro de `src-tauri/`:

```text
SystemPulse/
├── docs/superpowers/
│   ├── specs/2026-12-06-systempulse-design.md
│   └── plans/2026-12-06-systempulse-implementation-plan.md
├── src/                               # Frontend React 18 + TypeScript + Tailwind
│   ├── components/
│   │   ├── Sidebar.tsx
│   │   ├── HealthGauge.tsx            # Score circular 0–100 estilo IObit
│   │   ├── RescueDrawer.tsx           # Acesso rápido a Restore Points / Rollback
│   │   └── ElevationBanner.tsx
│   ├── pages/
│   │   ├── CareDashboard.tsx          # 1-Click Care (Scan & Fix unificado)
│   │   ├── DriversPage.tsx            # Drivers PnP + WHQL + Game Runtimes
│   │   ├── CleanerPage.tsx            # Deep Clean + Browser + Safe Registry
│   │   ├── TunerPage.tsx              # Startup Manager + System/Network Tweaks
│   │   ├── GamePulsePage.tsx          # Turbo Mode / Game Boost (GamePulse)
│   │   ├── ToolboxPage.tsx            # SFC/DISM + Net Reset + Disk Analyzer
│   │   └── RescueCenterPage.tsx       # Histórico, Rollback drivers/reg/snapshot
│   ├── lib/tauri.ts                   # Bindings tipados IPC
│   └── App.tsx
├── src-tauri/
│   ├── Cargo.toml                     # [workspace] + binário principal `systempulse`
│   ├── tauri.conf.json
│   ├── src/
│   │   ├── main.rs                    # Entrypoint + `--self-test` + single instance
│   │   ├── lib.rs                     # Daemon loop, Tray, Setup, IPC registry
│   │   └── commands.rs                # Comandos Tauri unificados
│   └── crates/
│       ├── pulse-common/              # Models compartilhados, erros, exec oculta de cmd
│       ├── pulse-safety/              # Pontos de Restauração, Backup .INF/.reg, snapshot.json
│       ├── pulse-drivers/             # SetupAPI/CfgMgr32, WUA COM WHQL, GPU check, Runtimes
│       ├── pulse-cleaner/             # Varredura & limpeza segura de disco/browser/registro
│       ├── pulse-tuner/               # Startup Manager, Services, Power, Telemetry/QoS
│       ├── pulse-gameboost/           # Motor GamePulse (analyzer, watcher, governor, gpu, net)
│       └── pulse-toolbox/             # SFC/DISM runner streaming, Net Reset, Disk Analyzer
└── .github/workflows/build-windows.yml
```

---

## 4. Detalhamento Técnico dos Módulos (Crates)

### 4.1 `pulse-safety` — Camada Transacional e Rollback
Todo módulo que altera o sistema operacional **depende obrigatoriamente** do `pulse-safety`.
- **Pontos de Restauração do Windows:** Chama `SrClient.dll` (`SRSetRestorePointW`) antes de qualquer lote de instalação de drivers ou limpeza de registro, respeitando a janela de frequência do Windows (`SystemRestorePointCreationFrequency`) e informando claramente caso a Proteção do Sistema esteja desabilitada no volume `C:\`.
- **Backup de Drivers (`pnputil /export-driver`):** Antes de atualizar um driver selecionado, exporta o pacote `.inf` atual (`oemXX.inf`) para `%APPDATA%\SystemPulse\backups\drivers\<timestamp>_<device_slug>\` com um `manifest.json` registrando `HardwareID`, `InfName`, `DriverVersion` e `DriverDate`. Permite rollback em 1 clique via `pnputil /add-driver <backup.inf> /install`.
- **Backup de Registro (`.reg`):** Toda remoção no `pulse-cleaner` ou alteração no `pulse-tuner` exporta a chave original para `%APPDATA%\SystemPulse\backups\registry\<timestamp>_<action>.reg` em formato UTF-16 LE padrão `regedit` (`Windows Registry Editor Version 5.00`).
- **Snapshot Runtime (`snapshot.json`):** Evoluído diretamente de `GamePulse/src-tauri/src/engine/snapshot.rs` — grava atomicamente (`tmp` + `rename`) processos contidos, plano de energia original, política QoS, serviços pausados, configurações MMCSS e DNS original, restaurando automaticamente após crash ou queda de energia.

### 4.2 `pulse-drivers` — Inventário PnP, WHQL & Game Runtimes
Combina inspeção local nativa com três canais oficiais de atualização:
1. **Inventário Local (`SetupAPI` + `CfgMgr32`):**
   - Enumera dispositivos reais via `SetupDiGetClassDevsW(DIGCF_PRESENT | DIGCF_ALLCLASSES)`.
   - Extrai via `SetupDiGetDevicePropertyW`: `DEVPKEY_Device_FriendlyName` / `DeviceDesc`, `DEVPKEY_Device_Manufacturer`, `DEVPKEY_Device_DriverVersion`, `DEVPKEY_Device_DriverDate`, `DEVPKEY_Device_DriverInfPath`, `DEVPKEY_Device_HardwareIds`, `DEVPKEY_Device_Class`, `DEVPKEY_Device_DriverProvider`.
   - Lê status de erro via `CM_Get_DevNode_Status` capturando códigos `CM_PROB_*` (ex.: código 28 = driver ausente, código 43 = falha no dispositivo, código 10 = falha ao iniciar).
   - Classifica dispositivos por prioridade: **Crítico/Erro**, **GPU/Chipset**, **Rede/Áudio**, **Periféricos/USB**, ignorando dispositivos virtuais/raiz do sistema que não devem ser tocados.
2. **Motor de Busca WHQL (`Windows Update Agent COM`):**
   - Executa em thread dedicada com `CoInitializeEx(COINIT_APARTMENTTHREADED)` usando `IUpdateSession` -> `CreateUpdateSearcher()` -> `Search("IsInstalled=0 and Type='Driver'")`.
   - Mapeia cada `IUpdate` retornado (`DriverClass`, `DriverHardwareID`, `DriverManufacturer`, `DriverVerDate`, `DriverModel`, `Title`, `MaxDownloadSize`) cruzando por `HardwareID` com o inventário PnP local.
   - Baixa e instala com consentimento explícito do usuário via `IUpdateDownloader` / `IUpdateInstaller` ou pacote `.cab`/`.inf` via `pnputil`.
3. **Verificador Direto de GPU (NVIDIA / AMD / Intel):**
   - Consulta a versão instalada localmente (via NVML / `nvidia-smi` / Registro `Video`) e compara com feed/manifesto oficial HTTPS (com timeout curto e fallback gracioso caso offline). Quando houver versão *Game Ready* / *Adrenalin* / *Arc* mais nova que a do Windows Update, exibe badge **"Driver Oficial Fabricante"** com download verificado ou abertura direta segura.
4. **Game Runtimes & Dependências (`RuntimeScanner`):**
   - Verifica via Registro (`HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall` e `WOW6432Node`) e `winget list`:
     - Microsoft Visual C++ 2015–2022 Redistributable (x64 e x86) + versões legadas (2008/2010/2012/2013)
     - DirectX End-User Runtime (Jun 2010) — verificação de DLLs `d3dx9_*.dll` / `xinput1_*.dll` em `System32`/`SysWOW64`
     - .NET Desktop Runtime (6/8/9 LTS)
     - Microsoft Edge WebView2 Runtime / OpenAL
   - Instala ou repara em lote via `winget install --silent --accept-package-agreements --accept-source-agreements` (com verificação de integridade nativa do `winget`).

### 4.3 `pulse-cleaner` — Limpeza Profunda & Registro Conservador
Opera estritamente em duas fases obrigatórias: `scan() -> CleanPreview` (somente leitura) e `apply(selected_ids) -> CleanReport`.

- **Categorias de Disco:**
  - *Sistema & Temporários:* `%TEMP%`, `C:\Windows\Temp`, `C:\Windows\Logs`, `C:\Windows\Minidump`, `WER\ReportArchive` (arquivos com idade > 24h para não afetar instaladores em andamento).
  - *Windows Update Cache:* `C:\Windows\SoftwareDistribution\Download` (somente quando `wuauserv` parado/ocioso ou pausado com segurança).
  - *Caches de Shaders GPU:* `%LOCALAPPDATA%\D3DSCache`, `%LOCALAPPDATA%\NVIDIA\DXCache`, `%LOCALAPPDATA%\NVIDIA\GLCache`, `%LOCALAPPDATA%\AMD\DxCache` (marcado como **Opcional/Avançado**, alertando que jogos recompilarão shaders na primeira abertura).
  - *Navegadores (Chrome, Edge, Brave, Opera, Firefox):* Apenas diretórios de cache (`Cache`, `Code Cache`, `GPUCache`, `DawnCache`, `cache2`). **Regra de ouro:** se o executável do navegador estiver rodando, o item aparece como *"Feche o navegador ou limparemos apenas arquivos desbloqueados"*; **nunca** inclui `Cookies`, `Login Data`, `Bookmarks` ou `History` no scan padrão de limpeza de desempenho.
  - *Lixeira:* Contabiliza via `SHQueryRecycleBinW` e limpa via `SHEmptyRecycleBinW`.
- **Safe Registry Cleaner (Auditável & Conservador):**
  - Nunca faz varredura cega em `HKCR` ou `CLSID`. Limita-se a 4 regras de altíssima confiança:
    1. `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths` apontando para `.exe` inexistente no disco.
    2. Entradas `Uninstall` órfãs sem `DisplayName` ou cujo `UninstallString`/`InstallLocation` aponta para pasta/executável inexistente (exceto pacotes MSI `{GUID}`).
    3. Entradas `Run` / `RunOnce` cujo executável alvo não existe mais.
    4. Atalhos `.lnk` quebrados no Menu Iniciar / Área de Trabalho (`IShellLinkW`).
  - Exige backup `.reg` automático antes da exclusão.

### 4.4 `pulse-tuner` — Startup Manager & Tweaks Reversíveis
- **Startup Manager Unificado:**
  - Lê `HKCU\...\Run`, `HKLM\...\Run` (32 e 64 bits), pastas `shell:startup` / `shell:common startup`, e **status real do Windows** em `StartupApproved\Run` e `StartupApproved\StartupFolder` (onde o primeiro byte `0x02`/`0x06` = Ativo, `0x03`/`0x07` = Desativado pelo usuário/Task Manager).
  - Lê Tarefas Agendadas com trigger de logon (`schtasks` / COM `ITaskService`) filtrando tarefas da Microsoft para evitar desativar serviços críticos por acidente.
  - Permite **Desativar sem deletar** (gravando o padrão oficial em `StartupApproved`, exatamente como o Gerenciador de Tarefas do Windows) e calcula o **Impacto no Boot** estimado.
- **Tweaks de Sistema & Gaming (com toggle bidirecional e descrição honesta):**
  - Plano de Energia: Alternar/desbloquear *Desempenho Máximo (Ultimate Performance)* ou *Equilibrado*.
  - *Hardware-Accelerated GPU Scheduling (HAGS)* & *Modo de Jogo do Windows* (leitura/toggle via Registro `GraphicsDrivers\HwSchMode` e `GameBar\AllowAutoGameMode`).
  - *Hibernação (`powercfg /h off`)* — informa exatamente quantos GB do `hiberfil.sys` serão liberados no SSD e avisa sobre *Fast Startup*.
  - *SysMain (Superfetch)* — recomenda manter ativo em HDDs e oferece desativação opcional em SSDs NVMe se houver excesso de I/O.
  - *Privacidade / Telemetria Segura* — reduz níveis não-essenciais (`AllowTelemetry`, sugestões do Menu Iniciar, Advertising ID) sem quebrar Windows Update ou Microsoft Store.
  - *Rede & DNS* — integra o DNS Benchmark, MMCSS (`NetworkThrottlingIndex`) e QoS já existentes no GamePulse.

### 4.5 `pulse-gameboost` — Módulo GamePulse Integrado
Incorpora integralmente os 10 submódulos de `GamePulse/src-tauri/src/engine/`:
- `topology.rs`, `analyzer.rs`, `game_watcher.rs`, `governor.rs`, `gpu.rs`, `network.rs`, `privilege.rs`, `whitelist.rs`, `cmd.rs`.
- **Evolução para Perfis de Energia/Desempenho ("Turbo Modes"):**
  1. **Modo Jogo (Auto/Manual):** Comportamento completo do GamePulse (E-Cores + `Below Normal` + `EcoQoS` em vilões, Smart RAM Trim com cooldown de 90s, Alto Desempenho, pausa de `BITS`/`DoSvc`, QoS DSCP 46, relatório pós-partida).
  2. **Modo Trabalho / Foco:** Contém apenas atualizadores e apps pesados ociosos para silenciar ventoinhas e economizar bateria em notebooks sem ativar plano agressivo de energia.
  3. **Modo Desligado / Passivo:** Apenas telemetria leve sob demanda quando a janela estiver aberta.

### 4.6 `pulse-toolbox` — Caixa de Ferramentas & Diagnóstico
- **Reparador de Integridade do Windows:** Executa com streaming de stdout em tempo real para a UI (via Tauri Events):
  - `DISM /Online /Cleanup-Image /CheckHealth` e `/RestoreHealth`
  - `sfc /scannow`
  - **Reset Completo de Rede:** `netsh winsock reset`, `netsh int ip reset`, `ipconfig /flushdns` (com aviso de reinicialização).
  - **Rebuild de Cache de Ícones e Thumbnails.**
- **Analisador de Espaço em Disco (Disk Space Analyzer):** Scanner paralelo em Rust (`jwalk` ou `std::fs` multi-thread com filtro de reparse points/junctions para não entrar em loops de symlinks) listando Top 100 arquivos > 100 MB e pastas mais pesadas, com ação *"Abrir no Explorer"* ou *"Mover para Lixeira"*.

---

## 5. Fórmula do Health Score (1-Click Care)

O botão **SCAN** dispara os 4 scanners em paralelo (`tokio::join!`) e retorna um score determinístico de **0 a 100**:

| Pilar | Peso Máximo | Critério de Penalização |
| :--- | :---: | :--- |
| **1. Drivers & Runtimes** | 30 pts | -10 pts por dispositivo com erro `CM_PROB_*`; -5 pts por driver crítico (GPU/Rede/Áudio) com update WHQL/oficial pendente; -3 pts por runtime gamer ausente (máx. -30). |
| **2. Limpeza & Higiene** | 20 pts | -1 pt a cada 250 MB de lixo recuperável (máx. -15); -1 pt a cada 10 entradas órfãs de registro/atalhos (máx. -5). |
| **3. Boot & Performance** | 25 pts | -3 pts por item não-Microsoft de alto impacto ativo no boot acima de 3 itens (máx. -15); -5 pts se HAGS/GameMode desativado em GPU compatível; -5 pts se plano/energia ou TRIM/espaço crítico (<10% livre no `C:\`). |
| **4. Rede & Integridade** | 25 pts | -10 pts se houver inconsistência pendente detectada ou DNS lento (>80ms) / sem proteção de backup recente (>14 dias sem Ponto de Restauração registrado pelo app) (máx. -25). |

**Classificação Visual:** `90–100` Excelente (Verde/Ciano) · `70–89` Bom com melhorias (Âmbar) · `0–69` Atenção Recomendada (Vermelho/Laranja).

---

## 6. Segurança, Privilégios (UAC) e Fluxo de Tray

- **Execução Híbrida de Privilégios:**
  - O app inicia normalmente sem obrigar UAC apenas para visualizar dashboard, rodar scans de leitura e usar o GamePulse básico (igual ao `GamePulse` atual via `privilege.rs`).
  - Ações que exigem administrador (`pnputil`, WUA Install, `SRSetRestorePointW`, limpeza de `C:\Windows\Temp` / `SoftwareDistribution`, QoS DSCP 46, SFC/DISM) exibem o escudo UAC e oferecem o botão **"Elevar para Administrador"** (reiniciando o binário com `runas` mantendo a aba ativa via argumento `--page=<tab>`).
- **Tray Mode & Economia de Memória:**
  - Fechar a janela no `[X]` destrói/oculta a janela WebView2 liberando ~120–180 MB de memória gráfica, mantendo apenas o ícone na bandeja com menu rápido (*Abrir SystemPulse*, *Ativar Game Boost*, *1-Click Scan Rápido*, *Restaurar Tudo*, *Sair*).
- **Self-Test Automatizado (`--self-test`):**
  - Assim como no GamePulse, o binário suporta `--self-test` para validação em CI/CD (Windows Server runner): verifica inicialização do `pulse-safety`, enumeração PnP básica, parser de startup, topologia de CPU e geração de `self_test_report.json` sem alterações destrutivas no host.
