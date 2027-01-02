# Reforma do Okami · 01/01/2027

## Planejamento

Manter Obi, Tana e Fumi em processos separados do sistema operacional. Cada aplicativo conserva seu ciclo de vida e pode reiniciar de forma independente. As camadas 0–3 compartilham código por crates de biblioteca. A Wave 1 estabelece os contratos comuns e corrige a bandeja. A Wave 2 integra esses recursos ao [Cho](contexto/cho.md) e ao [Obi](contexto/obi.md).

## Implementação

### Wave 1 · Bibliotecas e bandeja

- **okami-theme v2** — Cinco níveis de superfície, divisores finos (`hairline`), sombras sutis e derivação de paletas com `ThemeSpec::from_anchors`. O catálogo chega a 17 temas nativos com Letters · Washi (`washi`, claro) e Letters · Sumi (`sumi`, escuro). Os pares de cores testados atendem ao contraste WCAG AA de pelo menos 4,5:1.
- **okami-core** — A sandbox Lua 5.4 restringe `StdLib` e limita a execução a 8 MiB de memória e 200 mil instruções. `last_lua_error()` permite consultar o erro mais recente e `Event::LuaConfig` identifica eventos da configuração. O módulo `config_watch.rs` acompanha alterações com `inotify`.
- **okami-ui** — Os tokens v2 e as funções `card_shadow` e `popover_shadow` padronizam superfícies e sombras. A biblioteca GPUI em `widgets.rs` reúne dez componentes. Para títulos e listas, oferece `section_header`, `settings_group` e `settings_row`. Para controles, oferece `toggle_switch`, `segmented_group`, `segmented_item` e `value_bar`. Para navegação e avisos, oferece `tab_strip_item`, `disclosure_chevron` e `inline_banner`.
- **okami-obi** — Após a substituição do executável em disco, o Linux pode acrescentar ` (deleted)` ao destino de `/proc/self/exe`. O clique direito tentava iniciar o menu por esse caminho inválido. `resolve_okami_exe()` trata o sufixo e procura o binário instalado. Se a criação do processo falhar, a bandeja tenta abrir o menu por D-Bus.

### Wave 2 · Integração em andamento

- **okami-cho** — A reforma editorial organiza os ajustes em listas agrupadas numa coluna única centralizada. Os controles respondem à passagem do ponteiro e ao foco. Um filete Hanko identifica rascunhos. A galeria editorial apresenta os temas e a coleta de dados de `/proc` sai do caminho síncrono de `render()`.
- **okami-obi** — A integração com o observador de `okami-core` usa eventos de `inotify` para recarregar a configuração sem reiniciar a barra.

## Validação

### Wave 1 · Testes unitários concluídos

| Crate | Testes aprovados |
| --- | ---: |
| `okami-theme` | 6 |
| `okami-core` | 15 |
| `okami-obi` | 11 |

Os resultados correspondem à Wave 1. A instalação anterior da correção da bandeja está registrada no histórico do Obi.

### Wave 2 · Validação final concluída (compilação e testes automatizados)

- [x] `cargo test --workspace --locked` aprovado em todos os 13 crates (0 falhas; 0 avisos após ajuste `#[cfg(test)]` em `crates/okami-cho/src/board.rs`).
- [x] `cargo build --release --locked` concluído sem avisos; instalado via `integrations/install.sh` (backup preservado em `okami-before-riot-cRoIKbIv`) com conferência binária `cmp -s`.
- [x] `integrations/test-themes.sh` aprovado sobre os **17 temas** (incluindo `washi` e `sumi`) e **10 aplicativos** no executável de produção.
- [x] Processo `obi` reiniciado na sessão via `systemd-run --user` (hot-reload `inotify` e correção do clique direito ativos).
- [ ] Conferência visual humana no **Cho** (galeria editorial, `Letters · Washi / Sumi`, listas agrupadas e escalas 100%–200%) e no **Obi** (troca de tema ao vivo e clique direito na bandeja).

### Wave 3 · Desmonolitização, crate `okami-fumi` e CI (02/01/2027)

- **okami-fumi** — Extraído de `crates/okami-bin/src/{fumi,autosave,note_files}.rs` para a crate dedicada `crates/okami-fumi/` (13 testes aprovados, 0 avisos); `okami-bin` reduzido a despachante multicall puro.
- **okami-myaku** — `app_main.rs` reduzido de **4.131 → 1.708 linhas (-59%)** com extração de `src/app_main/{charts,process_table,tabs}.rs` (23 testes aprovados, 0 avisos).
- **okami-tana** — `app_main.rs` reduzido de **11.480 → 7.126 linhas (-37,9%)** com extração de `src/{ui_views,ui_menus,ui_modals}.rs` (67 testes aprovados: 36 unitários + 8 `batch_rename` + 23 `transfers`, 0 avisos; preservados redimensionamento de colunas e destaque SSH/SFTP/FTP).
- **CI** — Adicionado workflow `.github/workflows/ci.yml` executando `cargo test --workspace --locked` e `cargo check --workspace --locked`.

### Wave 4 · Refino visual completo, limpeza de legado e Remap de Atalhos (02/01/2027)

