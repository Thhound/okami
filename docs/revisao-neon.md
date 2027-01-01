# Okami 1.0 · revisão das propostas do Neon

01/01/2027 · Planejamento por inspeção de código. O ZIP contém nove fichas e 111 itens entre requisitos e testes. O [plano do Tana](plano-okami.md) continua separado. As observações abaixo registram evidência parcial. A leitura inicial foi complementada pelos ensaios registrados abaixo. A lista integral ao final serve para rastrear a origem de cada decisão.

## Ordem de execução proposta

1. **P1 · Dados e estabilidade** — Fumi, Miru e Suzu. Simular falhas de gravação, imagens fora dos limites e rajadas de notificações antes de mudar o fluxo. Exigir preservação do último arquivo válido, uso de memória limitado e interface responsiva.
2. **P2 · Sessão e integração** — Obi, Hibiki, Koma e Cho. Medir CPU e memória em repouso, reabrir painéis repetidamente, reiniciar serviços em sessão isolada e verificar liberação das superfícies Wayland. Medir a máquina real antes de adotar o orçamento de RAM sugerido.
3. **P2 · Aplicativos e processos** — Mado e Myaku. Validar precedência XDG e execução de aplicativos, nomes Unicode e reutilização de PID com processos descartáveis.
4. **Arquitetura** — Extrair uma interface de compositor em okami-core a partir dos usos reais de Obi e Cho. Preservar Rust, GPUI e Lua. Reutilizar [escrita atômica](../crates/okami-core/src/atomic.rs) e [diagnóstico](../crates/okami-core/src/diagnostics.rs). Verificar erros de E/S, entradas externas, foco, fechamento e logs sem dados privados em cada entrega.

## Primeira implementação · 01/01/2027

- Suzu — Validação de formato, dimensões, comprimento e espaçamento entre linhas antes da segunda cópia do array recebido pelo D-Bus. Orçamento de 16 MiB para dados brutos e 4096 px por eixo. A fila de avisos ativos agora tem limites por aplicativo e globais. Ainda é necessário medir uso prolongado de memória e taxa de processamento.
- Miru — Decodificação em segundo plano, com troca da tarefa ativa ao navegar. Limites de 32.768 px por eixo, 33.554.432 pixels e 256 MiB no decodificador. Esses limites não representam o consumo total da janela. Testes com imagens truncadas e JPEG nas oito orientações EXIF. A enumeração da pasta e a composição das anotações ainda merecem revisão.
- Fumi — A publicação sincroniza a pasta após a troca do arquivo. A migração usa ligação física no mesmo diretório para impedir substituição concorrente. Sistemas de arquivos sem suporte a ligações físicas podem recusar a importação. Há uma trava de instância além do PID. A gravação durante a digitação passou para segundo plano na etapa seguinte.

Os três componentes passaram em 39 testes de produção. O [teste de rajada](../integrations/test-suzu-flood.sh) confirmou oito avisos ativos por origem, 32 no conjunto e 80 no histórico padrão. Os ensaios gráficos e limites estão nos históricos de cada aplicativo.

## Segunda etapa · 01/01/2027

- Fumi — A edição agenda uma gravação após 350 ms de inatividade. Uma geração por edição e uma trava de escrita protegem contra conclusão fora de ordem. Ctrl+S, troca de nota, envio à lixeira, Escape e SIGTERM sincronizam as alterações pendentes. SIGKILL pode perder texto ainda em memória.
- Mado — O filtro de aplicativos, arquivos e área de transferência ignora diferenças de acentuação. Backspace apaga um grafema, Ctrl+Backspace apaga o último segmento e Ctrl+U limpa. Ainda falta medir alocações por tecla e revisar o ranking.
- Obi — A espera entre falhas do socket de eventos cresce de 250 ms até 8 s e volta a 250 ms quando chega uma linha. O ensaio usa um socket privado e mantém a sessão principal intacta.

## Terceira etapa · 01/01/2027

