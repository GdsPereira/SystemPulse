# SystemPulse

**Suíte Unificada de Otimização, Limpeza, Atualização Segura de Drivers e Game Boost para Windows 10/11**, construída em **Rust + Tauri v2 + React 18** (~8–12 MB portátil, sem telemetria invasiva e sem "snake oil").

O **SystemPulse** reúne em um único executável nativo a experiência integrada de manutenção completa estilo *IObit Advanced SystemCare + Driver Booster* com o motor em tempo real do **[GamePulse](../GamePulse/README.md)** como módulo **Turbo / Game Boost**.

---

## Os 6 Pilares da Arquitetura

1. **1-Click Care (Painel Central & Health Score 0–100):**
   Varredura paralela e não destrutiva de lixo recuperável, drivers desatualizados ou com erro, itens lentos de inicialização, ajustes de energia/rede e integridade do sistema.
2. **Driver & Runtime Updater (Drivers Oficiais + Runtimes Gamer):**
   Inventário nativo via `SetupAPI` / `CfgMgr32`, busca de drivers **WHQL assinados** via Windows Update Agent (`IUpdateSearcher`), verificação direta de GPUs (NVIDIA / AMD / Intel) e atualização de **Game Runtimes** (Visual C++ 2005–2022, DirectX End-User, .NET Desktop, OpenAL) — sempre com **Ponto de Restauração + Exportação do driver anterior (`pnputil /export-driver`)** antes de instalar.
3. **Deep Clean & Registro Seguro:**
   Limpeza *dry-run* primeiro de arquivos temporários, caches de shaders (DirectX / NVIDIA / AMD), `SoftwareDistribution\Download`, dumps de crash e caches de navegadores (preservando cookies, sessões e senhas), além de higienização conservadora de entradas comprovadamente órfãs no Registro com backup `.reg`.
4. **Startup Manager & System Tuner:**
   Controle completo de inicialização (`HKCU`/`HKLM Run`, `StartupApproved`, pastas Startup e Tarefas Agendadas de logon) e ajustes reversíveis de sistema, energia, HAGS, Game Mode e rede.
5. **GamePulse Turbo Mode (Módulo Integrado):**
   Motor do **GamePulse** integrado nativamente: detecção automática de jogos, contenção de vilões em **E-Cores + `EcoQoS`**, **Smart RAM Trim**, telemetria de GPU/VRAM, QoS DSCP 46, DNS Benchmark e compatibilidade 100% passiva com Anti-Cheats (**Vanguard, EasyAntiCheat, BattlEye, FACEIT**). Inclui perfis extras (**Modo Trabalho/Silencioso** e **Modo Economia**).
6. **Caixa de Ferramentas & Centro de Resgate (`safety-guard`):**
   Atalhos guiados para `SFC /scannow`, `DISM /RestoreHealth`, Reset de Rede (Winsock/TCP/DNS), Analisador de Arquivos Grandes e Centro de Rollback unificado (Pontos de Restauração, drivers exportados, backups `.reg` e `snapshot.json`).

---

## Como Executar e Compilar

- **Executável Portátil:** execute [`SystemPulse.exe`](SystemPulse.exe) (~5.7 MB). Fechar no `[X]` descarrega a interface WebView2 e mantém apenas o motor leve em Rust na bandeja do relógio.
- **Smoke Test de Diagnóstico:** `.\SystemPulse.exe --self-test`

### Compilar a partir do Código-Fonte (Windows 10/11 x64)

```powershell
npm ci
npm run build
cargo test --workspace --manifest-path src-tauri/Cargo.toml
npx tauri build --no-bundle
```

---

## Documentação de Projeto

- **Especificação de Arquitetura & Design:** [`docs/superpowers/specs/2026-12-06-systempulse-design.md`](docs/superpowers/specs/2026-12-06-systempulse-design.md)
- **Plano de Implementação (6 Fases):** [`docs/superpowers/plans/2026-12-06-systempulse-implementation-plan.md`](docs/superpowers/plans/2026-12-06-systempulse-implementation-plan.md)
