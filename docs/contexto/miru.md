# Miru · Histórico de contexto

## 31/12/2026 · Planejamento

Verificar integração com os novos temas e diagnóstico compartilhado.

Referência no [plano da suíte](../plano-okami.md). Registro inicial de contexto. Sem alteração funcional ou teste nesta etapa.

## 31/12/2026 · Validação de dependência compartilhada

O Miru inclui diretamente fs_ops.rs do Tana. A revisão das transferências e lixeira está no [histórico do Tana](tana.md). cargo test -p okami-miru --locked passou com 19 testes. Nenhuma alteração de interface ou instalação. A reversão acompanha o módulo compartilhado.

## 31/12/2026 · Diagnóstico técnico compartilhado

O despacho em okami-bin inicializa okami-core/src/diagnostics.rs para miru. A fila limitada registra início, encerramento normal, panic e erros da gravação atômica compartilhada. O arquivo miru.log gira em 2 MiB com uma cópia. O formato aceita eventos tipados e errno, sem texto livre. A gravação atômica agora cria o temporário de forma exclusiva e sincroniza a pasta após publicar.

Validação com cargo test --workspace --locked e compilação de desenvolvimento. Testes de rotação, permissões, link simbólico e remoção do conteúdo de panic passaram. A fila pode perder eventos se saturar ou se o processo for interrompido. Sem instalação. Para reverter a coleta, retirar a inicialização no despacho e revisar os pontos de registro no núcleo.

## 31/12/2026 · Catálogo de 15 temas · implementado

A revisão visual compartilhada em okami-theme/src/lib.rs mantém ACID e Riot renovados e substitui os demais temas internos. O carregador em okami-core/src/lua_config.rs preserva IDs pessoais e traduz escolhas antigas. O primeiro salvamento sobre preferências existentes guarda overrides.pre-15.lua para restauração.

O teste catalog_contrast_and_resolution verificou os 15 IDs neste aplicativo e contraste mínimo de 4,5 para os pares de texto e fundo avaliados. A inspeção visual de todas as combinações de escala e tema continua pendente.

## 31/12/2026 · Identificação no Linux

O executável multicall podia aparecer com o nome genérico ao receber o aplicativo como argumento. O despacho compartilhado em okami-bin/src/main.rs grava o identificador do app no comm da thread principal antes de iniciar os serviços. A interface do Suzu e o serviço de arquivos do Tana têm nomes próprios. Threads de bibliotecas podem manter nomes internos. A suíte passou em 171 testes e a consulta de processos confirmou suzu e suzu-ui em sessão isolada. Reverter pelo backup do executável e reabrir os aplicativos.

## 31/12/2026 · Visualização, captura e anotação

**Planejamento** — Separar os comandos que disputavam espaço em uma linha e preservar as ferramentas e os atalhos.

**Implementação** — Em app_main.rs o cabeçalho reúne arquivo e navegação. Uma barra reúne abertura, captura, zoom e edição. A anotação mantém os controles próprios. O fundo opaco evita interferência da janela atrás da imagem. Abrir imagem e Ctrl+O usam o seletor do GPUI. Somente uma captura nova entra no modo que pode salvar sobre a própria captura. Anotar um arquivo existente permite salvar uma cópia.

**Validação** — Suíte de 172 testes aprovada, incluindo os argumentos de anotação, a geometria e os desenhos. Conferência visual em janela 1080 × 720. Capturas integral e regional testadas com grim e slurp simulados, dois PNG conferidos e área de transferência preservada. Falta verificar o seletor interativo em outras sessões. Para reverter, restaurar o executável anterior.


## 01/01/2027 · Revisão das pendências e diagnóstico compartilhado

- Plano e motivo — verificar perda de eventos no encerramento e comportamento sem espaço em disco nos dez aplicativos.
- Implementação — okami-core/src/diagnostics.rs separa a escrita e inclui eventos de rota e perfil do Cho sem nomes de dispositivos ou credenciais.
- Validação — cinco processos encerraram com registros de início e fim. A escrita em /dev/full devolveu ENOSPC. O teste cobre a escrita sem encher o disco da sessão.
- Reversão — restaurar o executável anterior do backup de instalação e reiniciar o aplicativo.
- Teste complementar — captura real de região 32 × 32 via grim com geometria fornecida e cópia isolada. Os bytes enviados coincidiram com o arquivo salvo.

## 01/01/2027 · Operações específicas

