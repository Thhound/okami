# Fumi · Histórico de contexto

## 31/12/2026 · Planejamento

Ctrl+A e seleção com Shift foram relatados como ausentes. Reproduzir antes de corrigir.

Referência no [plano da suíte](../plano-okami.md). Registro inicial de contexto. Sem alteração funcional ou teste nesta etapa.

## 31/12/2026 · Diagnóstico técnico compartilhado

O despacho em okami-bin inicializa okami-core/src/diagnostics.rs para fumi. A fila limitada registra início, encerramento normal, panic e erros da gravação atômica compartilhada. O arquivo fumi.log gira em 2 MiB com uma cópia. O formato aceita eventos tipados e errno, sem texto livre. A gravação atômica agora cria o temporário de forma exclusiva e sincroniza a pasta após publicar.

Validação com cargo test --workspace --locked e compilação de desenvolvimento. Testes de rotação, permissões, link simbólico e remoção do conteúdo de panic passaram. A fila pode perder eventos se saturar ou se o processo for interrompido. Sem instalação. Para reverter a coleta, retirar a inicialização no despacho e revisar os pontos de registro no núcleo.

## 31/12/2026 · Catálogo de 15 temas · implementado

A revisão visual compartilhada em okami-theme/src/lib.rs mantém ACID e Riot renovados e substitui os demais temas internos. O carregador em okami-core/src/lua_config.rs preserva IDs pessoais e traduz escolhas antigas. O primeiro salvamento sobre preferências existentes guarda overrides.pre-15.lua para restauração.

O editor em fumi.rs passou a selecionar por grafema e a manter a âncora ao voltar no texto. Inclui seleção total, cópia, recorte e substituição.

O teste catalog_contrast_and_resolution verificou os 15 IDs neste aplicativo e contraste mínimo de 4,5 para os pares de texto e fundo avaliados. A inspeção visual de todas as combinações de escala e tema continua pendente.

## 31/12/2026 · Identificação no Linux

O executável multicall podia aparecer com o nome genérico ao receber o aplicativo como argumento. O despacho compartilhado em okami-bin/src/main.rs grava o identificador do app no comm da thread principal antes de iniciar os serviços. A interface do Suzu e o serviço de arquivos do Tana têm nomes próprios. Threads de bibliotecas podem manter nomes internos. A suíte passou em 171 testes e a consulta de processos confirmou suzu e suzu-ui em sessão isolada. Reverter pelo backup do executável e reabrir os aplicativos.


## 01/01/2027 · Revisão das pendências e diagnóstico compartilhado

- Plano e motivo — verificar perda de eventos no encerramento e comportamento sem espaço em disco nos dez aplicativos.
- Implementação — okami-core/src/diagnostics.rs separa a escrita e inclui eventos de rota e perfil do Cho sem nomes de dispositivos ou credenciais.
- Validação — cinco processos encerraram com registros de início e fim. A escrita em /dev/full devolveu ENOSPC. O teste cobre a escrita sem encher o disco da sessão.
- Reversão — restaurar o executável anterior do backup de instalação e reiniciar o aplicativo.

## 01/01/2027 · Operações específicas

- Plano e motivo — complementar o diagnóstico genérico sem registrar conteúdo pessoal.
- Implementação — fumi.rs registra o resultado de mover a nota à lixeira. O caso da nota pessoal continua sem reprodução.
- Validação — 179 testes automáticos passaram no workspace. O resultado não cobre todas as interações com hardware.
- Reversão — restaurar a cópia anterior do binário e reiniciar o aplicativo. A restauração do executável não desfaz mudanças de configuração do sistema.

## 01/01/2027 · Validação gráfica isolada

Criei uma nota temporária pelo teclado virtual, movi à lixeira e reabri o mesmo contexto. O texto ficou na lixeira e a nota não voltou. O evento NoteTrash registrou sucesso. A nota pessoal original não foi acessada.

