# Tana | Registro compartilhado de engenharia

**Data de corte** 31/12/2026 · **Suíte** Okami, anteriormente Manga · **Plataforma** Linux · **Idioma** pt-BR  
**Revisão local consultada** `b14c464ca607ffa8f5858b5b0e2f56531017d5af` · **Pacote** `okami-tana` 0.3.0 · **Licença declarada pelo workspace** MIT

## Pedido para a IA revisora

Faça uma revisão independente do Tana, priorizando perda de dados, reversibilidade, comportamento sob falhas, desempenho e experiência de uso. Primeiro entregue o diagnóstico, sem alterar arquivos. Para cada achado indique gravidade, evidência, arquivo e função, reprodução com dados descartáveis, resultado esperado, correção mínima e teste de regressão. Separe defeitos demonstrados, riscos teóricos e propostas de produto. Se recebeu somente este Markdown, indique o que precisa consultar antes de concluir. Não presuma acesso ao repositório.

## 1. Escopo e confiabilidade

Este documento reconstrói o desenvolvimento a partir da conversa técnica, do primeiro repositório independente, do Git da suíte, dos fontes e do último log de testes disponível. Não é uma transcrição completa de commits ou de mensagens de erro. As etapas anteriores à importação da suíte não têm um commit individual para cada correção. A cronologia abaixo usa marcos relativos para evitar atribuir datas imprecisas.

- **Histórico** significa que a ocorrência, correção ou medição foi registrada durante o desenvolvimento.
- **Código** indica comportamento observado na revisão indicada. Uma leitura estática não garante o comportamento em todos os dispositivos.
- **Teste** indica resultado do log anterior. Não houve nova execução de benchmarks ou de testes na preparação deste relatório.
- **Em aberto** indica uma limitação conhecida ou uma verificação ainda necessária.

## 2. Produto e ambiente

O Tana é o gerenciador gráfico de arquivos do Okami. O objetivo é oferecer navegação rápida, operações recuperáveis, prévia, gerenciamento de discos, favoritos locais e remotos e integração com aplicativos Linux. As decisões recentes priorizam distribuição para outros usuários, sem exigir caminhos, nomes de máquinas ou atalhos pessoais.

O workspace usa Rust 2024, GPUI 0.3.0 com suporte a Wayland e X11 e configuração compartilhada da suíte com Lua 5.4 via mlua. O manifesto do Tana depende diretamente de GPUI, gpui_platform, libc, url, zbus, smol, okami-core, okami-theme e okami-ui. Lua integra a suíte. Não há dependência direta de mlua no manifesto do Tana. A sessão usada no desenvolvimento foi Hyprland. A compatibilidade com outros ambientes precisa de testes próprios.

O executável unificado é `okami`. O Tana pode ser chamado por `okami tana` ou pelo atalho executável `tana`. Cho gerencia preferências e associações. Mado lança aplicativos e pesquisa arquivos. Koma oferece atalhos de discos e servidor. Miru abre a pasta de capturas. Tana e Myaku mantêm fundo opaco. O Tana acompanha o tema compartilhado.

## 3. Linha do tempo

| Marco | Trabalho registrado |
|---|---|
| Tana independente, commit `28cafbe` | Versão 0.1.0 já tinha interface GPUI, configuração, dispositivos, ferramentas de disco, operações de arquivos e tema. |
| Primeira auditoria com apoio do Gemini Neon | Reprodução da falha da lixeira. Ajustes nas transferências, na listagem, no desfazer e no cancelamento. Ensaios com 30.001 arquivos, permissões restritas e dois formatos de compactação. |
| Segunda auditoria | Links quebrados, resíduos após interrupção, histórico de lotes parciais, recuperação do Ctrl+Z e consultas de armazenamento em segundo plano. |
| Comparação com Thunar e Yazi | Busca progressiva, monitoramento local, renomeação em lote e separação de módulos. As medições abaixo comparam versões do próprio Tana. |
| Integração de rede | Favoritos SSH e identificação de destinos locais e Tailscale. Tratamento de caminhos SFTP montados via GVfs. Sem endereços ou credenciais neste registro. |
| Avaliação do HoundFM, incluindo v3 | Referência para separar lógica testável, reduzir alocações, preservar horários e verificar conteúdo copiado entre volumes. A autoria linha a linha exige comparação dos fontes originais. |
| Integração ao Okami | Binário compartilhado, prévia, edição UTF-8 no F2, colunas móveis, persistência de preferências e revisão de atalhos duplicados no Koma. |
| `9f77926` | Importação do workspace antes da rodada Riot. Não corresponde ao nascimento do Tana. |
| `cfa3402` | Integração FileManager1, seleção via linha de comando e ajustes da suíte. |
| `b14c464` | Última revisão consultada. A rodada alterou Cho, Obi, Fumi e Mado. Não houve alterações diretas em okami-tana nesse commit. |

