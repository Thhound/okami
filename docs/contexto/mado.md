# Mado · Histórico de contexto

## 31/12/2026 · Planejamento

A referência visual indica Moldura para lançador e sessão.

Referência no [plano da suíte](../plano-okami.md). Registro inicial de contexto. Sem alteração funcional ou teste nesta etapa.

## 31/12/2026 · Diagnóstico técnico compartilhado

O despacho em okami-bin inicializa okami-core/src/diagnostics.rs para mado. A fila limitada registra início, encerramento normal, panic e erros da gravação atômica compartilhada. O arquivo mado.log gira em 2 MiB com uma cópia. O formato aceita eventos tipados e errno, sem texto livre. A gravação atômica agora cria o temporário de forma exclusiva e sincroniza a pasta após publicar.

Validação com cargo test --workspace --locked e compilação de desenvolvimento. Testes de rotação, permissões, link simbólico e remoção do conteúdo de panic passaram. A fila pode perder eventos se saturar ou se o processo for interrompido. Sem instalação. Para reverter a coleta, retirar a inicialização no despacho e revisar os pontos de registro no núcleo.

## 31/12/2026 · Catálogo de 15 temas · implementado

A revisão visual compartilhada em okami-theme/src/lib.rs mantém ACID e Riot renovados e substitui os demais temas internos. O carregador em okami-core/src/lua_config.rs preserva IDs pessoais e traduz escolhas antigas. O primeiro salvamento sobre preferências existentes guarda overrides.pre-15.lua para restauração.

A janela em app_main.rs passou a agrupar os resultados em uma moldura com seleção e contagem no rodapé.

O teste catalog_contrast_and_resolution verificou os 15 IDs neste aplicativo e contraste mínimo de 4,5 para os pares de texto e fundo avaliados. A inspeção visual de todas as combinações de escala e tema continua pendente.

## 31/12/2026 · Revisão de interface GPUI · implementada

A regra de janela alargava o lançador. app_main.rs aplica a largura após o mapeamento e reúne favoritos, categorias e resultados em uma coluna. Organizar preserva a edição em colunas. A abertura compacta foi conferida no Wayland.

A suíte compartilhada passou em 167 testes. Ainda falta conferir todas as escalas. Para reverter a interface, restaurar o executável anterior do backup da instalação.

## 31/12/2026 · Revisão após conferência da sessão

A regra de janela do Hyprland abria em 920 × 520 e o lançador reduzia a largura após 180 ms. Removido esse temporizador em app_main.rs e alinhada a regra Lua local ao tamanho de 520 × 580. Organizar continua alterando a largura por comando explícito. Criada entrada local de Selene em applications, validada e aberta com gtk-launch.

A suíte passou em 170 testes. O backup da instalação anterior permite restaurar o executável. Para o Mado também há cópia da regra Lua na pasta de organização dos projetos.

## 31/12/2026 · Identificação no Linux

O executável multicall podia aparecer com o nome genérico ao receber o aplicativo como argumento. O despacho compartilhado em okami-bin/src/main.rs grava o identificador do app no comm da thread principal antes de iniciar os serviços. A interface do Suzu e o serviço de arquivos do Tana têm nomes próprios. Threads de bibliotecas podem manter nomes internos. A suíte passou em 171 testes e a consulta de processos confirmou suzu e suzu-ui em sessão isolada. Reverter pelo backup do executável e reabrir os aplicativos.


## 01/01/2027 · Revisão das pendências e diagnóstico compartilhado

- Plano e motivo — verificar perda de eventos no encerramento e comportamento sem espaço em disco nos dez aplicativos.
- Implementação — okami-core/src/diagnostics.rs separa a escrita e inclui eventos de rota e perfil do Cho sem nomes de dispositivos ou credenciais.
- Validação — cinco processos encerraram com registros de início e fim. A escrita em /dev/full devolveu ENOSPC. O teste cobre a escrita sem encher o disco da sessão.
- O teste integrations/test-mado-session.sh usa diretórios isolados para detectar fechamento precoce e falhas ao alternar o lançador.
- Reversão — restaurar o executável anterior do backup de instalação e reiniciar o aplicativo.
- Teste complementar — cinco ciclos de abertura e fechamento passaram na sessão Wayland.

## 01/01/2027 · Operações específicas

- Plano e motivo — complementar o diagnóstico genérico sem registrar conteúdo pessoal.
- Implementação — app_main.rs registra o resultado da abertura pelo catálogo sem nome do aplicativo.
- Validação — 179 testes automáticos passaram no workspace. O resultado não cobre todas as interações com hardware.
- Reversão — restaurar a cópia anterior do binário e reiniciar o aplicativo. A restauração do executável não desfaz mudanças de configuração do sistema.