## 01/01/2027 · Contraste e escala · instalado

- Motivo e implementação — Alguns pares de cores tinham contraste insuficiente. Em crates/okami-theme/src/lib.rs ajustei 12 paletas compartilhadas pelos dez aplicativos. A barra de ferramentas passou a quebrar linha com alvos de pelo menos 40 px. O painel usa PopupSize de okami-ui para respeitar margens. Em 640 × 400 ficou na tela e recebeu texto do teclado virtual em nota temporária.
- Validação — 22 pares por tema atingiram 4,5:1 nos 15 temas. O teste de catálogo passou nos dez aplicativos. A verificação das cores base não cobre todas as composições com transparência.
- Reversão — Restaurar o executável de okami-before-riot-f7QLQKdH e reabrir o aplicativo.

## 01/01/2027 · Revisão de pendências · instalada

- Motivo e implementação — Em fumi.rs a lixeira ignorava rascunhos sem arquivo. A barra permite descartar o rascunho ao lado de notas salvas e oculta a ação quando resta só o editor vazio. A fixação requer arquivo.
- Validação — Descarte, preservação da nota vizinha e envio à lixeira passaram. Testei a listagem e remoção com quatro réplicas dos metadados e conteúdo fictício. Nenhum original foi excluído.
- Reversão — Restaurar o executável do backup okami-before-riot-g7gvbrmX e reabrir o aplicativo.

## 01/01/2027 · Primeira etapa Neon · instalada

- Motivo e implementação — A troca do arquivo não sincronizava a pasta. A migração podia sobrescrever uma nota criada entre a consulta e a publicação. Em fumi.rs a troca sincroniza o diretório, a importação publica por ligação física exclusiva e o processo mantém uma trava de arquivo.
- Validação e limites — Seis testes do binário passaram. Em Sway privado, conferi permissão 0600, exclusão e reabertura após SIGKILL com nota fictícia. A importação requer suporte a ligações físicas. A edição ainda grava de forma síncrona.
- Reversão — Restaurar o binário compartilhado do backup okami-before-riot-PG8mlaat e reiniciar o aplicativo afetado.

## 01/01/2027 · Segunda etapa Neon · instalada

- Motivo e implementação — As gravações por tecla bloqueavam a edição. Em fumi.rs e autosave.rs, a última edição agenda o salvamento em segundo plano após 350 ms. Um contador e uma trava impedem gravações antigas após troca ou exclusão. O encerramento por SIGTERM aguarda a gravação.
- Validação e limites — Sete testes do binário passaram. Em Sway privado, troca por Tab, Escape, SIGTERM e exclusão preservaram o estado esperado com edição pendente. SIGKILL pode perder alterações ainda em memória. O fechamento pode aguardar o disco.
- Reversão — Restaurar o executável compartilhado do backup okami-before-riot-DxqlJHJD e reabrir o aplicativo.

## 01/01/2027 · Quarta etapa Neon · implementada e validada em testes

- Contexto e motivo — Garantir sanitização de nomes vazios em `filename()`, unicidade garantida na lixeira local para notas homônimas e cobertura de testes de `store()` (`0o600`, zero `.tmp`).
- Decisão e alteração — Em `crates/okami-bin/src/note_files.rs`, adicionado fallback `"nota.md"` para nomes vazios e contador atômico `TRASH_SEQ` em `local_trash()`. Adicionados testes de path traversal, unicidade na lixeira e `store_atomic_permissions_and_no_leftover_tmp` em `crates/okami-bin/src/fumi.rs`.
- Validação e limites — 10 testes unitários do `okami-bin` (Fumi) passaram.
- Reversão — Restaurar `okami` do backup mais recente gerado pelo `integrations/install.sh`.

## 01/01/2027 · Sétima etapa Neon · Ctrl+Z pós-lixeira · instalada e validada

