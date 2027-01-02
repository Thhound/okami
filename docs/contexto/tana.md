# Tana · Histórico de contexto

## 31/12/2026 · Planejamento

Priorizar integridade de transferências e reversão. [Histórico anterior](../TANA-LOG.md).

Referência no [plano da suíte](../plano-okami.md). Registro inicial de contexto. Sem alteração funcional ou teste nesta etapa.

## 31/12/2026 · Transferências e reversão implementadas no código

Em fs_ops.rs, move_new passou a sincronizar diretórios, conferir os destinos publicados e verificar a identidade das pastas antes da remoção. Falha após publicação identifica a cópia e a limpeza pendente. rename_failure preserva a recusa quando a exclusividade não pode ser garantida. A limpeza da área temporária agora reporta erros. A lixeira sincroniza metadados e preserva bytes do caminho do link. Ctrl+Z mantém o conflito pendente e a restauração manual admite outro nome. Em batch_rename.rs, rollback relata os caminhos de recuperação e evita restaurar um temporário alheio após falha de reversão.

Regressões em fs_ops.rs, batch_rename.rs e tests/transfers.rs incluem failed_destination_sync_keeps_both_copies, changed_destination_preserves_source, replacement_directory_survives_post_publish_cleanup, fifo_and_read_only_staging_are_cleaned, unsupported_exclusive_rename_never_authorizes_overwrite, rollback_reports_stranded_destination_without_moving_foreign_temp e undo_trash_and_created_preserve_pending_on_failure.

cargo test -p okami-tana --locked passou de 21 + 7 + 17 para 27 + 8 + 22 execuções nas três suítes. Alguns testes internos rodam também na integração. HOME, TMPDIR e XDG descartáveis, com segunda área temporária em /dev/shm para EXDEV. rustfmt dos arquivos alterados e git diff --check passaram. cargo fmt --all --check falhou antes e depois, começando em okami-bin/src/main.rs. Sem instalação. Ainda faltam validação de desligamento real, volumes remotos e concorrência entre a última verificação e a remoção. Para reverter, restaurar as alterações desta rodada nos três arquivos e repetir os testes.

## 31/12/2026 · Diagnóstico técnico compartilhado

O despacho em okami-bin inicializa okami-core/src/diagnostics.rs para tana. A fila limitada registra início, encerramento normal, panic e erros da gravação atômica compartilhada. O arquivo tana.log gira em 2 MiB com uma cópia. O formato aceita eventos tipados e errno, sem texto livre. A gravação atômica agora cria o temporário de forma exclusiva e sincroniza a pasta após publicar.

Validação com cargo test --workspace --locked e compilação de desenvolvimento. Testes de rotação, permissões, link simbólico e remoção do conteúdo de panic passaram. A fila pode perder eventos se saturar ou se o processo for interrompido. Sem instalação. Para reverter a coleta, retirar a inicialização no despacho e revisar os pontos de registro no núcleo.

### Tana · Edição, monitoramento e configuração

O cursor em text_input.rs usava valores escalares e dividia acentos e emojis. Agora usa grafemas estendidos, inclusive em movimentos por palavra. O monitor em watch.rs perdia a causa dos erros. A instalação ocorre no trabalhador de navigation.rs, com diagnóstico de limite, permissão, montagem remota e falha parcial. A barra de estado sinaliza F5 e a janela volta a consultar pastas com monitoramento degradado ao recuperar foco. A leitura inicial da configuração precede a janela. O escritor serializado conserva o último estado e aguarda a gravação no encerramento normal. Erros são sinalizados na interface e no diagnóstico.

Passaram graphemes_survive_edits_and_joining, external_changes, limit_and_mounts e flushes_latest_config_on_shutdown. Montagens remotas simuladas por registros de mountinfo. Faltam validar servidores reais e medir latência em pastas grandes. Reverter os módulos de edição, monitoramento, navegação e configuração em conjunto com as integrações em app_main.rs e lib.rs.

## 31/12/2026 · Catálogo de 15 temas · implementado

A revisão visual compartilhada em okami-theme/src/lib.rs mantém ACID e Riot renovados e substitui os demais temas internos. O carregador em okami-core/src/lua_config.rs preserva IDs pessoais e traduz escolhas antigas. O primeiro salvamento sobre preferências existentes guarda overrides.pre-15.lua para restauração.

