# SystemPulse

**Suíte Unificada de Otimização, Limpeza, Atualização Segura de Drivers e Game Boost para Windows 10/11**, construída em **Rust + Tauri v2 + React 18** (~8–12 MB portátil, sem telemetria invasiva e sem "snake oil").

O **SystemPulse** reúne em um único executável nativo a experiência integrada de manutenção completa estilo *IObit Advanced SystemCare + Driver Booster* com o motor em tempo real do **[GamePulse](../GamePulse/README.md)** como módulo **Turbo / Game Boost**.

---

## Os 6 Pilares da Arquitetura

1. **1-Click Care (Painel Central & Health Score 0–100):**
   Varredura paralela e não destrutiva de lixo recuperável, drivers desatualizados ou com erro, itens lentos de inicialização, ajustes de energia/rede e integridade do sistema.
2. **Driver & Runtime Updater (Drivers Oficiais + Runtimes Gamer):**
   Inventário nativo via `SetupAPI` / `CfgMgr32`, busca de drivers **WHQL assinados** via Windows Update Agent (`IUpdateSearcher`), detecção de versões de GPU e atualização de **Game Runtimes** (Visual C++ 2005–2022, DirectX End-User, .NET Desktop, OpenAL) — instalações de driver pelo app exigem **Ponto de Restauração + Exportação do driver anterior (`pnputil /export-driver`)**.
3. **Deep Clean & Registro Seguro:**
   Limpeza *dry-run* primeiro de arquivos temporários, caches de shaders (DirectX / NVIDIA / AMD), `SoftwareDistribution\Download`, dumps de crash e caches de navegadores (preservando cookies, sessões e senhas), além de higienização conservadora de entradas comprovadamente órfãs no Registro com backup `.reg`.
4. **Startup Manager & System Tuner:**
   Controle de inicialização (`HKCU`/`HKLM Run`, `StartupApproved` e pasta Startup), ajustes reversíveis de sistema, energia, HAGS, Game Mode e rede, além de um painel de memória/WSL. O painel mostra RAM disponível e distribuições WSL ativas; encerrar o WSL exige confirmação e é registrado no histórico local, pois também encerra processos e contêineres Linux ativos.
5. **GamePulse Turbo Mode (Módulo Integrado):**
   Motor do **GamePulse** integrado nativamente: detecção automática de jogos, contenção de vilões em **E-Cores + `EcoQoS`**, **Smart RAM Trim**, telemetria de GPU/VRAM, QoS DSCP 46, DNS Benchmark e compatibilidade 100% passiva com Anti-Cheats (**Vanguard, EasyAntiCheat, BattlEye, FACEIT**). Inclui perfis extras (**Modo Trabalho/Silencioso** e **Modo Economia**).
6. **Caixa de Ferramentas & Centro de Resgate (`safety-guard`):**
   Atalhos guiados para `SFC /scannow`, `DISM /RestoreHealth`, Reset de Rede (Winsock/TCP/DNS), Analisador de Arquivos Grandes e Centro de Rollback unificado (Pontos de Restauração, drivers exportados, backups `.reg` e `snapshot.json`).

7. **Segurança e Diagnóstico:**
   Consulta do estado do Microsoft Defender e Firewall, atualização de assinaturas e verificação rápida com confirmação; CHKDSK em leitura e acesso ao Diagnóstico de Memória do Windows. As ações do Defender ficam indisponíveis quando ele não é o antivírus ativo.

8. **Auditoria local:**
   Confirmação antes da otimização, ajustes desligados por padrão, limpeza de Registro desmarcada e histórico local de mudanças no Centro de Resgate. Leituras incompletas são sinalizadas no Health Score.

9. **Gerenciador de aplicativos:**
   Lista aplicativos e atualizações via winget; permite instalar, atualizar ou desinstalar um pacote por vez usando o ID exato, com confirmação e registro local.

10. **Diagnóstico do Windows:**
    Consulta espaço livre em C:, reinicialização pendente, hotfix mais recente, minidumps e estado informado pelos discos; oferece atalho para abrir Windows Update.

11. **Windows Update:**
    Consulta atualizações de software pelo Windows Update Agent e permite instalar cada item individualmente após confirmação, informando avisos e necessidade de reinicialização.

12. **Backup de reinstalação, suporte e impressão:**
    Exporta manifesto winget com IDs e versões reconhecidos pelo catálogo e gera relatório local de diagnóstico em JSON com prévia antes de baixar. Diagnostica impressoras e limpa uma fila selecionada após confirmação. Aplicativos fora do winget e configurações pessoais não são incluídos.

As ações do módulo Ferramentas agora pedem confirmação antes de iniciar, e os resultados de reparos, ajustes, inicialização, drivers, runtimes, limpeza e atualização de aplicativos são registrados no histórico local do Centro de Resgate. Uma manutenção mensal opcional pode limpar temporários do usuário com mais de sete dias.

---

## Como Executar e Compilar

- **Executável Portátil:** execute [`SystemPulse.exe`](SystemPulse.exe) (~5.7 MB); o Windows solicitará confirmação do UAC porque o app precisa de acesso administrativo para aplicar ajustes do sistema. Executar o aplicativo não requer Visual Studio. Fechar no `[X]` descarrega a interface WebView2 e mantém apenas o motor leve em Rust na bandeja do relógio.
- **Smoke Test de Diagnóstico:** `.\SystemPulse.exe --self-test`
- **Verificação de terminal:** `.\SystemPulse.exe --check --json` (código 0 sem os achados críticos definidos, 1 com atenção, 3 se não foi possível avaliar).
- **Relatório JSON no terminal:** `.\SystemPulse.exe --report --json`

### Compilar a partir do Código-Fonte (Windows 10/11 x64)

Compilar o backend Rust requer o linker MSVC (`link.exe`) e o Windows SDK, fornecidos pelo Visual Studio Build Tools com a carga de trabalho C++; a IDE completa não é necessária. Para apenas executar o executável portátil, não instale essas ferramentas.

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
- **Plano de Paridade com WinForge e Advanced SystemCare:** [`docs/superpowers/plans/2026-12-06-systempulse-paridade-winforge.md`](docs/superpowers/plans/2026-12-06-systempulse-paridade-winforge.md)
