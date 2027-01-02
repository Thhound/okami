# Obi · Histórico de contexto

## 31/12/2026 · Planejamento

Preservar o acesso aos volumes do Koma pelo ícone de áudio.

Referência no [plano da suíte](../plano-okami.md). Registro inicial de contexto. Sem alteração funcional ou teste nesta etapa.

## 31/12/2026 · Diagnóstico técnico compartilhado

O despacho em okami-bin inicializa okami-core/src/diagnostics.rs para obi. A fila limitada registra início, encerramento normal, panic e erros da gravação atômica compartilhada. O arquivo obi.log gira em 2 MiB com uma cópia. O formato aceita eventos tipados e errno, sem texto livre. A gravação atômica agora cria o temporário de forma exclusiva e sincroniza a pasta após publicar.

Validação com cargo test --workspace --locked e compilação de desenvolvimento. Testes de rotação, permissões, link simbólico e remoção do conteúdo de panic passaram. A fila pode perder eventos se saturar ou se o processo for interrompido. Sem instalação. Para reverter a coleta, retirar a inicialização no despacho e revisar os pontos de registro no núcleo.

## 31/12/2026 · Catálogo de 15 temas · implementado

A revisão visual compartilhada em okami-theme/src/lib.rs mantém ACID e Riot renovados e substitui os demais temas internos. O carregador em okami-core/src/lua_config.rs preserva IDs pessoais e traduz escolhas antigas. O primeiro salvamento sobre preferências existentes guarda overrides.pre-15.lua para restauração.

O teste catalog_contrast_and_resolution verificou os 15 IDs neste aplicativo e contraste mínimo de 4,5 para os pares de texto e fundo avaliados. A inspeção visual de todas as combinações de escala e tema continua pendente.

## 31/12/2026 · Identificação no Linux

O executável multicall podia aparecer com o nome genérico ao receber o aplicativo como argumento. O despacho compartilhado em okami-bin/src/main.rs grava o identificador do app no comm da thread principal antes de iniciar os serviços. A interface do Suzu e o serviço de arquivos do Tana têm nomes próprios. Threads de bibliotecas podem manter nomes internos. A suíte passou em 171 testes e a consulta de processos confirmou suzu e suzu-ui em sessão isolada. Reverter pelo backup do executável e reabrir os aplicativos.

## 31/12/2026 · Sino e bandeja

**Planejamento** — Reduzir o destaque permanente da contagem e alinhar o menu ao tema do Obi.

**Implementação** — Em app_main.rs o sino e a contagem têm tratamento separado. Mantidos os cliques de central e Não Perturbe. Em tray.rs, lib.rs e menu.rs o menu usa Rust, GPUI e DBusMenu. Removido o auxiliar Python e GTK. O novo processo obi-menu usa o tema do Obi e fecha pelo botão, Escape, saída do ponteiro ou tempo limite.

**Validação** — 172 testes passaram. Conferência visual com um serviço D-Bus de teste no Wayland. Sem o Persepolis registrado para testar as ações e submenus reais. Para reverter, restaurar o executável anterior e reiniciar o Obi.


## 01/01/2027 · Revisão das pendências e diagnóstico compartilhado

- Plano e motivo — verificar perda de eventos no encerramento e comportamento sem espaço em disco nos dez aplicativos.
- Implementação — okami-core/src/diagnostics.rs separa a escrita e inclui eventos de rota e perfil do Cho sem nomes de dispositivos ou credenciais.
- Validação — cinco processos encerraram com registros de início e fim. A escrita em /dev/full devolveu ENOSPC. O teste cobre a escrita sem encher o disco da sessão.
- Reversão — restaurar o executável anterior do backup de instalação e reiniciar o aplicativo.

## 01/01/2027 · Operações específicas

- Plano e motivo — complementar o diagnóstico genérico sem registrar conteúdo pessoal.
- Implementação — menu.rs registra o resultado da leitura de submenus sem conteúdo do menu.
- Validação — 179 testes automáticos passaram no workspace. O resultado não cobre todas as interações com hardware.
- Reversão — restaurar a cópia anterior do binário e reiniciar o aplicativo. A restauração do executável não desfaz mudanças de configuração do sistema.

## 01/01/2027 · Validação gráfica isolada

O Persepolis registrou o menu via StatusNotifierWatcher em sessão isolada. O menu GPUI minimizou e restaurou a janela. A versão instalada fornece seis ações diretas e nenhum submenu.

## 01/01/2027 · Contraste e escala · instalado

- Motivo e implementação — Alguns pares de cores tinham contraste insuficiente. Em crates/okami-theme/src/lib.rs ajustei 12 paletas compartilhadas pelos dez aplicativos. O menu usa PopupSize de okami-ui para respeitar margens. Ampliei alvos e ajustei o foco com Tab, Shift+Tab e setas. A geometria do menu com aplicativos externos em tela pequena ainda precisa de conferência visual.
- Validação — 22 pares por tema atingiram 4,5:1 nos 15 temas. O teste de catálogo passou nos dez aplicativos. A verificação das cores base não cobre todas as composições com transparência.
- Reversão — Restaurar o executável de okami-before-riot-f7QLQKdH e reabrir o aplicativo.

## 01/01/2027 · Revisão de pendências · instalada