## 4. Registro de falhas e decisões

Os identificadores abaixo são locais a este documento. A prioridade é uma avaliação para orientar a revisão.

| ID | Prioridade | Sintoma ou dificuldade | Tratamento e evidência |
|---|---|---|---|
| T01 | Crítica | Ao falhar a exclusão na lixeira, o app indicava sucesso e perdia dados de restauração. | Reproduzido com permissões restritas. Correção histórica e teste de preservação das informações. |
| T02 | Crítica | Mover entre sistemas de arquivos exige copiar e remover em operações separadas. | Área temporária, validação e publicação antes de remover a origem. Código e testes. |
| T03 | Crítica | Colisão de nomes e criação por link simbólico quebrado. | Proteção contra sobrescrita e recusa do link no cenário testado. |
| T04 | Alta | Cópia interrompida deixava resíduos. | Limpeza de temporários testada em interrupção controlada. Queda de energia permanece em aberto. |
| T05 | Alta | Lotes parcialmente concluídos perdiam o histórico do que já tinha sido movido. | Preservação de itens concluídos e comunicação do erro. Teste de integração. |
| T06 | Alta | Falha de Ctrl+Z impedia repetir o desfazer. | Itens pendentes mantidos para nova tentativa, inclusive lixeira e criação. Testes de integração. |
| T07 | Alta | Listagem, desfazer e consultas de armazenamento travavam a janela. | Trabalho em segundo plano segundo o histórico. Medir tempo de resposta gráfico sob carga. |
| T08 | Alta | Pesquisa retornava até 400 resultados e omitia arquivos profundos. | Busca recursiva progressiva, testes de profundidade e de limite anterior. |
| T09 | Média | Busca obsoleta e contagem inicial continuavam consumindo recursos. | Cancelamento periódico e publicação em lotes de 256, conforme histórico. |
| T10 | Média | Mudanças externas não apareciam na pasta aberta. | Monitoramento local via inotify e teste de alteração externa. Validar volumes remotos separadamente. |
| T11 | Média | F2 não permitia mover o cursor pelas setas. | Edição por caracteres UTF-8, Home, End, Ctrl+setas, Backspace e Delete. Testes com acentos. |
| T12 | Média | Colunas rígidas e falta de prévia dedicada. | Prévia e reordenação de Nome, Tipo, Tamanho e Modificado por arraste ou botões. Ordem salva atomicamente. |
| T13 | Média | Atalhos de servidor e discos duplicados ou inoperantes. | Simplificação no Koma. A origem da redundância ficava fora do Tana. |
| T14 | Alta | Abrir pasta ou mostrar download acionava Thunar ou Yazi mesmo após escolher Tana. | Integração D-Bus parcial. Ainda requer validação por aplicativo, portal e sessão. |
| T15 | Média | Alocações repetidas em ordenação, filtros e classificação. | Comparação otimizada para ASCII com alternativa Unicode e redução de temporários. Histórico e testes funcionais. |

## 5. O que foi criado e o que foi reaproveitado