- Hibiki — Substituído o arquivo PID sem trava por `flock(LOCK_EX | LOCK_NB)` em `$XDG_RUNTIME_DIR/okami-hibiki.lock` e IPC em `$XDG_RUNTIME_DIR/okami-hibiki.sock`. Novos eventos de volume, microfone e mídia atualizam a instância ativa e reiniciam o timer de 1350 ms sem abrir novo processo GPUI. Sanitização de quebras de linha/tabs nos metadados e distinção validada entre `MUTED` (`OFF`) e `0%`.
- Koma — Cancelamento imediato dos coletores de sensores e clima ao fechar o overlay (`Arc<AtomicBool>` no `Drop`). Timeout TCP reduzido para 250 ms (`<= 300 ms`). Descoberta dinâmica de `hwmon` e GPU AMD validada em `/sys` simulado temporário com sensores ausentes e valores inválidos, além de fallback em `koma.json` corrompido.
- Myaku — Extração e validação unitária do parser de `/proc/<pid>/stat` com espaços e parênteses aninhados, cálculo de `/proc/meminfo` sem underflow (`saturating_sub`), descoberta de GPU/hwmon tolerante a arquivos vazios/ausentes e recusa de PID reciclado via `start_time` em processo descartável real.
- Cho — Adicionado `validate_monitor_params` (rejeitando escalas, resoluções e taxas inválidas), `bluetooth::stop_discovery()` ao fechar o painel e encerramento garantido dos medidores `parec` no `close_window` e no `Drop` do `ChoView`.
- Tana — Propagação de `startup_id` (`XDG_ACTIVATION_TOKEN` / `DESKTOP_STARTUP_ID`) no serviço D-Bus `org.freedesktop.FileManager1` e inclusão de `integrations/tana.desktop` com `InitialPreference=20` e `x-directory/normal`, atualizado no `install.sh` com `update-desktop-database`.

## Quarta etapa · 01/01/2027

- Miru — Removida a inclusão direta `#[path = "../../okami-tana/src/fs_ops.rs"]` em favor de módulo próprio `crates/okami-miru/src/trash.rs` (XDG Trash Spec com suporte a symlinks). Validados censura pixelate destrutiva e exportação atômica em PNG, JPEG e WebP.
- Fumi — Proteção contra nome vazio em `filename()`, unicidade garantida por sequência atômica em `local_trash()`, e testes unitários cobrindo path traversal, permissão `0o600` sem `.tmp` residuais e notas homônimas na lixeira.
- Mado — Corrigida precedência XDG (`NoDisplay=true` / `Hidden=true` em `XDG_DATA_HOME` agora ocultam corretamente entradas homônimas globais) e inclusão de `XDG_DATA_DIRS` e Flatpak de usuário (`~/.local/share/flatpak/exports/share/applications`).
- Arquitetura (`okami-core`) — Criado o módulo `wm.rs` com o trait `WmBackend` e `HyprlandBackend`, suportando `OKAMI_WM_SOCKET` para futura transição ao compositor próprio.

## Quinta etapa · 01/01/2027

- Suzu — `strip_markup` agora limita payloads de entrada a 16 KiB respeitando fronteiras UTF-8 antes do processamento, com teste cobrindo tags não fechadas, emojis multibyte e payloads > 64 KB.
- Obi — `listen_events` passou a resolver o socket de eventos via `okami_core::wm::default_backend().event_socket_path()` (com fallback), `argb32_to_rgba` valida dimensões e tamanho de buffer com aritmética checada (`checked_mul`), e o relógio dorme exatamente até a virada do próximo segundo (`next_clock_tick_delay`) em vez de acordar a cada 450 ms.
- Cho — `read_hypr_monitors`, `apply_monitor_spec` e `InputSettings::save_and_apply` migrados para `okami_core::wm::default_backend()`.

## Sexta etapa · 01/01/2027

- Suzu — Teste unitário cobrindo substituição no lugar via `replaces_id` e emissão de `NotificationClosed` (motivo 3) em `close_notification`.
- Mado — Suporte completo a `TryExec=`, `OnlyShowIn=` / `NotShowIn=`, `Path=` (diretório de execução) e desacoplamento via `setsid()` no lançamento de aplicativos, com testes unitários.
- Miru — Validada a pilha Undo/Redo (`annotations` + `redo_stack`) restaurando pixels exatos após desfazer e refazer.
- Obi — Validada a limpeza de itens SNI fantasmas por proprietário D-Bus (`prune_dead_owner`) e pruning no serviço de bandeja.
- Cho — Criada abstração `PackageBackend` (`PacmanBackend`) em `packages.rs` e adicionada redação de credenciais (`redact_credentials`) com teste garantindo que senhas de Wi-Fi nunca vazem em logs/erros.

## Sétima etapa · escopo maior e integrações reais · 01/01/2027

