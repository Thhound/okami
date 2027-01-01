# Hibiki · Histórico de contexto

## 31/12/2026 · Planejamento

Validar teclas de áudio e o limite compartilhado de amplificação.

Referência no [plano da suíte](../plano-okami.md). Registro inicial de contexto. Sem alteração funcional ou teste nesta etapa.

## 31/12/2026 · Diagnóstico técnico compartilhado

O despacho em okami-bin inicializa okami-core/src/diagnostics.rs para hibiki. A fila limitada registra início, encerramento normal, panic e erros da gravação atômica compartilhada. O arquivo hibiki.log gira em 2 MiB com uma cópia. O formato aceita eventos tipados e errno, sem texto livre. A gravação atômica agora cria o temporário de forma exclusiva e sincroniza a pasta após publicar.

Validação com cargo test --workspace --locked e compilação de desenvolvimento. Testes de rotação, permissões, link simbólico e remoção do conteúdo de panic passaram. A fila pode perder eventos se saturar ou se o processo for interrompido. Sem instalação. Para reverter a coleta, retirar a inicialização no despacho e revisar os pontos de registro no núcleo.

## 31/12/2026 · Catálogo de 15 temas · implementado

A revisão visual compartilhada em okami-theme/src/lib.rs mantém ACID e Riot renovados e substitui os demais temas internos. O carregador em okami-core/src/lua_config.rs preserva IDs pessoais e traduz escolhas antigas. O primeiro salvamento sobre preferências existentes guarda overrides.pre-15.lua para restauração.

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
- Implementação — app_main.rs registra o resultado dos comandos de áudio via wpctl.
- Validação — 179 testes automáticos passaram no workspace. O resultado não cobre todas as interações com hardware.
- Reversão — restaurar a cópia anterior do binário e reiniciar o aplicativo. A restauração do executável não desfaz mudanças de configuração do sistema.

## 01/01/2027 · Contraste e escala · instalado

- Motivo e implementação — Alguns pares de cores tinham contraste insuficiente. Em crates/okami-theme/src/lib.rs ajustei 12 paletas compartilhadas pelos dez aplicativos. Esta revisão do aplicativo se limita à paleta compartilhada.
- Validação — 22 pares por tema atingiram 4,5:1 nos 15 temas. O teste de catálogo passou nos dez aplicativos. A verificação das cores base não cobre todas as composições com transparência.
- Reversão — Restaurar o executável de okami-before-riot-f7QLQKdH e reabrir o aplicativo.

## 01/01/2027 · Terceira etapa Neon · implementada e validada em testes

- Contexto e motivo — Evitar condição de corrida de arquivo PID sem trava e abertura repetida de janelas GPUI durante rajadas de volume ou mídia.
- Comportamento observado — `PidGuard` substituía a instância anterior por arquivo PID sem `flock` e abria um novo processo GPUI a cada evento.
- Decisão e alteração — Em `crates/okami-hibiki/src/app_main.rs`, substituído por `InstanceLock` com `flock(LOCK_EX | LOCK_NB)` em `$XDG_RUNTIME_DIR/okami-hibiki.lock` e socket IPC em `$XDG_RUNTIME_DIR/okami-hibiki.sock`. Novos eventos atualizam a janela ativa e reiniciam o timer de 1350 ms (`OsdTimerState`). Adicionadas funções `clamp_volume`, `volume_display` e sanitização de campos de mídia.
- Validação e limites — 8 testes unitários do `okami-hibiki` passaram (incluindo rajada de 20 eventos, `flock` exclusivo, entrega IPC e distinção `MUTED` vs `0%`). Não inclui teste gráfico de `unmap` em compositor Wayland nesta rodada.
- Reversão — Restaurar o executável `okami` do backup mais recente gerado pelo `integrations/install.sh`.

## 01/01/2027 · Sétima etapa Neon · integração Wayland 20 eventos · validada

- Contexto e motivo — Validar o coalescimento por IPC/`flock` em sessão Wayland real com 20 eventos rápidos consecutivos.
- Validação e limites — Ensaio isolado com 20 invocações rápidas de `hibiki --show-vol` confirmou 1 única instância ativa, encerramento automático após o timeout e remoção limpa de `okami-hibiki.sock`.

## 01/01/2027 · Auditoria geral (Etapa 8) · instalada

- Contexto e motivo — Eliminar `.unwrap()` duplo na entrega do canal IPC em `crates/okami-hibiki/src/app_main.rs`.
- Decisão e alteração — Substituído por `let Some(rx) = rx_slot.lock().unwrap_or_else(|e| e.into_inner()).take() else { return; };`.
- Validação e limites — Suíte completa do workspace aprovada.