O primeiro repositório continha seis arquivos principais em src. A versão integrada contém treze. A existência de um arquivo novo demonstra a criação de um módulo, mas parte do código pode ter sido extraída do antigo main.rs. Não há base para reivindicar autoria integral de cada algoritmo.

Todos os caminhos desta tabela são relativos a `crates/okami-tana/src/`.

| Arquivo | Responsabilidade e origem |
|---|---|
| app_main.rs | Interface, estado, eventos, prévia e comandos. Evolução do main.rs original. |
| config.rs | Preferências, favoritos, colunas e persistência. Preexistente e ampliado. |
| devices.rs | Discos, volumes e interpretação de dados de dispositivos e montagens. Preexistente. |
| disk_tools.rs | Ferramentas de armazenamento. Preexistente. |
| fs_ops.rs | Cópia, movimentação, lixeira, desfazer, metadados e verificações. Preexistente e ampliado. |
| theme.rs | Integração visual. Preexistente. |
| batch_rename.rs | Novo módulo de prévia, numeração, conflitos, execução e reversão de renomeações em lote. |
| search.rs | Busca extraída e ampliada, incluída por fs_ops.rs. |
| navigation.rs | Navegação separada da interface principal, incluída por app_main.rs. |
| watch.rs | Novo módulo de monitoramento de alterações externas. |
| text_input.rs | Utilitários próprios de cursor e edição UTF-8. |
| file_manager.rs | Novo serviço D-Bus para pedidos de aplicativos externos. |
| lib.rs | Organização do crate e ponto de entrada compartilhado. |

GPUI, Linux, inotify, D-Bus, GVfs, SSH e Tailscale são tecnologias externas. O trabalho próprio envolve a interface, as regras de operação, a integração e os testes. A biblioteca atual ainda declara GPUI como dependência. Separar lógica testável não equivale a distribuir um núcleo totalmente independente do framework.

## 6. Fluxos que merecem revisão detalhada

### Movimentação entre volumes

Em `fs_ops.rs`, a função `move_new` tenta primeiro `rename_new`. Somente o erro EXDEV aciona o fluxo entre sistemas de arquivos.

1. Cria uma área temporária no destino e copia itens com registros individuais.
2. Verifica cancelamento e se os metadados registrados da origem continuam compatíveis.
3. Para arquivos com hash, valida tamanho e conteúdo copiado. Para links, compara o destino do link.
4. Publica o item com rename_new e limpa a área temporária.
5. Remove individualmente os itens registrados na origem. Diretórios usam remove_dir para evitar apagar recursivamente arquivos recém-criados.
6. Se uma remoção falhar, pode existir uma cópia concluída no destino e parte da árvore original. Conferir como a interface apresenta esse estado e como o desfazer reage.

O histórico registra FNV-1a de 64 bits para detectar corrupção acidental e preservação de atime e mtime. Não há garantia de autenticidade criptográfica, preservação de todas as ACLs, atributos estendidos ou recuperação após falha de energia. Não tratar a operação completa como transação atômica entre discos.

### Integração com aplicativos externos

O serviço usa o nome `org.freedesktop.FileManager1` e o caminho `/org/freedesktop/FileManager1`. ShowFolders abre diretórios. ShowItems agrupa itens por diretório e inicia o Tana com `--select`. Aceita URLs file locais e rejeita esquemas incompatíveis. ShowItemProperties retorna NotSupported.

**Precisão importante:** o código consultado espera 30 segundos após estabelecer a conexão. Não há reinício visível do temporizador a cada chamada. Testar uma solicitação perto do encerramento. O instalador condiciona a criação do serviço à associação de inode/directory com tana.desktop e à ausência de um arquivo de serviço no destino. Verificar também serviços concorrentes e mudanças posteriores do aplicativo padrão.

O ensaio isolado anterior registrou ShowItems OK com um nome contendo acentos e espaços. Também houve avisos de conexão ao barramento e de processo ausente durante o encerramento. O teste conferiu argumentos do processo filho. A seleção visual e o funcionamento de todos os aplicativos externos continuam sem comprovação.

### Renomeação, edição e busca