- **okami-obi** — Cápsula de áudio simplificada para **somente 1 glifo de ícone** (`format_audio_capsule`), mantendo scroll ±volume, clique direito (mute) e clique esquerdo (Koma Volumes), travado pelo teste `audio_capsule_shows_only_icon`.
- **okami-tana** — Corrigido redimensionamento de colunas na lista detalhada: alça isolada fora do `.on_drag`/`.on_click`, posicionada na borda esquerda das colunas após `Name` com sentido `-dx` (`apply_column_resize_delta`), clamp pela largura disponível do painel e teste `column_resize_follows_pointer_both_sides_of_name_and_clamps`.
- **okami-koma** — Popup de Volumes reconstruído: superfície quase opaca (`POPUP_BG_ALPHA = 0.96`) com borda real do tema (zero vazamento no tema claro `Letters · Washi`), itens compactos (~52px) com slider contínuo fino + controles discretos `24–26px`, abas compactas (`32px`), altura dinâmica `preferred_volumes_height` sem corte no último item, e 2 novos testes anti-regressão.
- **okami-mado** — Pins superiores exibem ícone real ou inicial do app (eliminando engrenagens `󰒓` duplicadas), erros de lançamento mantêm a janela aberta com feedback no rodapé, modo `Organizar` mantido compacto em `520px` (removido o código legado de expansão para `948px` e grade de 4 colunas).
- **okami-cho** — Reconstruídos todos os painéis legados de `app_main.rs` e `board.rs`:
  - **Mixer:** removida a barra antiga de `40 px` (blocão vermelho) → slider fino `6px`, botões centrados `26px`, chips de saída em `p.selected`.
  - **PipeWire:** buffer em `segmented_group`; perfis de placa recolhidos por padrão em linha única com radio `●`/`○` ao expandir.
  - **Saída / Entrada:** botões delimitados com superfície, borda e badge `✓ Padrão`.
  - **Monitores:** resoluções recolhidas por padrão (`expanded_monitors` vazio), expandindo sob demanda via `Outras resoluções (N) ▾`.
  - **Pacotes:** filtros em `segmented_group` + paginação horizontal compacta `[ ‹ Anterior ] · N / M · [ Próxima › ]`.
  - **Tailscale:** lista limpa de nós online/offline + flags CLI recolhidas em `Opções avançadas (CLI) ▾`.
  - **Atalhos + Teclado Virtual (`shortcuts.rs`):** catálogo gerenciado em `okami_shortcuts.lua` (bloco `-- okami:shortcuts:begin/end` preservando Lua pessoal), atalho nativo `SUPER + SHIFT + K` para o teclado virtual (`cho --keyboard`), captura interativa de teclas com detecção de conflitos, restauração individual/global e recarga automática do Hyprland.

### Wave 5 · Identidade Okami, Som Washi, Wave no Obi, Miru Crop e Tana `.zip` nativo (02/01/2027)

- **okami-theme** — Catálogo enxugado de 17 para os **10 temas oficiais** selecionados (`Letters · Washi`, `Letters · Sumi`, `Catppuccin Latte`, `Catppuccin Mocha`, `Tokyo Night`, `Gruvbox`, `Nord`, `Rosé Pine`, `Kanagawa`, `Dracula`), todos validados em WCAG ≥ 4,5:1, com migração automática dos IDs aposentados (`test-themes.sh` atualizado para 10 temas).
- **okami-core** — Criados `appearance.rs` (`SurfaceAppearance`: opacidade `80..=100%`, blur, som de apps, piso de legibilidade `0.94` claro / `0.82` escuro) e `sound.rs` (síntese em Rust puro do micro-som de papel washi ~96 ms, cache atômico em WAV e disparo detached via `pw-play --media-role=event`).
- **okami-bin / okami-ui** — `okami-bin` dispara `play_paper_sfx(false)` na abertura de apps interativos (nunca em daemons); `okami-ui::translucent_bg`/`translucent_surface` respeitam `effective_alpha`.
- **okami-koma** — Popup de Volumes ainda mais fino e minimalista: grupos sem caixas/bordas duplas (divisores `hairline`), cabeçalho *ghost*, sliders `3px` com thumb `8px` + `on_scroll` ±5%, botões `−`/`+` *ghost* e opacidade `0.98` claro / `0.95` escuro.
- **okami-obi** — Detecção orientada a eventos (`pactl subscribe` + `Corked: no`/`Mute: no`, ignorando `media.role = "event"`) com **4 barrinhas de waveform animadas em `p.accent`** durante reprodução de música/áudio e cancelamento imediato da task ao pausar/mutar (0,00% CPU em repouso).
- **okami-cho** — Controles de **Opacidade das superfícies**, **Desfoque (Blur)** e **Som ao abrir apps (com botão Testar)** na aba Aparência; **Hero Card estilo `fastfetch` com emblema de lobo Okami (狼)**, paleta de swatches do tema ativo e botão `Copiar` na aba Informações.
- **okami-miru** — Ferramenta interativa de **Recortar (`Crop`, atalho `C`)** com overlay de seleção, dimensões em px, `Enter` aplica (`image::imageops::crop_imm`), `Esc` cancela e `Ctrl+Z` restaura snapshot anterior.
- **okami-tana** — Navegação nativa somente-leitura dentro de `.zip` (`archive_browser.rs` + `zip_ui.rs`, leitor do Central Directory em Rust puro sem novas dependências, proteção contra `..`/caminhos absolutos, `Extrair aqui`) + **popup animado de conclusão (3,5 s)** ao zipar ou extrair.
