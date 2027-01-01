# Suzu · Histórico de contexto

## 31/12/2026 · Planejamento

Preservar abertura após atualização do binário e expiração dos avisos.

Referência no [plano da suíte](../plano-okami.md). Registro inicial de contexto. Sem alteração funcional ou teste nesta etapa.

## 31/12/2026 · Diagnóstico técnico compartilhado

O despacho em okami-bin inicializa okami-core/src/diagnostics.rs para suzu. A fila limitada registra início, encerramento normal, panic e erros da gravação atômica compartilhada. O arquivo suzu.log gira em 2 MiB com uma cópia. O formato aceita eventos tipados e errno, sem texto livre. A gravação atômica agora cria o temporário de forma exclusiva e sincroniza a pasta após publicar.

Validação com cargo test --workspace --locked e compilação de desenvolvimento. Testes de rotação, permissões, link simbólico e remoção do conteúdo de panic passaram. A fila pode perder eventos se saturar ou se o processo for interrompido. Sem instalação. Para reverter a coleta, retirar a inicialização no despacho e revisar os pontos de registro no núcleo.

Dez execuções de suzu --help com até quatro processos simultâneos produziram 20 eventos no diretório de teste. O comando também terminou com sucesso quando o local de gravação estava indisponível.

## 31/12/2026 · Catálogo de 15 temas · implementado

A revisão visual compartilhada em okami-theme/src/lib.rs mantém ACID e Riot renovados e substitui os demais temas internos. O carregador em okami-core/src/lua_config.rs preserva IDs pessoais e traduz escolhas antigas. O primeiro salvamento sobre preferências existentes guarda overrides.pre-15.lua para restauração.

O teste catalog_contrast_and_resolution verificou os 15 IDs neste aplicativo e contraste mínimo de 4,5 para os pares de texto e fundo avaliados. A inspeção visual de todas as combinações de escala e tema continua pendente.

## 31/12/2026 · Expiração de avisos flutuantes

No teste isolado de perda de saída do ponteiro, o aviso de dois segundos continuou ativo após 4,7 segundos. O único aviso pausado deixava o temporizador esperando indefinidamente. Em daemon.rs a pausa agora dura até dois segundos e o temporizador continua verificando o prazo. ui.rs reflete a pausa efetiva. A opção Até clicar permanece explícita. A desconexão de uma janela antiga também não deve fechar uma central recém-aberta.

O teste integrations/test-suzu-hover.sh com --wayland confirmou presença e remoção da camada e a preservação do histórico. Passaram a alternância rápida, o teste de duração e os 168 testes Rust. Não foi possível determinar se todos os avisos relatados tinham a mesma causa. Reversão pelo backup da instalação.

## 31/12/2026 · Correções e testes de regressão

O teste de hover em integrations/test-suzu-hover.sh agora envia seis avisos simultâneos por notify-send e gdbus em barramento isolado. A camada Wayland apareceu, o contador caiu de seis para zero e os registros permaneceram no histórico. A limpeza aguarda os portais desmontarem os diretórios temporários.

A suíte compartilhada passou em 170 testes. A reversão do código pode ser feita pelo backup do instalador.

## 31/12/2026 · Identificação no Linux

O executável multicall podia aparecer com o nome genérico ao receber o aplicativo como argumento. O despacho compartilhado em okami-bin/src/main.rs grava o identificador do app no comm da thread principal antes de iniciar os serviços. A interface do Suzu e o serviço de arquivos do Tana têm nomes próprios. Threads de bibliotecas podem manter nomes internos. A suíte passou em 171 testes e a consulta de processos confirmou suzu e suzu-ui em sessão isolada. Reverter pelo backup do executável e reabrir os aplicativos.

## 31/12/2026 · Histórico legível

A lista flexível do centro permitia comprimir cada aviso e recortava o texto com histórico longo. Em ui.rs cada linha preserva sua altura e o contêiner faz a rolagem. Aumentado o contraste do fundo. Conferência visual no Wayland com 22 avisos em D-Bus isolado. O histórico da sessão pessoal foi preservado. Reversão pelo backup da instalação.

## 31/12/2026 · Eventos de dispositivos e conectividade

**Motivo e decisão** — A central recebia notificações dos aplicativos, mas não acompanhava o estado do computador. Usar o mesmo fluxo dos avisos externos para manter o histórico, o tempo de exibição e o modo Não Perturbe.

**Implementação** — events.rs, lib.rs e daemon.rs consultam dispositivos USB físicos, conexões Bluetooth do BlueZ quando há adaptador e estado de rede do NetworkManager. A amostra inicial é silenciosa. Leituras inválidas não simulam desconexão. A rede exige duas leituras consecutivas e não usa uma sonda externa própria.

**Validação** — Testes de transições, leitura inválida e oscilação passaram. Em D-Bus isolado, o NetworkManager simulado passou de online a offline e de volta. O histórico passou de zero a dois registros com zero popups em Não Perturbe. O teste de seis avisos simultâneos confirmou expiração. Serviço instalado e monitor em execução. Mudanças entre amostras de dois segundos podem escapar. Não houve desconexão de hardware real. Reverter com a cópia do instalador e reiniciar suzu.service.