- Mado — Adicionado `DesktopWatcher` via `libc::inotify_init1` em background para invalidar o cache de entradas `.desktop` sem reescanear a cada abertura, além da propagação de `XDG_ACTIVATION_TOKEN` / `DESKTOP_STARTUP_ID` em `launch_app_with_token`.
- Miru — Implementado `NeighborCache` (janela `±1`, máximo 3 imagens decodificadas) integrado ao `MiruView`, descartando imagens fora da vizinhança imediata.
- Fumi — Adicionado `Ctrl+Z` imediato após enviar nota à lixeira (`last_trashed`), restaurando a nota atomicamente.
- okami-core / Cho — Adicionado `reload_config()` ao trait `WmBackend` e migradas chamadas `hyprctl reload` restantes do Cho.
- Bateria de integrações e medições reais:
  - Suíte completa do workspace: **175 testes unitários aprovados**.
  - `test-suzu-flood.sh` (1.000 notificações): aprovado.
  - `test-suzu-events.py` (6 eventos sem duplicação): aprovado.
  - `dbus-run-session` real do Suzu (`Notify` + `replaces_id` + `CloseNotification` → `NotificationClosed(id, 3)`): aprovado, PSS do daemon = **6,7 MiB**.
  - `test-mado-session.sh` (5 ciclos em Wayland): aprovado.
  - Hibiki em Wayland real com runtime isolado (20 eventos rápidos via IPC/`flock`): 1 única instância consolidou os 20 eventos e encerrou limpamente após o timeout removendo o socket.
  - Medição real em repouso (janela 5 s): **Obi** = **21,3 MiB PSS / 0,00% CPU**; **Suzu** = **7,7 MiB PSS / 0,00% CPU**.

## Evidências da leitura inicial e critérios por aplicativo

