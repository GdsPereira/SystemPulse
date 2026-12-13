# Plano de Paridade SystemPulse + WinForge

**Data:** 2026-12-06  
**Status:** Em implementação incremental  
**Referências de produto:** [WinForge de guilhermehenn](https://github.com/guilhermehenn/winforge), [documentação técnica 4.0](https://github.com/guilhermehenn/winforge/blob/main/docs/documentacao-tecnica-4.0.md) e [Advanced SystemCare](https://www.iobit.com/en/advancedsystemcarefree.php).

## Objetivo

Evoluir o SystemPulse para uma suíte local de manutenção do Windows que reúna a experiência de 1-Click Care do Advanced SystemCare, os fluxos seguros de manutenção do WinForge e os módulos que o SystemPulse já possui. Preservar Windows 10/11, Rust + Tauri + React, privacidade local, ações explicáveis e reversibilidade quando tecnicamente possível.

Este plano cobre **paridade de capacidades**, não cópia de interface, textos, código ou marca. O WinForge de referência está sob GPL-3.0; a implementação será independente, usando requisitos e comportamento observáveis. Se for necessário reutilizar código ou módulos dele, fazer antes uma revisão de compatibilidade de licença.

## Estado atual verificado

- Já há módulos para limpeza, inventário/atualização de drivers pelo Windows Update, runtimes via winget, inicialização, ajustes, Game Boost, DISM/SFC, reset de rede, arquivos grandes e backups/rollback.
- O frontend compila com `npm run build`.
- A validação Rust não foi concluída neste ambiente porque falta o linker MSVC `link.exe`.
- O relatório 1-Click Care atualmente deixa `registry_findings` vazio em caminho de fallback e não possui resultado explícito por etapa; health score pode parecer completo quando uma leitura falha.
- Ainda não localizei equivalentes completos para manutenção agendada, histórico unificado de mudanças, saúde/SMART do disco, atualizações do Windows e de aplicativos, segurança via Microsoft Defender, análise de minidumps, teste de memória, manutenção de impressão, backup antes de reinstalar, exportação de relatório, CLI e localização pt/en/es.

## Implementação em andamento

- [x] Exibir leituras parciais do 1-Click Care em vez de tratá-las como diagnóstico completo; volume do Windows ausente agora reduz confiança e marca o score parcial.
- [x] Pedir confirmação antes do Otimizar Agora e deixar ajustes de sistema desmarcados inicialmente.
- [x] Remover seleção automática da limpeza de Registro.
- [x] Criar histórico local de limpeza e ajustes disparados pelo 1-Click Care e apresentá-lo no Centro de Resgate.
- [x] Adicionar CHKDSK em modo somente leitura e atalho ao Diagnóstico de Memória nativo.
- [x] Adicionar leitura do Microsoft Defender/Firewall e ações explícitas para assinaturas/verificação rápida, desativadas quando o Defender não é o provedor ativo.
- [x] Adicionar consulta de atualizações do winget e atualização individual por ID exato, confirmação, validação do identificador e registro local do resultado.
- [x] Adicionar interface inicial de CLI `--check`/`--report` em JSON; o relatório HTML, códigos completos de severidade e contratos compartilhados da UI ainda ficam pendentes.
- [x] Adicionar diagnóstico de espaço do sistema, reinicialização pendente, hotfix recente, minidumps e estado de disco exposto pelo Windows, com atalho para Windows Update.
- [x] Expandir o histórico local para incluir alterações de inicialização, ajustes, reparos, drivers, runtimes, limpeza, winget e itens enviados à Lixeira; manter ações não reversíveis identificadas.
- [x] Exigir confirmação antes de iniciar ferramentas de reparo do Windows.
- [x] Adicionar tarefa mensal opcional para temporários do usuário com mais de sete dias, executada somente com sessão aberta, com histórico e desligamento pelo Centro de Resgate.
- [ ] Demais fases e itens abaixo seguem pendentes; paridade total ainda não foi atingida.

## Princípios e limites

1. Operações automáticas e agendadas serão somente leitura ou limpeza estritamente limitada por idade e escopo.
2. Ações que apagam, desinstalam, atualizam ou alteram rede/segurança exigem resumo e confirmação antes da execução.
3. Cada ajuste reversível registra valor anterior, valor aplicado, horário e método de reversão; ações sem volta são rotuladas antes da confirmação.
4. Falha, timeout, falta de permissão ou indisponibilidade de uma etapa será exibida como **não avaliada**, nunca como saudável.
5. Não inserir um limpador de Registro genérico no fluxo automático. Itens de Registro só entram após regras conservadoras, evidência clara e backup individual, fora do botão Otimizar padrão.
6. Usar Windows Update, Microsoft Defender, DISM, SFC, CHKDSK, winget e APIs nativas. Não prometer ganho percentual de velocidade.
7. Bandeja e monitor preventivo serão opt-in; monitor apenas observa e notifica.
8. Sem telemetria ou envio de dados do dispositivo. Relatórios e logs permanecem locais e devem remover segredos.

## Fase 0 — Fechar a linha de base e contratos

- [ ] Preparar ambiente Windows com Visual Studio Build Tools (MSVC) e executar `cargo test --workspace`, build Tauri e `--self-test`.
- [ ] Corrigir falhas já detectadas em 1-Click Care: propagar achados reais, adicionar estado de sucesso/falha/timeout por categoria e marcar score parcial como incompleto.
- [ ] Fazer inventário de comandos Tauri, páginas, crates e ações mutáveis; documentar permissões admin e impacto/reversibilidade.
- [ ] Criar modelos compartilhados para `CheckResult`, `ActionPlan`, `ChangeRecord`, progresso, cancelamento e erro legível.
- [ ] Definir matriz Windows 10/11, direitos mínimos, disponibilidade de ferramentas e fallback quando winget/Defender/Restore Point não estiver disponível.
- **Concluído quando:** baseline Rust passa em máquina Windows com linker; o dashboard não mascara falhas parciais; todo comando de mutação possui contrato de confirmação, privilégio e rollback.

## Fase 1 — Manutenção, histórico e relatórios

- [ ] Unificar 1-Click Scan e Otimizar em duas operações: verificação somente leitura e plano de correções selecionáveis, com prévia, confirmação e progresso cancelável.
- [ ] Corrigir score para incluir disco, manutenção pendente, proteção, reinicialização pendente, atualizações e cobertura de leituras; documentar pesos e limitar score quando existir achado crítico ou etapa incompleta.
- [ ] Adicionar histórico local de manutenções e mudanças, com antes/depois, resultado, elevação e ação de desfazer quando disponível.
- [x] Gerar relatório JSON local de diagnóstico com prévia para revisão; HTML/texto e pacote sanitizado consolidado continuam pendentes.
- [ ] Adicionar busca global de ações, mensagens em linguagem clara e próximos passos acionáveis.
- **Concluído quando:** cada recomendação aponta para uma ação real; scan não altera o sistema; falhas e ações sem rollback são explícitas; exportação não inclui credenciais ou dados pessoais não revisados.

## Fase 2 — Cuidar: limpeza e desempenho

- [ ] Expandir limpeza para temporários por idade, relatórios de erro, atalhos quebrados enviados à Lixeira, duplicados e arquivos grandes com exclusão seletiva.
- [ ] Manter preview obrigatório, contagem/bytes, idade mínima, checagem de locks, proteção contra reparse points e preservação de perfil/sessão de navegador.
- [ ] Expandir Startup Manager para aplicações, tarefas agendadas e serviços com impacto baseado em evidência, opção de atraso somente se segura, e restauração do estado original.
- [ ] Adicionar visão de processos pesados em tempo real, encerramento manual com confirmação, uso CPU/RAM/disco e telemetria de hardware apenas quando disponível.
- [ ] Adicionar manutenção mensal opcional: relatório e limpeza limitada a temporários com mais de 7 dias; nunca atualizar, reparar, esvaziar Lixeira ou aplicar ajustes sem interação.
- **Concluído quando:** tarefas agendadas são opt-in, auditáveis e idempotentes; os scans são canceláveis; ações destrutivas mostram impacto e exclusões elegíveis antes da confirmação.

## Fase 3 — Consertar: diagnóstico e recuperação

- [ ] Expandir reparos com CHKDSK em modo diagnóstico e fluxo explícito para reparo/reinício, além de estado de fila de reparo.
- [ ] Ler saúde básica do armazenamento/SMART quando suportado, espaço por volume, reinicialização pendente e causa provável de BSOD via minidumps/Event Log.
- [ ] Adicionar teste de memória como agendamento/instrução para a ferramenta nativa do Windows, sem alegar execução concluída antes do reboot.
- [ ] Adicionar diagnóstico e reparo de rede guiado (conectividade, DNS, proxy, Winsock) com snapshot dos valores e plano de rollback quando aplicável.
- [x] Adicionar consulta de impressoras/fila e limpeza confirmada da fila selecionada; reinício do spooler e reparo guiado continuam pendentes.
- [ ] Streaming de logs de ferramentas, tratamento de códigos de saída/localização, timeout, cancelamento seguro e indicação de reinicialização necessária.
- **Concluído quando:** reparos distinguem diagnóstico de mutação, não bloqueiam a UI e registram comandos/resultado sem gravar dados sensíveis.

## Fase 4 — Proteger e atualizar

- [ ] Exibir status do Microsoft Defender e Firewall, antivírus ativo, proteção em tempo real, assinaturas, ameaças e últimas verificações; respeitar antivírus de terceiros.
- [ ] Oferecer atualização de assinaturas e Quick Scan pelo Defender após consentimento, sem substituir nem desabilitar o antivírus instalado.
- [x] Criar visão de Windows Update: listar atualizações disponíveis pelo Windows Update Agent, instalar individualmente após confirmação e avisar sobre resultado/reinicialização; estado e pausa continuam pendentes.
- [x] Expandir atualizações de aplicativos com winget: listar inventário/atualizações e oferecer instalação/upgrade/desinstalação individual por ID exato, com confirmação e histórico; origem/versão detalhadas e seleção em lote continuam pendentes.
- [ ] Resolver instalação/reparo/ausência do winget com instruções ou mecanismo oficial validado.
- [x] Exportar manifesto Winget de aplicativos reconhecidos e suas versões para backup antes de reinstalar; exportação/restauração de configurações e rede continuam pendentes.
- **Concluído quando:** origem e versão do pacote são visíveis; riscos e reboot são apresentados; operações podem ser canceladas sem alegar rollback de instaladores externos.

## Fase 5 — Configurar e reversão

- [ ] Reestruturar a navegação em Cuidar, Consertar, Proteger e Configurar sem remover páginas especializadas existentes.
- [ ] Consolidar ajustes Windows em catálogo tipado com descrição, recomendação, edição/versão aplicável, estado atual, perfil e risco.
- [ ] Guardar valor original por usuário/máquina antes de cada alteração; permitir desfazer um ajuste e todos os ajustes feitos pelo SystemPulse.
- [ ] Separar ajustes de privacidade, segurança, desempenho, Windows Update e personalização; personalização será opt-in e nunca recomendada pelo Otimizar.
- [ ] Cobrir testes de migração/alteração externa para não restaurar cegamente valores obsoletos.
- **Concluído quando:** todos os ajustes exibem estado real, alcance HKCU/HKLM, elevação, reinício e caminho de reversão; o histórico não afirma reversibilidade quando ela não existe.

## Fase 6 — Superfícies do produto e localização

- [ ] Adicionar modo console/CLI com comandos Check JSON, Report e atalhos para a mesma camada de serviços usada pela interface.
- [ ] Adicionar monitor de bandeja opt-in somente leitura para pouco espaço, saúde de disco quando disponível, proteção desligada e manutenção vencida; cada alerta leva à página correspondente.
- [ ] Adicionar agendador UI para manutenção mensal e gestão segura da tarefa criada pelo aplicativo.
- [ ] Localizar interface, mensagens, relatórios e CLI em português, inglês e espanhol, seguindo idioma do Windows com escolha manual persistida.
- [ ] Implementar instalador/atualizador/desinstalador, assinatura de binários, verificação SHA-256 e restauração de arquivos se atualização falhar.
- **Concluído quando:** UI e CLI compartilham contratos e regras; bandeja não executa correções; instalação, atualização e remoção são verificáveis e preservam histórico mediante escolha.

## Fase 7 — Qualidade, segurança e lançamento

- [ ] Executar suíte Cargo, build TypeScript, build Tauri e self-test em Windows 10/11 x64 limpos e elevados/não elevados.
- [ ] Criar testes de integração com ferramentas simuladas para timeout, saída localizada, falta de rede, recusa de UAC e cancelamento.
- [ ] Revisar privilégio mínimo, quoting de argumentos, caminhos não confiáveis, symlinks, logs e dados pessoais; validar assinaturas/hash de downloads.
- [ ] Testar restore point indisponível/frequência, interrupção no meio do lote e rollback após fechar/reabrir o aplicativo.
- [ ] Atualizar README para refletir somente capacidades implementadas; publicar matriz de cobertura e limitações conhecidas.
- **Concluído quando:** fluxos críticos passam em máquina de teste, operações degradam com segurança e documentação corresponde ao comportamento observado.

## Ordem recomendada e entregas

| Marco | Fases | Resultado utilizável |
| --- | --- | --- |
| M1 | 0–1 | Diagnóstico confiável, correções selecionáveis, histórico e relatório |
| M2 | 2–3 | Cobertura forte de limpeza, desempenho, reparo e diagnóstico |
| M3 | 4–5 | Segurança, atualização e ajustes reversíveis |
| M4 | 6–7 | CLI, alertas, localização, empacotamento e release |

As fases são incrementais: cada marco permanece útil sem exigir que o seguinte esteja pronto. Atualização de driver deve continuar pela cadeia segura já planejada (Windows Update/provedor oficial), não por repositórios de terceiros.

## Fora do escopo desta paridade

- Antivírus próprio, proteção web, reconhecimento facial ou promessa de remoção de malware: o SystemPulse reporta e aciona Microsoft Defender.
- Limpeza agressiva de Registro, “RAM optimizer” que descarte cache do sistema, desativação automática de serviços do Windows ou promessas percentuais de velocidade.
- Reutilização direta de código GPL-3.0 sem decisão explícita sobre distribuição/licença do produto.