- Contexto e motivo — Permitir desfazer imediatamente o envio da última nota à lixeira com `Ctrl+Z`.
- Decisão e alteração — Em `crates/okami-bin/src/fumi.rs`, adicionado `last_trashed` restaurado atomicamente via `store()` quando `Ctrl+Z` é acionado logo após `trash()`.
- Validação e limites — 10 testes unitários do `okami-bin` (Fumi) passaram.
- Reversão — Restaurar `okami` do backup `okami-before-riot-jIL8buMy`.

## 01/01/2027 · Auditoria geral (Etapa 8) · instalada

- Contexto e motivo — Remover chamada direta `hyprctl -j activewindow` na detecção de contexto da nota.
- Decisão e alteração — Em `crates/okami-bin/src/fumi.rs`, `context()` passou a usar `okami_core::wm::default_backend().query_json("activewindow")`.
- Validação e limites — Suíte completa do workspace aprovada.

## 01/01/2027 · Ergonomia, edição fluida e ícone MD direto · instalada

- Contexto e motivo — Aplicar o brief `05_fumi_correcoes_ergonomia_e_evolucao.md` mantendo o Fumi leve como overlay de captura rápida, **sem** ponte automática ao ecossistema, mas com botão explícito (`MD`) na barra superior para abrir o `.md` atual diretamente.
- Decisão e alteração — Em `crates/okami-bin/src/fumi.rs`:
  - `apply_mark()` agora envolve seleção ativa e faz *toggle* (remove marcadores se já aplicados) em vez de duplicar.
  - Undo agrupado por rajada de digitação (< 500 ms) + Redo (`Ctrl+Shift+Z` / `Ctrl+Y`).
  - `trashed_stack` (até 5 notas) restaurando `.pin` e validando `is_char_boundary` no `Ctrl+Z`.
  - Busca (`Ctrl+F`) encontra primeiro na nota atual destacando a ocorrência e permanece aberta para `Enter` (próxima) / `Esc` (fechar).
  - Clique na linha (`on_mouse_down`) posiciona o cursor ou alterna checkbox `- [ ] ` ↔ `- [x] `; `ensure_cursor_visible` ajusta o scroll automaticamente.
  - Checklists vivos (`Enter` continua `- [ ] ` e remove prefixo vazio; `Ctrl+Space` alterna), renomeação (`F2`) com proteção contra colisão e preservação de metadados, `★` nas fixadas na sidebar, carimbo de hora (`Ctrl+D`), estilização Markdown leve (`#`, `>`, `` `code` ``, `- [x]`), remoção do código morto `"c" if ctrl`, e botão `"MD"` na barra superior abrindo o `.md` atual via `xdg-open` após `flush()`.
- Validação e limites — 13 testes unitários do `okami-bin` (Fumi) passaram com 0 avisos, incluindo `mark_wraps_selection_and_toggles_off_cleanly`, `checklist_enter_and_toggle_work` e `rename_note_files_moves_metadata_and_blocks_collision`.
- Reversão — Restaurar `okami` do backup mais recente gerado pelo `integrations/install.sh`.

## 02/01/2027 · Wave 3 · Extração para crate dedicada `okami-fumi` · implementada e validada

- Contexto e motivo — Separar o Fumi do despachante `okami-bin`, concluindo o modelo onde todos os 10 aplicativos possuem sua própria crate enquanto preservam o processo OS isolado.
- Decisão e alteração — Criada a crate `crates/okami-fumi` (`Cargo.toml`, `src/lib.rs`, `src/autosave.rs`, `src/note_files.rs`) e removidas as dependências de interface/editor de `crates/okami-bin/Cargo.toml`; `okami-bin/src/main.rs` agora despacha `AppId::Fumi => okami_fumi::run()`.
- Validação e limites — `cargo test -p okami-fumi --locked` aprovado (13 passed, 0 failed, 0 avisos) e integrado à suíte completa do workspace.
- Reversão — Restaurar `okami` do backup gerado pelo `integrations/install.sh` ou reverter o commit da Wave 3.