- Motivo e implementação — O menu podia sair pela direita ou voltar à esquerda quando a largura do monitor era desconhecida. app_main.rs, tray.rs e lib.rs repassam a largura da barra a menu.rs, que limita a posição e centraliza o cálculo de tamanho.
- Validação — O teste com fornecedor D-Bus isolado de 16 ações longas abriu em 640 × 400 na coordenada 639 e ficou entre x=351 e x=635. A barra foi reiniciada via unidade temporária de usuário e verificada no Hyprland. A fixture não cobre todos os programas externos.
- Reversão — Restaurar o executável do backup okami-before-riot-g7gvbrmX e reabrir o aplicativo.

## 01/01/2027 · Segunda etapa Neon · instalada

- Motivo e implementação — A espera de reconexão era fixa. Em hypr.rs o intervalo cresce de 250 ms até 8 s, voltando ao inicial ao receber dados.
- Validação e limites — Seis testes passaram. O teste isolado test-obi-reconnect.py mediu intervalos de 250, 500, 1000 e 250 ms após enviar um evento. Não houve reinício do compositor real. A barra foi reiniciada e conferida no Hyprland.
- Reversão — Restaurar o executável compartilhado do backup okami-before-riot-DxqlJHJD e reabrir o aplicativo.

## 01/01/2027 · Quinta etapa Neon · implementada e validada em testes

- Contexto e motivo — Conectar o listener de eventos ao `WmBackend` do `okami-core`, validar buffers `IconPixmap` ARGB32 → RGBA com aritmética checada e alinhar o relógio ao limite exato do segundo.
- Decisão e alteração — Em `crates/okami-obi/src/hypr.rs`, `listen_events` consulta `okami_core::wm::default_backend().event_socket_path()` e separa `is_relevant_wm_event`. Em `crates/okami-obi/src/tray.rs`, extraída `argb32_to_rgba` com validação de dimensões/tamanho. Em `crates/okami-obi/src/app_main.rs`, substituído o sleep fixo de 450 ms por `next_clock_tick_delay`.
- Validação e limites — 9 testes unitários do `okami-obi` passaram (incluindo eventos truncados, pixmaps inválidos e alinhamento do relógio).
- Reversão — Restaurar `okami` do backup mais recente gerado pelo `integrations/install.sh` e reiniciar a barra.

## 01/01/2027 · Sexta etapa Neon · implementada e validada em testes

- Contexto e motivo — Validar remoção limpa de itens SNI órfãos quando o proprietário D-Bus desaparece.
- Decisão e alteração — Adicionada cobertura de teste `prune_dead_owner_removes_ghost_sni_items` em `crates/okami-obi/src/tray.rs`.
- Validação e limites — 10 testes unitários do `okami-obi` passaram na suíte completa do workspace.
- Reversão — Restaurar `okami` do backup mais recente gerado pelo `integrations/install.sh` e reiniciar a barra.

## 01/01/2027 · Correção do clique direito na bandeja após atualização do binário · implementada e validada

- Contexto e motivo — Após substituir `/home/hound1/.local/bin/okami` sem reiniciar o `obi`, `/proc/self/exe` passava a apontar para `.../okami (deleted)` e `TrayAction::Context` falhava silenciosamente ao tentar abrir o menu de contexto (`obi --tray-menu`) nos ícones da bandeja.
- Decisão e alteração — Adicionados `resolve_okami_exe()` (que remove o sufixo ` (deleted)` de `current_exe()` e cai para `~/.local/bin/okami`) e `try_spawn_detached()` em `crates/okami-obi/src/services.rs`; atualizados `crates/okami-obi/src/tray.rs` (com fallback para `ContextMenu` via D-Bus se o spawn falhar) e `crates/okami-obi/src/app_main.rs`.
- Validação e limites — 11 testes unitários do `okami-obi` aprovados (incluindo `clean_deleted_exe_path_strips_linux_deleted_suffix`); binário `release` instalado e processo `obi` reiniciado na sessão.
- Reversão — Restaurar `okami` do backup gerado pelo `integrations/install.sh` e reiniciar a barra.

## 01/01/2027 · Reforma da barra · integração em andamento

- Referência — [Reforma do Okami · Waves 1 e 2](../log-reforma-okami.md).
- Planejamento e motivo — Preservar o menu da bandeja durante atualizações e recarregar a configuração sem reiniciar a barra.
- Comportamento observado — Após substituir o binário, o destino de `/proc/self/exe` podia terminar em ` (deleted)`. Esse caminho inválido impedia a abertura do menu pelo clique direito.
- Implementação — A Wave 1 corrigiu a resolução do executável com `resolve_okami_exe()` em `crates/okami-obi/src/services.rs` e acrescentou a alternativa por D-Bus em `tray.rs`. A Wave 2 integra `app_main.rs` ao observador `inotify` de `crates/okami-core/src/config_watch.rs`.
- Validação e limites — Na Wave 1, passaram 11 testes de `okami-obi` e 15 de `okami-core`. A instalação registrada na entrada anterior cobre a correção da bandeja. A recarga integrada ainda aguarda validação na sessão.
- Pendências e reversão — Compilar e instalar a Wave 2, salvar a configuração com a barra ativa e repetir o clique direito após substituir o binário. Para reverter, restaurar o executável `okami` do backup anterior à reforma gerado por `integrations/install.sh` e reiniciar o Obi.