O FileManager1 em file_manager.rs renova o prazo de inatividade após chamadas. Duas chamadas em barramento isolado confirmaram renovação e saída. A interface em app_main.rs ganhou trilho de caminho e controle de prévia.

O teste catalog_contrast_and_resolution verificou os 15 IDs neste aplicativo e contraste mínimo de 4,5 para os pares de texto e fundo avaliados. A inspeção visual de todas as combinações de escala e tema continua pendente.

## 31/12/2026 · Revisão de interface GPUI · implementada

O caminho e a prévia apareciam em duplicidade. app_main.rs reúne navegação, divisão e inspetor na barra superior, distingue SSH e detalha um disco por vez. A listagem local foi conferida no Wayland. Ações remotas e alterações de discos não foram exercitadas.

A suíte compartilhada passou em 167 testes. Ainda falta conferir todas as escalas. Para reverter a interface, restaurar o executável anterior do backup da instalação.

## 31/12/2026 · Correções e testes de regressão

Em devices.rs, a identificação de favoritos SFTP ignorava a porta ao exibir caminhos. A identificação agora distingue portas no mesmo host e reconhece porta 22 explícita. Testes locais de favoritos, interpretação de lsblk e transferências passaram. Nenhum servidor remoto ou disco físico foi alterado.

A suíte compartilhada passou em 170 testes. A reversão do código pode ser feita pelo backup do instalador.

## 31/12/2026 · Nome do aplicativo e organização dos fontes

Uma cópia de segurança chamada tana-faro causava dúvida sobre o nome do gerenciador. O nome exibido em okami-theme e o título em okami-tana/src/app_main.rs passaram a usar Tana. Mantidos o identificador tana, o comando e o vínculo MIME. A entrada local tana.desktop foi validada com desktop-file-validate. Os 170 testes Rust passaram. O código ativo continua em crates/okami-tana. O repositório independente antigo foi arquivado junto aos módulos Manga para preservar referências relativas. O mapa local de movimentações permite desfazer a reorganização.

## 31/12/2026 · Identificação no Linux

O executável multicall podia aparecer com o nome genérico ao receber o aplicativo como argumento. O despacho compartilhado em okami-bin/src/main.rs grava o identificador do app no comm da thread principal antes de iniciar os serviços. A interface do Suzu e o serviço de arquivos do Tana têm nomes próprios. Threads de bibliotecas podem manter nomes internos. A suíte passou em 171 testes e a consulta de processos confirmou suzu e suzu-ui em sessão isolada. Reverter pelo backup do executável e reabrir os aplicativos.

## 31/12/2026 · Divisão de painéis e inspetor

**Motivo e decisão** — O comando de divisão salvava o valor sem invertê-lo. O separador tinha um pixel e não recebia entrada. A prévia flutuante competia com o inspetor.

**Implementação** — Em app_main.rs, F3 e o botão alternam a divisão. Arrastar a alça ajusta a largura na janela e o clique duplo restaura metades iguais. O inspetor bloqueia a criação e a apresentação do popup na lista e na grade.

**Validação** — Em janela Wayland com configurações temporárias, o primeiro F3 gravou split_view verdadeiro. Após Espaço, o segundo gravou falso. ShowItems passou em D-Bus isolado. Faltam a conferência manual do arraste e a passagem do mouse em todas as visualizações. Reversão pelo executável anterior.


## 01/01/2027 · Revisão das pendências e diagnóstico compartilhado

- Plano e motivo — verificar perda de eventos no encerramento e comportamento sem espaço em disco nos dez aplicativos.
- Implementação — okami-core/src/diagnostics.rs separa a escrita e inclui eventos de rota e perfil do Cho sem nomes de dispositivos ou credenciais.
- Validação — cinco processos encerraram com registros de início e fim. A escrita em /dev/full devolveu ENOSPC. O teste cobre a escrita sem encher o disco da sessão.
- A proporção do F3 era perdida e a interface verificava caminhos durante a interação. config.rs persiste a proporção. app_main.rs usa metadados da listagem para arraste e valida o caminho digitado em segundo plano. Passaram leitura de 10 mil entradas, persistência e falha de limpeza após publicação entre dois volumes. Faltam montagem remota e arraste manual.
- Reversão — restaurar o executável anterior do backup de instalação e reiniciar o aplicativo.
- Teste complementar — F3 abriu e fechou preservando a proporção de 37,1%. ShowItems passou.

