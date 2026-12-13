# Plano: Redesign do Frontend do SystemPulse

## Objetivo

Dar ao SystemPulse uma interface desktop mais clara, consistente e fácil de operar, mantendo React no frontend, Tauri/WebView2 como janela do app e o backend Rust existente. O WebView2 é apenas a camada de renderização; o executável continua sendo um app desktop com acesso nativo ao Windows.

O redesign não altera a lógica de manutenção, os comandos Tauri, o sistema de privilégios, a bandeja ou os dados exibidos. A primeira entrega é visual e de navegação; mudanças funcionais ficam limitadas a estados de interface necessários para explicar ações e resultados.

## Leitura inicial da interface

- `App.tsx` mantém a navegação e uma barra superior com indicadores compactos de CPU, RAM e modo GamePulse.
- `Sidebar.tsx` coloca onze páginas no mesmo nível de navegação, além do botão de elevação e do estado da bandeja.
- `styles.css` já define uma identidade escura azul, mas muitos componentes e páginas também usam estilos inline.
- As páginas usam cartões e tabelas como base; densidade, espaçamento, títulos, estados vazios e mensagens variam entre telas.
- O app já reúne manutenção geral, drivers, segurança, diagnóstico, atualizações, GamePulse e recuperação; a interface deve ajudar a distinguir essas áreas.

## Direção visual

- Manter o tema escuro e a identidade azul/ciano do SystemPulse, com menos brilho decorativo e mais contraste para leitura.
- Tratar o produto como um utilitário desktop de manutenção: hierarquia tipográfica clara, estados explícitos e ações primárias visíveis.
- Reservar cores de alerta para riscos, avisos e ações destrutivas; não usar vermelho/âmbar como decoração.
- Favorecer layout estável em 1220 × 780 e permitir uso a partir da largura mínima configurada de 980 px.
- Usar componentes compartilhados em React/CSS; não introduzir outro framework nem substituir a arquitetura Tauri.

## Etapas

### 1. Organizar a navegação e o shell

- Agrupar as onze páginas em seções: **Visão geral**, **Sistema** (Drivers, Inicialização, Limpeza, Segurança, Diagnóstico, Windows Update), **Ferramentas** (Aplicativos, Caixa de Ferramentas) e **GamePulse** (Turbo, Centro de Resgate).
- Manter uma página ativa claramente identificada, incluir ícones com rótulos consistentes e permitir recolher a barra lateral.
- Melhorar a barra superior com título, breve contexto da tela e estados CPU/RAM, administrador e GamePulse em posições previsíveis.
- Preservar o botão “Elevar para Admin” e explicar quando uma ação requer elevação.

### 2. Criar uma base visual compartilhada

- Consolidar cores, tipografia, escala de espaçamento, raios, bordas e elevação em tokens CSS.
- Padronizar `PageHeader`, `Card`, `StatusBadge`, `ActionButton`, `DataTable`, `EmptyState`, `LoadingState`, `ErrorBanner` e `ConfirmDialog`.
- Substituir gradualmente estilos inline recorrentes por classes reutilizáveis.
- Definir estados hover, foco por teclado, desabilitado e carregamento, com contraste legível.

### 3. Redesenhar a Visão Geral

- Colocar a saúde geral e o resultado mais recente da verificação no primeiro bloco visual.
- Separar alertas acionáveis de métricas informativas.
- Mostrar recomendações com ação e destino claros; cada recomendação deve explicar o motivo e se exige administrador ou reinicialização.
- Manter o fluxo 1-Click Care existente, deixando explícita a diferença entre **analisar** e **aplicar correções**.

### 4. Harmonizar as telas operacionais

- **Drivers:** priorizar fonte, dispositivo correspondente, estado de compatibilidade, versão instalada e ações disponíveis; manter ofertas sem correspondência bloqueadas.
- **Acelerar & Boot:** separar uso atual, WSL, itens de inicialização e ajustes reversíveis em grupos legíveis.
- **Segurança e Diagnóstico:** distinguir “protegido”, “desativado”, “não avaliado” e “sem dados”; não transformar ausência de dados em status saudável.
- **Limpeza, Atualizações, Aplicativos e Ferramentas:** padronizar filtros, seleção, confirmação, progresso e resumo do resultado.
- **GamePulse e Centro de Resgate:** tornar o estado ativo e as ações de reversão mais visíveis sem competir com tarefas de manutenção comuns.

### 5. Polir interação desktop e acessibilidade

- Melhorar foco e navegação por teclado, nomes acessíveis de ícones e leitura por leitor de tela.
- Evitar tabelas cortadas: usar quebra, rolagem controlada ou cartões adaptados para larguras menores.
- Usar confirmações consistentes para instalação, exclusão, desligamento de WSL e rollback.
- Rever comportamento ao fechar a janela, minimização para bandeja e textos de estado sem alterar a lógica da bandeja.

### 6. Revisar e entregar

- Revisar todas as páginas em WebView2 no tamanho normal e no tamanho mínimo da janela.
- Verificar visualmente estados carregando, vazio, erro, sucesso, administrador e não administrador.
- Executar o build de produção pelo CLI do Tauri para empacotar `dist` no executável; não compilar o binário de produção diretamente pelo Cargo.
- Registrar limitações visuais conhecidas e manter cópia do executável anterior antes de substituir o portátil.

## Critérios de conclusão

- Todas as páginas compartilham hierarquia visual, componentes e mensagens de estado consistentes.
- Um usuário consegue identificar a página ativa, a próxima ação segura e se ela exige administrador ou reinicialização.
- A navegação e as tabelas funcionam na largura mínima suportada, sem conteúdo ou ações inacessíveis.
- A interface não afirma sucesso quando a coleta falhou ou retornou dados incompletos.
- O build de produção abre com os assets empacotados, sem depender de `localhost`.
- Os comandos Tauri e o comportamento do backend permanecem compatíveis com a interface redesenhada.

## Fora do escopo inicial

- Reescrever o frontend em WinUI, WPF ou outro toolkit nativo.
- Alterar políticas de segurança, elevação, atualização ou limpeza do Windows.
- Adicionar novas fontes de dados de drivers ou mudar o comportamento das instalações.
- Alterar a bandeja, o daemon GamePulse ou o formato dos dados persistidos.