## 01/01/2027 · Revisão das pendências e diagnóstico compartilhado

- Plano e motivo — verificar perda de eventos no encerramento e comportamento sem espaço em disco nos dez aplicativos.
- Implementação — okami-core/src/diagnostics.rs separa a escrita e inclui eventos de rota e perfil do Cho sem nomes de dispositivos ou credenciais.
- Validação — cinco processos encerraram com registros de início e fim. A escrita em /dev/full devolveu ENOSPC. O teste cobre a escrita sem encher o disco da sessão.
- Reversão — restaurar o executável anterior do backup de instalação e reiniciar o aplicativo.
- Teste complementar — seis avisos expiraram no barramento isolado, sem apagar o histórico.

## 01/01/2027 · Operações específicas

- Plano e motivo — complementar o diagnóstico genérico sem registrar conteúdo pessoal.
- Implementação — events.rs registra mudanças de dispositivos e conectividade sem endereços ou identificação.
- Validação — 179 testes automáticos passaram no workspace. O resultado não cobre todas as interações com hardware.
- Reversão — restaurar a cópia anterior do binário e reiniciar o aplicativo. A restauração do executável não desfaz mudanças de configuração do sistema.

## 01/01/2027 · Contraste e escala · instalado

- Motivo e implementação — Alguns pares de cores tinham contraste insuficiente. Em crates/okami-theme/src/lib.rs ajustei 12 paletas compartilhadas pelos dez aplicativos. O painel usa PopupSize de okami-ui para respeitar margens. Ampliei controles e ajustei a navegação reversa. Em events.rs a remoção do último controlador Bluetooth limpa o estado obsoleto, preservado em erros de leitura. A central coube em 640 × 400. Os testes isolados de pausa do aviso e de seis eventos USB, Bluetooth e rede passaram sem duplicação.
- Validação — 22 pares por tema atingiram 4,5:1 nos 15 temas. O teste de catálogo passou nos dez aplicativos. A verificação das cores base não cobre todas as composições com transparência.
- Reversão — Restaurar o executável de okami-before-riot-f7QLQKdH e reabrir o aplicativo.

## 01/01/2027 · Primeira etapa Neon · instalada

- Motivo e implementação — A cópia dos pixels precedia a validação e a fila ativa podia crescer mesmo com quatro cartões visíveis. Em daemon.rs e protocol.rs os dados brutos são limitados a 16 MiB antes da cópia. Até oito avisos ficam ativos por origem e 32 no total. Em excesso, saem primeiro os não críticos mais antigos do grupo afetado. Ícones em uso pelo histórico são preservados.
- Validação e limites — Dez testes da biblioteca passaram. test-suzu-flood.sh verificou substituição, 1.000 avisos de uma origem, 40 origens adicionais e histórico de 80. Pausa e expiração passaram. A fila limitada não restringe chamadas por segundo. Falta medir memória em sessão prolongada.
- Reversão — Restaurar o binário compartilhado do backup okami-before-riot-PG8mlaat e reiniciar o aplicativo afetado.

## 01/01/2027 · Quinta etapa Neon · implementada e validada em testes

- Contexto e motivo — Garantir que payloads de markup/HTML gigantes (> 16 KiB), tags não fechadas e emojis multibyte não causem consumo excessivo nem panic no sanitizador.
- Decisão e alteração — Em `crates/okami-suzu/src/protocol.rs`, `strip_markup` agora limita a entrada a `16 KiB` respeitando fronteira UTF-8 antes da varredura, com teste dedicado cobrindo tags abertas, UTF-8 e strings > 64 KB.
- Validação e limites — 11 testes unitários do `okami-suzu` passaram.
- Reversão — Restaurar `okami` do backup mais recente gerado pelo `integrations/install.sh` e reiniciar `suzu.service`.

## 01/01/2027 · Sexta etapa Neon · implementada e validada em testes

- Contexto e motivo — Validar em testes automáticos a substituição no lugar por `replaces_id` e a emissão de `NotificationClosed` com motivo `3` em `close_notification`.
- Decisão e alteração — Adicionado teste `replaces_id_updates_in_place_and_close_emits_signal` em `crates/okami-suzu/src/daemon.rs`.
- Validação e limites — 12 testes unitários do `okami-suzu` passaram na suíte completa do workspace.
- Reversão — Restaurar `okami` do backup mais recente gerado pelo `integrations/install.sh` e reiniciar `suzu.service`.

## 01/01/2027 · Auditoria geral (Etapa 8) · instalada

- Contexto e motivo — Eliminar `state.lock().unwrap()` no daemon residente para impedir panic em caso de mutex poisoned.
- Decisão e alteração — Substituídos todos os `.lock().unwrap()` em `crates/okami-suzu/src/daemon.rs` por `.lock().unwrap_or_else(|e| e.into_inner())`.
- Validação e limites — Suíte completa do workspace aprovada e `suzu.service` reiniciado e ativo.