## 01/01/2027 · Operações específicas

- Plano e motivo — complementar o diagnóstico genérico sem registrar conteúdo pessoal.
- Implementação — app_main.rs carrega caminhos e configuração no executor de fundo e evita substituir favoritos alterados durante a restauração. Registra a alternância do divisor. F3 passou com perfil temporário. Falta montagem remota.
- Validação — 179 testes automáticos passaram no workspace. O resultado não cobre todas as interações com hardware.
- Reversão — restaurar a cópia anterior do binário e reiniciar o aplicativo. A restauração do executável não desfaz mudanças de configuração do sistema.
- Teste de sessão com 10 mil arquivos — janela mapeada em 594 ms e quatro alternâncias de F3 persistidas em 10 a 11 ms. A medição não representa taxa de quadros.

## 01/01/2027 · Validação gráfica isolada

O documento previa grade, mas só havia lista e Recentes. Em app_main.rs adicionei a alternância Grade/Lista em diretórios, colunas conforme espaço disponível, navegação por setas e reutilização dos eventos de seleção e arraste. A escolha vale na janela atual. Em navigation.rs, corrigi a posição da rolagem ao renomear e o estado de leitura pendente. A pausa do servidor SFTP exibia Pasta vazia antes da resposta. A versão corrigida mostrou Carregando pasta e depois 320 itens. O servidor de teste era local com SSHFS somente leitura. O arraste levou o divisor de 50% a 60,876% e o clique duplo o restaurou. O inspetor suprimiu a prévia flutuante na lista e na grade. Reversão pelo binário anterior.

## 01/01/2027 · Contraste e escala · instalado

- Motivo e implementação — Alguns pares de cores tinham contraste insuficiente. Em crates/okami-theme/src/lib.rs ajustei 12 paletas compartilhadas pelos dez aplicativos. Esta revisão do aplicativo se limita à paleta compartilhada.
- Validação — 22 pares por tema atingiram 4,5:1 nos 15 temas. O teste de catálogo passou nos dez aplicativos. A verificação das cores base não cobre todas as composições com transparência.
- Reversão — Restaurar o executável de okami-before-riot-f7QLQKdH e reabrir o aplicativo.

## 01/01/2027 · Revisão de pendências · instalada

- Motivo e implementação — O teste de renovação em file_manager.rs podia ativar outro serviço durante a partida. Agora aguarda a posse do nome D-Bus. Removi o alias sem uso de theme.rs.
- Validação — A suíte passou. Em SSHFS local somente leitura com 60 ms artificiais por sentido, a janela listou 320 itens e o teclado virtual abriu a divisão por F3, confirmada na configuração temporária. Rede externa não medida.
- Reversão — Restaurar o executável do backup okami-before-riot-g7gvbrmX e reabrir o aplicativo.

## 01/01/2027 · Prioridade em apps de terceiros e FileManager1 · implementada

- Contexto e motivo — Investigação do motivo pelo qual aplicativos de terceiros não priorizavam o Tana mesmo estando configurado como padrão para `inode/directory`.
- Comportamento observado — `xdg-mime` e `gio mime` já apontam `tana.desktop` como padrão e `~/.local/share/dbus-1/services/org.freedesktop.FileManager1.service` já tem prioridade sobre Dolphin e Thunar. Contudo: (1) diálogos "Abrir arquivo / Salvar como" de apps de terceiros usam `org.freedesktop.portal.FileChooser` (`xdg-desktop-portal-gtk`), não `inode/directory`; (2) `tana.desktop` não declarava `InitialPreference` nem `x-directory/normal`, e `kiba.desktop` aparecia antes em `mimeinfo.cache`; (3) `file_manager.rs` ignorava `startup_id` em `ShowItems`/`ShowFolders`.
- Decisão e alteração — Em `crates/okami-tana/src/file_manager.rs`, propagação de `startup_id` como `XDG_ACTIVATION_TOKEN` e `DESKTOP_STARTUP_ID` ao abrir o Tana via `FileManager1`. Criado `integrations/tana.desktop` com `InitialPreference=20` e `MimeType=inode/directory;x-directory/normal;`, instalado e indexado por `integrations/install.sh`.
- Validação e limites — 34 testes unitários do `okami-tana` passaram (incluindo `file_manager::idle_renewal`). O portal `org.freedesktop.impl.portal.FileChooser` continua sob responsabilidade do `xdg-desktop-portal-gtk`.
- Reversão — Restaurar `okami` e `tana.desktop` do backup mais recente gerado pelo `integrations/install.sh`.

