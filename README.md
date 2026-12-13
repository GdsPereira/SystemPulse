# SystemPulse

**Suíte Unificada de Otimização, Limpeza, Atualização Segura de Drivers e Game Boost para Windows 10/11**, construída em **Rust + Tauri v2 + React 18** (~6–10 MB portátil, sem telemetria invasiva e sem "snake oil").

O **SystemPulse** reúne em um único executável nativo a experiência integrada de manutenção completa do Windows com o motor em tempo real **GamePulse Turbo** como módulo nativo de baixo overhead.

---

## Os 6 Pilares e Módulos Integrados

### Pilares Principais

1. **1-Click Care (Painel Central & Health Score 0–100):**
   Varredura paralela e não destrutiva de lixo recuperável, drivers desatualizados ou com erro, itens lentos de inicialização, ajustes de energia/rede e integridade do sistema. Leituras incompletas são sinalizadas no Health Score.
2. **Driver & Runtime Updater (Drivers Oficiais + Runtimes Gamer):**
   Inventário nativo via `SetupAPI` / `CfgMgr32`, busca de drivers **WHQL assinados** via Windows Update Agent (`IUpdateSearcher`), detecção de versões de GPU e atualização de **Game Runtimes** (Visual C++ 2005–2022, DirectX End-User, .NET Desktop, OpenAL) — instalações de driver pelo app exigem **Ponto de Restauração + Exportação do driver anterior (`pnputil /export-driver`)**.
3. **Deep Clean & Registro Seguro:**
   Limpeza *dry-run* primeiro de arquivos temporários, caches de shaders (DirectX / NVIDIA / AMD), `SoftwareDistribution\Download`, dumps de crash e caches de navegadores (preservando cookies, sessões e senhas), além de higienização conservadora de entradas comprovadamente órfãs no Registro com backup `.reg`.
4. **Startup Manager & System Tuner:**
   Controle de inicialização (`HKCU`/`HKLM Run`, `StartupApproved` e pasta Startup), ajustes reversíveis de sistema, energia, HAGS, Game Mode e rede, além de um painel de memória/WSL. O painel mostra RAM disponível e distribuições WSL ativas; encerrar o WSL exige confirmação e é registrado no histórico local.
5. **GamePulse Turbo Mode (Módulo Integrado):**
   Motor em tempo real nativo: detecção automática de jogos, contenção de processos de fundo em **E-Cores + `EcoQoS`**, **Smart RAM Trim**, telemetria de GPU/VRAM, QoS DSCP 46, DNS Benchmark e compatibilidade 100% passiva com Anti-Cheats (**Vanguard, EasyAntiCheat, BattlEye, FACEIT**). Inclui perfis extras (**Modo Trabalho/Silencioso** e **Modo Economia**).
6. **Caixa de Ferramentas & Centro de Resgate (`pulse-safety`):**
   Atalhos guiados para `SFC /scannow`, `DISM /RestoreHealth`, Reset de Rede (Winsock/TCP/DNS), Analisador de Arquivos Grandes e Centro de Rollback unificado (Pontos de Restauração, drivers exportados, backups `.reg`, `snapshot.json` e histórico local de mudanças).

### Módulos Complementares de Diagnóstico e Manutenção

- **Segurança e Diagnóstico:** Consulta do estado do Microsoft Defender e Firewall, atualização de assinaturas e verificação rápida com confirmação; CHKDSK em leitura e acesso ao Diagnóstico de Memória do Windows (ações do Defender ficam indisponíveis quando outro antivírus está ativo).
- **Auditoria Local & Manutenção Agendada:** Confirmação antes de ações destrutivas, ajustes desligados por padrão, limpeza de Registro desmarcada e manutenção mensal opcional para temporários do usuário com mais de sete dias (`--scheduled-maintenance`).
- **Gerenciador de Aplicativos (`winget`):** Lista aplicativos e atualizações via `winget`; permite instalar, atualizar ou desinstalar um pacote por vez usando o ID exato, com confirmação e registro local.
- **Diagnóstico do Windows:** Consulta espaço livre em `C:`, reinicialização pendente, hotfix mais recente, minidumps e estado dos discos; oferece atalho para o Windows Update.
- **Windows Update:** Consulta atualizações de software pelo Windows Update Agent e permite instalar cada item individualmente após confirmação, informando avisos e necessidade de reinicialização.
- **Backup de Reinstalação, Suporte e Impressão:** Exporta manifesto `winget`, gera relatório local de diagnóstico em JSON com prévia e diagnostica/limpa filas de impressão após confirmação.

---

## Como Executar e Compilar

### Download (Windows 10/11 x64)

Baixe o instalador **NSIS** ou o pacote **Portátil (ZIP)** na página de **[GitHub Releases](../../releases)** (com verificação `SHA256SUMS.txt`).

- **Execução sem privilégios desnecessários (`asInvoker`):** o aplicativo inicia normalmente sem exigir UAC na abertura e solicita elevação sob demanda apenas quando uma ação administrativa é executada. Executar o binário não requer Visual Studio.
- **Bandeja do Sistema:** fechar no `[X]` descarrega a janela WebView2 e mantém apenas o motor leve em Rust na bandeja do relógio.
- **Modos CLI:** suporte a `--self-test`, `--check`, `--report`, `--scheduled-maintenance` e `--minimized` — veja [`docs/CLI.md`](docs/CLI.md).

### Compilar a partir do Código-Fonte (Windows 10/11 x64)

Compilar o backend Rust requer **Node.js 22+**, o toolchain Rust definido em [`rust-toolchain.toml`](rust-toolchain.toml) e o linker MSVC (`link.exe`) + Windows SDK (Visual Studio Build Tools com a carga de trabalho C++; a IDE completa não é necessária).

```powershell
npm ci
npm run build
cargo test --manifest-path src-tauri/Cargo.toml --workspace --locked
npx tauri build --no-bundle
```

---

## Documentação

- **Arquitetura do Workspace & Frontend:** [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)
- **Referência de Linha de Comando (CLI):** [`docs/CLI.md`](docs/CLI.md)
- **Guia de Release & Assinatura:** [`docs/RELEASE.md`](docs/RELEASE.md)
- **Como Contribuir:** [`CONTRIBUTING.md`](CONTRIBUTING.md)
- **Política de Segurança:** [`SECURITY.md`](SECURITY.md)
- **Histórico de Alterações:** [`CHANGELOG.md`](CHANGELOG.md)
- **Licença:** [`LICENSE`](LICENSE) (MIT)