## 01/01/2027 · Contraste e escala · instalado

- Motivo e implementação — Alguns pares de cores tinham contraste insuficiente. Em crates/okami-theme/src/lib.rs ajustei 12 paletas compartilhadas pelos dez aplicativos. Esta revisão do aplicativo se limita à paleta compartilhada.
- Validação — 22 pares por tema atingiram 4,5:1 nos 15 temas. O teste de catálogo passou nos dez aplicativos. A verificação das cores base não cobre todas as composições com transparência.
- Reversão — Restaurar o executável de okami-before-riot-f7QLQKdH e reabrir o aplicativo.

## 01/01/2027 · Segunda etapa Neon · instalada

- Motivo e implementação — Backspace removia parte de caracteres compostos. Em app_main.rs a edição reconhece grafemas, Ctrl+Backspace remove um segmento e Ctrl+U limpa. apps.rs usa normalização Unicode na busca, também adotada para arquivos e área de transferência.
- Validação e limites — Oito testes passaram, incluindo acentos combinados e emoji. Cinco ciclos de abertura e fechamento passaram em Sway privado. Custos de alocação e ranking continuam em avaliação.
- Reversão — Restaurar o executável compartilhado do backup okami-before-riot-DxqlJHJD e reabrir o aplicativo.

## 01/01/2027 · Quarta etapa Neon · implementada e validada em testes

- Contexto e motivo — Corrigir violação de precedência XDG quando uma entrada local em `XDG_DATA_HOME/applications` define `NoDisplay=true` ou `Hidden=true`, e incluir `XDG_DATA_DIRS` + Flatpak de usuário.
- Comportamento observado — `seen.insert(id)` só ocorria após `parse_desktop_file` retornar `Some(...)`, permitindo que entradas ocultas localmente fossem reexibidas a partir de `/usr/share/applications`.
- Decisão e alteração — Em `crates/okami-mado/src/apps.rs`, `seen.insert(id.clone())` passou a ocorrer antes do filtro `parse_desktop_file`, e a varredura respeita `XDG_DATA_HOME`, `XDG_DATA_DIRS` e Flatpak de usuário/sistema.
- Validação e limites — 9 testes unitários do `okami-mado` passaram, incluindo `xdg_precedence_local_nodisplay_hides_global_entry`. Cache via `inotify` e token `xdg-activation-v1` ficam para etapa futura.
- Reversão — Restaurar `okami` do backup mais recente gerado pelo `integrations/install.sh`.

## 01/01/2027 · Sexta etapa Neon · implementada e validada em testes

- Contexto e motivo — Completar conformidade com a Desktop Entry Spec (`TryExec=`, `OnlyShowIn=`, `NotShowIn=`, `Path=`) e desacoplar processos filhos com `setsid()`.
- Decisão e alteração — Em `crates/okami-mado/src/apps.rs`, adicionados `executable_exists`, `desktop_allowed`, campo `working_dir` em `AppEntry` e `detach_session` (`libc::setsid`) em `launch_app` e `spawn_detached`.
- Validação e limites — 10 testes unitários do `okami-mado` passaram na suíte completa do workspace.
- Reversão — Restaurar `okami` do backup mais recente gerado pelo `integrations/install.sh`.

## 01/01/2027 · Sétima etapa Neon · inotify e ativação · instalada e validada

- Contexto e motivo — Evitar reescaneamento total das pastas `.desktop` a cada abertura e propagar `XDG_ACTIVATION_TOKEN` aos aplicativos lançados.
- Decisão e alteração — Em `crates/okami-mado/src/apps.rs`, adicionado `DesktopWatcher` via `libc::inotify_init1`, cache em memória `DESKTOP_CACHE` e `launch_app_with_token`.
- Validação e limites — 11 testes unitários do `okami-mado` passaram (incluindo `inotify_desktop_watcher_detects_new_entry`) e `test-mado-session.sh` passou em 5 ciclos reais.
- Reversão — Restaurar `okami` do backup `okami-before-riot-jIL8buMy`.

## 01/01/2027 · Auditoria geral (Etapa 8) · instalada

- Contexto e motivo — Eliminar `path.parent().unwrap()` na busca de arquivos e migrar `Logout`/`resize` de `hyprctl` direto para `WmBackend`.
- Decisão e alteração — Em `crates/okami-mado/src/app_main.rs`, `parent()` usa fallback `"/"`, e `Logout`/`resize` chamam `okami_core::wm::default_backend()`.
- Validação e limites — Suíte completa do workspace aprovada.