Revisar colisões, trocas A ↔ B, cadeias, arquivos ocultos, links e falha durante reversão. O cursor opera sobre caracteres UTF-8. Testar também acentos combinados e emojis compostos. Para pesquisa, conferir cancelamento rápido, diretórios sem acesso, limites de memória, resultados obsoletos e comportamento de links. Monitoramento local não implica atualização automática de toda montagem remota.

## 7. Desempenho histórico

Mediana de 11 execuções de listagem sem renderização gráfica. O histórico não fornece imagem reproduzível do sistema, estado de cache, dispersão ou dados brutos completos.

| Arquivos | Antes | Depois | Redução do tempo |
|---:|---:|---:|---:|
| 100 | 0,32 ms | 0,18 ms | 43,8% |
| 1.000 | 3,00 ms | 1,91 ms | 36,3% |
| 10.000 | 33,48 ms | 22,97 ms | 31,4% |

Em busca, os conjuntos de 100, 1.000 e 10.000 arquivos retornavam 100, 400 e 400 itens. Após a revisão retornaram 100, 1.000 e 10.000. Um arquivo no sétimo nível passou a ser encontrado. O ensaio separado com 30.001 arquivos não fornece tempo comparável. Não extrapolar esses números para abertura gráfica, consumo de RAM ou superioridade sobre outros gerenciadores.

## 8. Testes e reprodução

O histórico cita 11 testes iniciais, 15 de núcleo, 38 em uma rodada de otimização e 44 na rodada de prévia e colunas. O escopo variou. A última execução do workspace registrou 125 resultados aprovados na suíte, dos quais 45 pertencem aos três alvos principais do Tana.

| Alvo | Aprovados | Falhas |
|---|---:|---:|
| Biblioteca | 21 | 0 |
| tests/batch_rename.rs | 7 | 0 |
| tests/transfers.rs | 17 | 0 |

Os 21 anteriormente comunicados cobriam só a biblioteca. Há testes internos de fs_ops repetidos sob o nome ops no alvo de transferências. Assim, 45 execuções não significam 45 cenários únicos. As execuções auxiliares filtradas de subprocessos não foram somadas novamente.

Na raiz do workspace, em ambiente de desenvolvimento com dependências instaladas, executar:

```sh
cargo test -p okami-tana -- --test-threads=1
cargo test -p okami-tana --test transfers -- --test-threads=1
cargo test -p okami-tana --test batch_rename -- --test-threads=1
cargo build --release
bash integrations/test-files.sh "${CARGO_TARGET_DIR:-target}/release/okami"
```

Os dois comandos com --test repetem subconjuntos para diagnóstico. O último ensaio inicia uma sessão D-Bus isolada e pode abrir uma janela. Para testes de falha use diretórios temporários, uma conta descartável e volumes de teste. Não use arquivos pessoais, servidores reais ou dispositivos de produção.

## 9. Prioridades sugeridas para a próxima revisão

1. **Dados** — simular falta de espaço, perda do dispositivo, origem alterada durante a transferência, encerramento abrupto e falha depois de publicar o destino. Registrar o estado de cada arquivo, do histórico e dos temporários.
2. **Recuperação** — testar lotes parcialmente concluídos, nomes em conflito durante restauração, falha ao desfazer e nova tentativa. Verificar se a interface explica o que já foi aplicado.
3. **Integração** — comparar abertura por MIME, FileManager1, portal, navegador e comando explícito. Testar mudanças de aplicativo padrão, múltiplas pastas e ShowItemProperties.
4. **Escala** — medir com 10 mil, 100 mil e 1 milhão de entradas. Separar cache frio e quente, tempo até primeira linha, conclusão, p95, pico de RAM, CPU em repouso e latência de cancelamento.
5. **Interface** — testar F2, teclado, prévia, arraste de colunas, fontes ampliadas, temas claros e escuros e arquivos com nomes inválidos em UTF-8.
6. **Arquitetura** — avaliar se extrair uma biblioteca okami-fs reduziria dependências e permitiria reutilização por Mado, Fumi e Koma. É uma proposta, não um módulo já entregue.