- Plano e motivo — complementar o diagnóstico genérico sem registrar conteúdo pessoal.
- Implementação — settings.rs registra o resultado da captura sem caminho ou imagem.
- Validação — 179 testes automáticos passaram no workspace. O resultado não cobre todas as interações com hardware.
- Reversão — restaurar a cópia anterior do binário e reiniciar o aplicativo. A restauração do executável não desfaz mudanças de configuração do sistema.

## 01/01/2027 · Validação gráfica isolada

O seletor slurp, o grim e a área de transferência Wayland em sessão isolada produziram um PNG de 301 × 201. A leitura por wl-paste foi idêntica ao arquivo salvo.

## 01/01/2027 · Contraste e escala · instalado

- Motivo e implementação — Alguns pares de cores tinham contraste insuficiente. Em crates/okami-theme/src/lib.rs ajustei 12 paletas compartilhadas pelos dez aplicativos. Esta revisão do aplicativo se limita à paleta compartilhada.
- Validação — 22 pares por tema atingiram 4,5:1 nos 15 temas. O teste de catálogo passou nos dez aplicativos. A verificação das cores base não cobre todas as composições com transparência.
- Reversão — Restaurar o executável de okami-before-riot-f7QLQKdH e reabrir o aplicativo.

## 01/01/2027 · Primeira etapa Neon · instalada

- Motivo e implementação — A abertura bloqueava a interface e não aplicava orientação. Em app_main.rs a tarefa é substituída ao navegar. Em canvas_ops.rs o decodificador limita alocação a 256 MiB e a imagem a 32 Mi pixels, aplicando orientação EXIF.
- Validação e limites — 23 testes passaram, incluindo oito orientações JPEG, PNM truncado e dimensões excessivas. Em Sway privado confirmei a troca de imagem com setas. O limite não cobre todas as cópias na composição de anotações.
- Reversão — Restaurar o binário compartilhado do backup okami-before-riot-PG8mlaat e reiniciar o aplicativo afetado.

## 01/01/2027 · Quarta etapa Neon · implementada e validada em testes

- Contexto e motivo — Eliminar acoplamento de caminho relativo entre `okami-miru` e `okami-tana` (`#[path = "../../okami-tana/src/fs_ops.rs"]`) e validar censura destrutiva + exportação atômica.
- Decisão e alteração — Criado `crates/okami-miru/src/trash.rs` com movimentação XDG Trash Spec preservando symlinks; removida a diretiva `#[path]` de `crates/okami-miru/src/lib.rs`; adicionado teste de censura pixelate destrutiva e exportação atômica PNG/JPEG/WebP em `crates/okami-miru/src/canvas_ops.rs`.
- Validação e limites — 11 testes unitários do `okami-miru` passaram (incluindo `trash_link_roundtrip` e `pixelate_censor_destroys_pixels_and_exports_atomically`). Pré-carregamento LRU `±1` e pilha Redo permanecem para etapa seguinte.
- Reversão — Restaurar `okami` do backup mais recente gerado pelo `integrations/install.sh`.

## 01/01/2027 · Sexta etapa Neon · implementada e validada em testes

- Contexto e motivo — Validar que a pilha Undo/Redo restaura exatamente os pixels renderizados da imagem anotada.
- Decisão e alteração — Adicionado teste `undo_redo_stack_restores_exact_rendered_state` em `crates/okami-miru/src/canvas_ops.rs`.
- Validação e limites — 12 testes unitários do `okami-miru` passaram na suíte completa do workspace.
- Reversão — Restaurar `okami` do backup mais recente gerado pelo `integrations/install.sh`.

## 01/01/2027 · Sétima etapa Neon · cache LRU ±1 · instalada e validada

- Contexto e motivo — Manter no máximo `±1` vizinho decodificado na navegação de pasta, liberando imediatamente imagens antigas.
- Decisão e alteração — Em `crates/okami-miru/src/canvas_ops.rs` e `app_main.rs`, implementado e integrado `NeighborCache` com `retain_window`.
- Validação e limites — 13 testes unitários do `okami-miru` passaram (incluindo `neighbor_cache_retains_only_plus_minus_one_window`).
- Reversão — Restaurar `okami` do backup `okami-before-riot-jIL8buMy`.

## 01/01/2027 · Auditoria geral (Etapa 8) · instalada

- Contexto e motivo — Migrar `set_wallpaper` de chamada direta `hyprctl` para `WmBackend` e auditar `copy_png_to_clipboard`.
- Decisão e alteração — Em `crates/okami-miru/src/canvas_ops.rs`, `apply_as_wallpaper` passou a usar `okami_core::wm::default_backend().set_wallpaper(path)`. Confirmado que `wl-copy` já utiliza espera limitada (`try_wait` + deadline).
- Validação e limites — Suíte completa do workspace aprovada.