| App | Evidência atual | Próxima verificação ou correção |
|---|---|---|
| Fumi | [store](../crates/okami-bin/src/fumi.rs#L19) sincroniza e renomeia. O [tratador de edição](../crates/okami-bin/src/fumi.rs#L523) grava corpo e metadados durante a digitação. | Tirar a gravação do caminho de entrada. Testar troca de nota, fechamento imediato, duas instâncias e exclusão com escrita pendente. Uma gravação atrasada não pode recriar a nota. |
| Miru | [Abertura e conversão RGBA](../crates/okami-miru/src/canvas_ops.rs#L214) sem orçamento explícito da suíte. [Inclusão direta do fonte do Tana](../crates/okami-miru/src/lib.rs#L4). | Limitar dimensões e memória antes da conversão. Testar oito orientações EXIF, desfazer e exportação da censura. Extrair o código comum. |
| Suzu | [Substituição e histórico limitado](../crates/okami-suzu/src/daemon.rs#L409) já existem. A [extração](../crates/okami-suzu/src/daemon.rs#L300) reserva e copia o array antes de chamar o validador de imagem. | Validar tamanho antes da cópia. Medir 1.000 avisos por origem, memória, expiração e sinais D-Bus. O teto de quatro popups visíveis não comprova controle da fila. |
| Obi | [Menu em GPUI](../crates/okami-obi/src/menu.rs) e [eventos do compositor](../crates/okami-obi/src/hypr.rs#L284) existem. Reconexão com intervalo fixo de 750 ms. | Recuo progressivo e teste de ícones órfãos. Medir repouso e reconexão por monitor. |
| Hibiki | [Controle por PID](../crates/okami-hibiki/src/app_main.rs#L466) e testes do parser de volume. | Testar 20 eventos rápidos. Verificar uma única superfície e expiração a partir do último evento antes de escolher IPC ou trava. |
| Koma | [Descoberta de sensores](../crates/okami-koma/src/sensors.rs#L1003) e [timeout TCP de 450 ms](../crates/okami-koma/src/sensors.rs#L1225). | Testar sensores ausentes, cancelamento dos coletores ao fechar e confirmação de ações de sessão. Switcher depende de decisão de produto. |
| Cho | Reversão de vídeo já testada em simulação. Ainda há [chamadas diretas ao Hyprland](../crates/okami-cho/src/system_input.rs#L222). | Instrumentar encerramento do medidor e descoberta Bluetooth ao sair da aba. Revisar privilégios e proteção de credenciais. |
| Mado | [Parser de desktop e testes de argumentos](../crates/okami-mado/src/apps.rs#L144). [Backspace usa String::pop](../crates/okami-mado/src/app_main.rs#L557), que remove um escalar Unicode. | Testar acentos combinados, emoji, precedência XDG, TryExec e diretório de execução. Separar melhorias de ranking das correções. |
| Myaku | [Caminho de sinal com verificação de identidade](../crates/okami-myaku/src/system.rs#L714) e coleta configurável. | Conferir todos os chamadores, recusa de identidade obsoleta e confirmação de encerramento forçado. Medir custo das abas ocultas. |

## Rastreabilidade do ZIP

Os identificadores seguem a ordem original. “Verificar” indica critério ainda sem aceite nesta revisão, inclusive onde há implementação parcial. As prioridades acima são propostas locais.

### Obi

- **obi-01** · Parcial — Substituir chamadas `Command::new("hyprctl")` por leitura contínua de eventos no socket UNIX (`.socket2.sock` no Hyprland hoje, `okami-wm.sock` no futuro) atrás do trait `WmBackend` do `okami-core`.
- **obi-02** · Implementado — Reconexão automática com *backoff* exponencial se o socket reiniciar, sem travar a renderização.
- **obi-03** · Parcial — Implementar `org.kde.StatusNotifierWatcher` / cliente SNI completo com **reconexão e limpeza de ícones órfãos** quando um app (Steam, Discord, OBS, Tailscale) fecha abruptamente (`NameOwnerChanged`).
- **obi-04** · Implementado — Suportar tanto `IconName` (resolução XDG de tema de ícones com cache LRU) quanto `IconPixmap` (ARGB32 → RGBA convertendo endianness corretamente sem *panic* em dimensões inválidas `0` ou gigantes).
- **obi-05** · Implementado — **Aposentar `src/menu.py`:** renderizar `com.canonical.dbusmenu` diretamente em GPUI (`LayerShell` / popup) removendo a dependência de Python/GTK3.
- **obi-06** · Implementado — Timer do relógio alinhado exatamente ao início do minuto/segundo (dormir o tempo exato restante, não acordar a cada 100 ms).
- **obi-07** · Verificar — Áudio e rede via assinatura de eventos (PipeWire/D-Bus/netlink) em vez de *polling* por subprocesso.
- **obi-08** · Verificar — Cache limitado de texturas/ícones para garantir PSS estável após 24h de uso contínuo.
- **obi-09** · Verificar — Reservar *exclusive zone* correta por monitor, reagindo a hotplug/mudança de escala sem sobrepor janelas.
- **obi-10** · Implementado — Nunca capturar foco exclusivo de teclado (`KeyboardInteractivity::None` na barra principal).
- **obi-11** · Implementado — Parser de eventos de workspace/janela ativa lida com JSON/linhas truncadas e desconexão abrupta sem *panic*.
- **obi-12** · Implementado — Conversor de `IconPixmap` (ARGB32 → RGBA) rejeita buffers malformados/truncados e dimensões `0` ou absurdas.
- **obi-13** · Implementado — Remoção de item SNI quando o proprietário D-Bus desaparece (sem ícones fantasmas).
- **obi-14** · Implementado — Cálculo de próximo *tick* do relógio acorda no limite exato do segundo/minuto.

### Suzu

- **suzu-01** · Implementado — Implementar corretamente `GetCapabilities`, `GetServerInformation`, `Notify`, `CloseNotification` e os sinais `NotificationClosed(id, reason)` e `ActionInvoked(id, action_key)`.
- **suzu-02** · Implementado — Suportar **`replaces_id`** (atualizar popup existente no lugar em vez de empilhar duplicados — crucial para Spotify, Discord e downloads).
- **suzu-03** · Implementado — Tratar `urgency` (`0=Low`, `1=Normal`, `2=Critical`), respeitando `expire_timeout` (`-1` padrão, `0` persistente até fechar, `>0` em ms).
- **suzu-04** · Implementado — Sanitizar markup básico do body (`<b>`, `<i>`, `<u>`, `<a href>`, entidades HTML `&amp;`, `&lt;`) sem quebrar texto plano e truncando payloads gigantes (ex.: > 16 KB).
- **suzu-05** · Implementado — Validar hints `image-data` / `icon_data` (largura, altura, `rowstride`, `has_alpha`, `channels`, tamanho mínimo do vetor de bytes) antes de construir textura GPUI — rejeitar dados corrompidos sem *panic*.
- **suzu-06** · Verificar — Limitar o histórico em memória (ex.: ring buffer de no máximo 100 notificações) e descartar texturas de notificações expiradas/antigas (evitando vazamento de VRAM/PSS).
- **suzu-07** · Parcial — **Rate-limit / coalescing de flood:** limitar rajadas por `app_name` (ex.: máximo N notificações/seg ou agrupar idênticas).
- **suzu-08** · Verificar — Quando não houver popups ativos (ou DND ligado), garantir **`unmap`** total da superfície de popups (`0` superfícies mapeadas em `Overlay`).
- **suzu-09** · Verificar — Suportar DND automático quando houver janela em `Fullscreen` (via evento do `WmBackend`).
- **suzu-10** · Verificar — Ação de clique no popup dispara `ActionInvoked` e, quando aplicável, `xdg-activation` para focar o app de origem.
- **suzu-11** · Implementado — `Notify` com `replaces_id` substitui o item em vez de duplicar e preserva ordem/ID.
- **suzu-12** · Implementado — Sanitizador de markup/HTML lida com tags não fechadas, UTF-8/emojis e strings > 64 KB sem *panic*.
- **suzu-13** · Implementado — Validador de `image-data` rejeita `rowstride` inconsistente, dimensões `0` e buffer menor que o declarado.
- **suzu-14** · Parcial — Flood de 1.000 notificações respeita teto do ring buffer e rate-limit sem crescer memória indefinidamente.
- **suzu-15** · Implementado — Em `dbus-run-session`, `Notify` + `CloseNotification` emitem `NotificationClosed` com o código de motivo correto.

### Mado

- **mado-01** · Implementado — Ler todas as pastas em `XDG_DATA_DIRS` e `XDG_DATA_HOME/applications` (incluindo Flatpak `~/.local/share/flatpak/exports/share/applications` e `/var/lib/flatpak/exports/share/applications`), respeitando precedência (entrada local sobrescreve global de mesmo ID).
- **mado-02** · Implementado — Respeitar `NoDisplay=true`, `Hidden=true`, `OnlyShowIn` / `NotShowIn`, `TryExec` (verificar se binário existe no `PATH`) e `Terminal=true` (abrir no terminal configurado).
- **mado-03** · Implementado — Expandir corretamente *field codes* do `Exec=` (`%f`, `%F`, `%u`, `%U`, `%i`, `%c`, `%k`, `%%`) e aspas/escapes segundo a Desktop Entry Spec — nunca fazer `.split_whitespace()` ingênuo (quebra caminhos com espaço).
- **mado-04** · Implementado — Respeitar `Path=` (working directory) e desacoplar completamente o processo filho (novo `setsid` / `stdin/stdout/stderr` redirecionados) para que fechar o `mado` nunca mate o app lançado.
- **mado-05** · Implementado — Busca fuzzy / substring *case-insensitive* e **accent-insensitive** (`configuracao` encontra `Configurações`), sem alocações pesadas por tecla.
- **mado-06** · Implementado — Ranking por **frecency** (frequência + recência) salvo atomicamente (`*.tmp` + `sync_all` + `rename`).
- **mado-07** · Implementado — Edição do campo de busca por **grafemas** (*extended grapheme clusters*, igual ao `okami-tana`) suportando acentos NFD e `Ctrl+Backspace`/`Ctrl+U`.
- **mado-08** · Verificar — Fechar imediatamente com `Esc` ou perda de foco, dando **`unmap`** real na superfície.
- **mado-09** · Implementado — Ao lançar um app, solicitar token `xdg-activation-v1` e passá-lo em `XDG_ACTIVATION_TOKEN` para que o compositor entregue o foco à janela aberta.
- **mado-10** · Implementado — Atualizar cache de `.desktop` via `inotify` nas pastas de aplicações em background (não reescanear tudo a cada abertura).
- **mado-11** · Implementado — Parser `Exec=` com aspas, espaços, `%%` e remoção de `%u`/`%F`.
- **mado-12** · Implementado — Precedência XDG: `.desktop` em `XDG_DATA_HOME` com `NoDisplay=true` oculta o homônimo de `/usr/share/applications`.
- **mado-13** · Implementado — Busca accent-insensitive (`musica` encontra `Música`) e ordenação determinística por frecency.
- **mado-14** · Implementado — Salvamento atômico do histórico de frecency sem corrupção.

### Koma

- **koma-01** · Implementado — Ler temperatura/uso/VRAM da GPU AMD direto em `/sys/class/drm/card*/device/gpu_busy_percent`, `mem_info_vram_used`, `mem_info_vram_total` e `hwmon/temp*_input` (descobrindo o `hwmon` dinamicamente por `name`, nunca hardcodando `hwmon0`/`hwmon2` pois o índice muda entre boots!).
- **koma-02** · Implementado — Qualquer probe TCP/rede deve ter timeout explícito e cancelamento imediato ao fechar o overlay.
- **koma-03** · Implementado — Degradação graciosa: se um sensor não existir no hardware, ocultar ou exibir `—` sem *panic* nem spam no log.
- **koma-04** · Verificar — Controles rápidos (Wi-Fi, Bluetooth, DND, áudio, brilho, energia) devem refletir o estado real do sistema (via D-Bus/PipeWire/`WmBackend`) e não apenas estado local otimista.
- **koma-05** · Verificar — Ações destrutivas de sessão (Desligar, Reiniciar, Suspender) devem exigir confirmação explícita (ou duplo clique/tecla dedicada) para evitar clique acidental no overlay.
- **koma-06** · Verificar — Se o `koma` assumir o switcher visual de Alt-Tab, atuar apenas como **visualizador passivo** da lista MRU enviada pelo `okami-wm` (o grab de teclado fica no compositor, evitando `wl_keyboard.leave` prematuro em jogos/players).
- **koma-07** · Implementado — Salvamento atômico de `~/.config/okami/koma.json`.
- **koma-08** · Implementado — Descoberta dinâmica de `hwmon` em árvore `/tmp/koma-test-*` simulando `/sys` (com sensores ausentes e valores inválidos).
- **koma-09** · Parcial — Cancelamento imediato dos workers de coleta ao transitar para estado fechado (zero leituras após close).
- **koma-10** · Implementado — Probe de socket com endpoint inalcançável respeita timeout ≤ 300 ms sem bloquear.
- **koma-11** · Implementado — Leitura/gravação atômica de `koma.json` com fallback seguro em JSON corrompido.

### Cho

- **cho-01** · Parcial — Migrar todas as chamadas diretas a `hyprctl` para `WmBackend`.
- **cho-02** · Verificar — **Rollback de segurança em vídeo:** ao aplicar novo modo de monitor, guardar snapshot do estado anterior e abrir modal com contagem regressiva (15s); se o usuário não clicar em "Manter", reverter automaticamente.
- **cho-03** · Implementado — Validar parâmetros de entrada (`libinput`, repeat rate, escala fracionária) dentro de limites seguros antes de enviar ao compositor (nunca aplicar escala `0.0` ou repeat rate `0`).
- **cho-04** · Implementado — Pausar completamente o stream do visualizador/medidor de áudio (`meter.rs`) quando o usuário sair da aba **Áudio** ou fechar a janela (evitando consumo de CPU e manter o dispositivo de áudio acordado).
- **cho-05** · Verificar — Tratar desconexão/troca de sink/source em tempo real (ex.: plugar fone USB/Bluetooth) sem manter IDs obsoletos.
- **cho-06** · Verificar — Nunca gravar senhas de Wi-Fi em texto claro nos logs ou em JSON próprio — delegar exclusivamente ao `NetworkManager` / `Secret Service`.
- **cho-07** · Parcial — Scan de Bluetooth (`StartDiscovery`) deve ser **explicitamente parado** (`StopDiscovery`) ao sair da aba Conectividade ou fechar o `cho` (deixar discovery ligado drena bateria e degrada áudio A2DP!).
- **cho-08** · Implementado — Isolar comandos de pacote (`pacman`/AUR) atrás de `PackageBackend` para não quebrar em outras distros.
- **cho-09** · Verificar — Operações administrativas devem usar **Polkit** (`pkexec`/D-Bus) — nunca pedir senha de `sudo` em campo próprio sem TTY seguro nem armazenar senha em memória.
- **cho-10** · Verificar — Abrir como janela flutuante centralizada em proporção média (com suporte a tela cheia via `F11`), salvamento atômico de preferências e sincronização instantânea de tema (`ACID`, `Riot` + comunidade) com `okami-theme`.
- **cho-11** · Verificar — Máquina de estado de rollback de monitor reverte automaticamente após expirar o timer sem confirmação.
- **cho-12** · Implementado — Validador rejeita escalas `<= 0`, resoluções inválidas e taxas de atualização negativas/zero.
- **cho-13** · Verificar — Transição de aba desliga o worker do medidor de áudio (`meter`) e envia `StopDiscovery` no Bluetooth.
- **cho-14** · Implementado — Logs nunca contêm senhas de Wi-Fi/credenciais (teste de redação).

### Hibiki

- **hibiki-01** · Implementado — Comunicação via socket/IPC local ou D-Bus com a instância residente (ou dentro do `okami-shell`): novos eventos de volume/mute/mídia reiniciam o timer de ocultação e atualizam o valor no próximo frame sem spawnar novo processo GPUI.
- **hibiki-02** · Implementado — Se rodar standalone, usar `flock` em `$XDG_RUNTIME_DIR/okami-hibiki.lock` (nunca PID file sem lock, sujeito a condição de corrida).
- **hibiki-03** · Verificar — Ler estado de volume/mute/microfone de forma orientada a eventos (PipeWire/Pulse/WirePlumber) sem polling contínuo.
- **hibiki-04** · Implementado — Suportar clamp configurável (ex.: 0–100% ou boost até 150%) exibindo estado claro de `MUTED` distinto de `0%`.
- **hibiki-05** · Parcial — No modo mídia (MPRIS), sanitizar metadados longos (título/artista) e descartar capa de álbum anterior ao trocar de faixa (sem acumular texturas em VRAM).
- **hibiki-06** · Verificar — `KeyboardInteractivity::None` e região de input vazia (*click-through*) para o OSD nunca roubar foco nem bloquear cliques em jogos/apps por baixo.
- **hibiki-07** · Implementado — Sequência rápida de 20 eventos de volume reinicia o timer e mantém apenas 1 estado ativo.
- **hibiki-08** · Implementado — Clamp de volume e distinção `muted=true` vs. `volume=0.0`.
- **hibiki-09** · Implementado — Expiração do timer transita o estado para `Hidden` disparando `unmap` (nenhum frame renderizado após ocultar).

### Miru

- **miru-01** · Implementado — Decodificar imagens em worker background com **limite máximo de dimensões/memória** (ex.: rejeitar ou fazer *downscale* controlado acima de um teto seguro de megapixels) usando `image::Limits`.
- **miru-02** · Implementado — Respeitar orientação **EXIF** (fotos de celular não podem abrir de lado/de cabeça para baixo).
- **miru-03** · Implementado — Navegação de pasta (próxima/anterior imagem): pré-carregar no máximo `±1` vizinho em cache LRU pequeno e liberar imediatamente texturas antigas da GPU.
- **miru-04** · Implementado — Pilha real de `Ctrl+Z` / `Ctrl+Shift+Z` (Undo/Redo) para operações vetoriais (`Arrow`, `Rect`, texto, blur/pixelate de dados sensíveis) com limite de histórico.
- **miru-05** · Implementado — Ferramenta de **censura/pixelate** deve destruir realmente os pixels na exportação (nunca deixar camada reversível ou texto original).
- **miru-06** · Verificar — Exportação PNG/JPEG/WebP e cópia para clipboard Wayland (`wl-copy` / `wl_data_device` MIME `image/png`) rodando fora da thread GPUI, com feedback claro de sucesso/erro.
- **miru-07** · Verificar — Desacoplar captura de tela de comandos específicos do Hyprland: suportar `ext-image-copy-capture` / `wlr-screencopy` (via `grim` ou cliente Wayland nativo) com suporte correto a **escala fracionária** e multi-monitor.
- **miru-08** · Implementado — Salvamento atômico de `settings.rs`.
- **miru-09** · Implementado — Remoção do `#[path = "../../okami-tana/src/fs_ops.rs"]` verificada na compilação.
- **miru-10** · Implementado — Decodificador rejeita imagem malformada/truncada e imagem acima do limite de megapixels sem *panic* nem OOM.
- **miru-11** · Implementado — `canvas_ops`: Undo/Redo restaura estado exato e exportação PNG/JPEG/WebP grava atomicamente em `/tmp/miru-test-*` produzindo arquivo válido legível de volta.
- **miru-12** · Implementado — Rotação EXIF aplicada corretamente nas 8 orientações padrão.

### Myaku

- **myaku-01** · Verificar — Leitura de `/proc/stat`, `/proc/meminfo`, `/proc/<pid>/stat` e `/proc/<pid>/cmdline` tratando processos que morrem no meio da varredura (`ENOENT`/`ESRCH`) silenciosamente sem erro na UI.
- **myaku-02** · Verificar — Métricas **AMD GPU** direto do sysfs (`/sys/class/drm/card*/device/gpu_busy_percent`, `mem_info_vram_used`, `mem_info_vram_total`, `hwmon/temp*_input`) com descoberta dinâmica de `card*`/`hwmon*`.
- **myaku-03** · Verificar — Separar coleta de **resumo global** (1 Hz) de **lista completa de processos** (ex.: 0.5 Hz ou só quando a aba Processos estiver ativa), pausando ou reduzindo drasticamente a taxa quando a janela perder foco/ficar minimizada.
- **myaku-04** · Verificar — Ordenação estável sem alocar strings em cada comparação (CPU%, RAM, PID, Nome) + filtro de busca rápido sem travar com 400+ processos.
- **myaku-05** · Verificar — Ao encerrar processo: enviar `SIGTERM` primeiro; só oferecer `SIGKILL` explicitamente se não responder ou se escolhido pelo usuário, validando `start_time` do PID para evitar *PID reuse race*.
- **myaku-06** · Verificar — Desacoplar qualquer consulta de janelas/sessão do Hyprland usando `WmBackend`.
- **myaku-07** · Implementado — Parser de `/proc/<pid>/stat` trata nomes de processo contendo espaços e parênteses (ex.: `(Web Content)` ou `(foo (bar))` — clássico bug de parser ingênuo!).
- **myaku-08** · Implementado — Parser de `/proc/meminfo` calcula `used`, `available` e `swap` sem underflow (`saturating_sub`).
- **myaku-09** · Implementado — Descoberta de GPU AMD e `hwmon` em árvore `/tmp/myaku-test-*` com arquivos ausentes ou vazios não dá *panic*.
- **myaku-10** · Implementado — Validação de `start_time` impede matar PID reciclado.

### Fumi

- **fumi-01** · Implementado — Tornar `store(path, body)` 100% atômico: gravar em `.fumi-<pid>.tmp` no mesmo diretório com permissão `0o600`, chamar `sync_all()`, renomear sobre `path` e fazer `fsync` do diretório pai.
- **fumi-02** · Implementado — Em `migrate(source, target)`: nunca sobrescrever notas já existentes no destino (`RENAME_NOREPLACE` / verificação com `symlink_metadata`).
- **fumi-03** · Implementado — Em `trash()`: enviar nota para pasta de lixeira preservando unicidade de nome (nunca sobrescrever nota anterior de mesmo nome na lixeira) e suportar `Ctrl+Z` imediato.
- **fumi-04** · Implementado — Sanitizar `filename(name)` bloqueando `..`, `/`, `\0`, nomes vazios e colisões case/Unicode.
- **fumi-05** · Verificar — Garantir edição de texto por **grafemas** (*extended grapheme clusters* — NFD e emojis ZWJ, reutilizando o módulo `text_input` compartilhado em `okami-core` em vez de duplicar lógica com `okami-tana` e `okami-mado`).
- **fumi-06** · Implementado — Autosave com *debounce* (ex.: 300–500 ms após parar de digitar) + flush obrigatório síncrono ao fechar a janela ou receber `SIGTERM`.
- **fumi-07** · Implementado — Usar `flock(LOCK_EX | LOCK_NB)` em `$XDG_RUNTIME_DIR/okami-fumi.lock` para evitar *stale PID files* após crash (`SIGKILL`) ou condição de corrida em dois atalhos seguidos.
- **fumi-08** · Implementado — `store()` grava atomicamente em `/tmp/fumi-test-*` preservando permissão `0o600` e sem deixar arquivos `.tmp`.
- **fumi-09** · Implementado — `filename()` bloqueia path traversal (`../segredo`, `/etc/passwd`, nomes vazios).
- **fumi-10** · Implementado — `migrate()` não sobrescreve nota existente no destino.
- **fumi-11** · Implementado — `trash()` gera nome único quando já existe nota homônima na lixeira.
- **fumi-12** · Implementado — Lock de instância recupera normalmente se um arquivo de lock antigo existir sem processo dono.