## 10. Materiais para uma auditoria com código

Solicitar Cargo.toml, Cargo.lock, crates/okami-tana incluindo tests, crates/okami-bin, okami-core, okami-ui, okami-theme e os scripts integrations/install.sh e integrations/test-files.sh. Para investigar associações, incluir também o código relevante do Cho. Não compartilhar perfis pessoais, chaves, endereços privados, favoritos reais ou logs com dados de usuários.

## Apêndice A — testes registrados

Nomes extraídos do log da última execução, agrupados por alvo, sem repetir os subprocessos filtrados.

### Biblioteca

- `app_main::tests::cli_arg_supports_symlink_and_multicall`
- `config::tests::column_kind_key_roundtrip`
- `config::tests::column_order_move_and_shift_keep_all_columns`
- `config::tests::column_order_reorder_and_atomic_serialize_deserialize_roundtrip`
- `config::tests::extract_json_str_preserves_multibyte_utf8_and_nerd_icons`
- `config::tests::icon_for_favorite_path_matches_pt_and_en`
- `config::tests::ssh_bookmark_detects_tailscale_lan_and_command`
- `devices::tests::parse_gvfs_sftp_path_formats_bookmark_cleanly`
- `devices::tests::parse_lsblk_pairs_decodes_hex_escapes`
- `file_manager::local_uris`
- `fs_ops::tests::arch_and_package_detectors_match_extensions`
- `fs_ops::tests::format_permissions_renders_unix_mode_bits`
- `fs_ops::tests::format_size_scales_cleanly`
- `fs_ops::transfer_regressions::cancelled_search_yields_no_rows`
- `fs_ops::transfer_regressions::copy_preserves_timestamps_and_verify_integrity_detects_corruption`
- `fs_ops::transfer_regressions::no_clobber_and_no_partial_sizes`
- `fs_ops::transfer_regressions::zero_alloc_ci_compare_and_contains_handle_ascii_and_utf8`
- `text_input::tests::backspace_and_delete_with_utf8_chars`
- `text_input::tests::ctrl_word_navigation_handles_utf8_and_separators`
- `text_input::tests::insert_move_and_caret_with_utf8_accents`
- `watch::tests::external_changes`

### Renomeação em lote

- `batch_rename_form_cursor_navigation_editing_and_utf8`
- `chain_and_swap_renames_execute_and_undo_atomically`
- `collision_detection_catches_duplicates_existing_files_symlinks_invalid_and_nested`
- `numbering_mode_supports_start_step_padding_and_single_pass_tokens`
- `replace_mode_preserves_extension_and_case_options`
- `split_stem_ext_handles_files_dotfiles_and_dirs`
- `undo_blocks_overwrite_and_phase2_race_rolls_back_cleanly`

### Transferências

- `create_empty_file_rejects_broken_symlink`
- `cross_device_copy_preserves_links_and_aborts_on_failure`
- `interrupted_copy_leaves_no_staging_or_partial_residue`
- `measure_tree_respects_cancellation`
- `ops::tests::arch_and_package_detectors_match_extensions`
- `ops::tests::format_permissions_renders_unix_mode_bits`
- `ops::tests::format_size_scales_cleanly`
- `ops::transfer_regressions::cancelled_search_yields_no_rows`
- `ops::transfer_regressions::copy_preserves_timestamps_and_verify_integrity_detects_corruption`
- `ops::transfer_regressions::no_clobber_and_no_partial_sizes`
- `ops::transfer_regressions::zero_alloc_ci_compare_and_contains_handle_ascii_and_utf8`
- `partial_batch_transfers_keep_completed_history_and_report_error`
- `search_crosses_previous_directory_limit`
- `search_finds_all_and_deep_matches_without_following_links`
- `trash_failure_keeps_restore_information`
- `undo_preserves_pending_items_on_failure`
- `undo_trash_and_created_preserve_pending_on_failure`