## 01/01/2027 · Auditoria geral (Etapa 8) · instalada

- Contexto e motivo — Atender `ShowItemProperties` em `org.freedesktop.FileManager1` e migrar `set_wallpaper` para `WmBackend`.
- Decisão e alteração — Em `crates/okami-tana/src/file_manager.rs` e `app_main.rs`, `ShowItemProperties` abre o Tana com `--inspect` (ativando `preview_mode`) + `--select`. Em `fs_ops.rs`, `apply_wallpaper` usa `okami_core::wm::default_backend().set_wallpaper(path)`.
- Validação e limites — Suíte completa do workspace aprovada (incluindo `file_manager::idle_renewal`).

## 01/01/2027 · Redimensionamento persistente de colunas e visual SSH/FTP por painel · instalada

- Contexto e motivo — Restaurar de forma permanente (com teste de regressão travando) o redimensionamento das colunas na visão lista detalhada e destacar visualmente painéis montados em SSH/SFTP ou FTP para evitar confusão entre pastas locais e remotas.
- Decisão e alteração:
  - Em `crates/okami-tana/src/config.rs`, adicionado `column_widths: HashMap<ColumnKind, f32>` persistido atomicamente em `config.json` com clamp `56..=520 px`, `reset_column_width` e `reset_all_column_widths`.
  - Em `crates/okami-tana/src/app_main.rs`, alça de 6 px (`cursor_col_resize`) na borda direita de cada cabeçalho redimensionável com `stop_propagation()` (sem conflitar com arraste de reordenação nem ordenação), duplo clique para restaurar a largura padrão, sincronização com todas as células das linhas e reset no menu de colunas.
  - Em `crates/okami-tana/src/devices.rs`, adicionados `RemoteKind`, `RemoteContext` e `detect_remote_context` (GVfs SFTP/FTP/FTPS, SSHFS e curlftpfs). Em `render_pane`, painéis remotos recebem borda de 2 px (`p.warn` para SSH/SFTP, ciano `#38bdf8` para FTP) e faixa de contexto remoto no topo do painel.
- Validação e limites — 36 testes unitários do `okami-tana` (incluindo `column_widths_persist_clamp_and_reset` e `detect_remote_context_identifies_gvfs_sftp_and_ftp`), 23 testes de integração `transfers` e ensaio `test-tana-large.sh` com 10.000 arquivos aprovados.
- Reversão — Restaurar `okami` do backup mais recente gerado pelo `integrations/install.sh`.

## 02/01/2027 · Wave 3 · Modularização inicial de `app_main.rs` · implementada e validada

- Contexto e motivo — Reduzir o monólito `crates/okami-tana/src/app_main.rs` (11.480 linhas) sem alterar comportamento nem regredir recursos críticos.
- Decisão e alteração — Extraídos `crates/okami-tana/src/ui_views.rs` (1.065 linhas), `ui_menus.rs` (1.532 linhas) e `ui_modals.rs` (1.784 linhas), reduzindo `app_main.rs` para 7.126 linhas (-4.354 linhas / -37,9%). Preservados integralmente o redimensionamento persistente de colunas (`column_widths`) e o destaque visual de sessões remotas SSH/SFTP/FTP (`detect_remote_context`).
- Validação e limites — `cargo test -p okami-tana --locked` aprovado com 0 avisos (36 unitários + 8 `batch_rename` + 23 `transfers`, 1 ignorado em `cross_volume`).
- Reversão — Restaurar `okami` do backup gerado pelo `integrations/install.sh` ou reverter o commit da Wave 3.
