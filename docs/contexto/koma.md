# Koma · Histórico de contexto

## 31/12/2026 · Planejamento

Preservar a aba Volumes e validar contraste dos dois temas renovados.

Referência no [plano da suíte](../plano-okami.md). Registro inicial de contexto. Sem alteração funcional ou teste nesta etapa.

## 31/12/2026 · Diagnóstico técnico compartilhado

O despacho em okami-bin inicializa okami-core/src/diagnostics.rs para koma. A fila limitada registra início, encerramento normal, panic e erros da gravação atômica compartilhada. O arquivo koma.log gira em 2 MiB com uma cópia. O formato aceita eventos tipados e errno, sem texto livre. A gravação atômica agora cria o temporário de forma exclusiva e sincroniza a pasta após publicar.

Validação com cargo test --workspace --locked e compilação de desenvolvimento. Testes de rotação, permissões, link simbólico e remoção do conteúdo de panic passaram. A fila pode perder eventos se saturar ou se o processo for interrompido. Sem instalação. Para reverter a coleta, retirar a inicialização no despacho e revisar os pontos de registro no núcleo.

## 31/12/2026 · Catálogo de 15 temas · implementado

A revisão visual compartilhada em okami-theme/src/lib.rs mantém ACID e Riot renovados e substitui os demais temas internos. O carregador em okami-core/src/lua_config.rs preserva IDs pessoais e traduz escolhas antigas. O primeiro salvamento sobre preferências existentes guarda overrides.pre-15.lua para restauração.

O teste catalog_contrast_and_resolution verificou os 15 IDs neste aplicativo e contraste mínimo de 4,5 para os pares de texto e fundo avaliados. A inspeção visual de todas as combinações de escala e tema continua pendente.

## 31/12/2026 · Revisão após conferência da sessão

O painel de volumes repetia o tipo em cada linha e mostrava comandos muito grandes. volumes.rs agora agrupa saídas, entradas e aplicativos, destaca o dispositivo padrão e reúne faixa de nível e comandos compactos. O controle continua em incrementos de 5%.

A suíte passou em 170 testes. O backup da instalação anterior permite restaurar o executável. Para o Mado também há cópia da regra Lua na pasta de organização dos projetos.

## 31/12/2026 · Mixer compacto

**Motivo e implementação** — O painel aberto pela barra consumia muita altura. Em app_main.rs a abertura direta de Volumes usa 538 px. Em volumes.rs as linhas, trilhas e espaços ficaram menores, com um ponto para o dispositivo padrão.

**Validação** — Compilação e suíte compartilhada com 170 testes aprovados. Falta conferir visualmente a janela em diferentes escalas. Não houve ajuste real do mixer. A restauração do executável anterior reverte a mudança.

## 31/12/2026 · Identificação no Linux

O executável multicall podia aparecer com o nome genérico ao receber o aplicativo como argumento. O despacho compartilhado em okami-bin/src/main.rs grava o identificador do app no comm da thread principal antes de iniciar os serviços. A interface do Suzu e o serviço de arquivos do Tana têm nomes próprios. Threads de bibliotecas podem manter nomes internos. A suíte passou em 171 testes e a consulta de processos confirmou suzu e suzu-ui em sessão isolada. Reverter pelo backup do executável e reabrir os aplicativos.

## 31/12/2026 · Mixer em cartões

O fundo opaco exclusivo de Volumes destoava das outras abas e novos fluxos só apareciam após atualização manual. app_main.rs e volumes.rs usam fundo transparente e cartões por grupo. Aplicativos aparecem primeiro, com identificação e controle por fluxo. A leitura periódica é limitada à aba e descarta respostas antigas. Conferência visual em Wayland e dois fluxos silenciosos independentes em 25% e 70% via pactl. Apps sem fluxo de reprodução não aparecem. Reversão pelo backup do instalador.


## 01/01/2027 · Revisão das pendências e diagnóstico compartilhado

- Plano e motivo — verificar perda de eventos no encerramento e comportamento sem espaço em disco nos dez aplicativos.
- Implementação — okami-core/src/diagnostics.rs separa a escrita e inclui eventos de rota e perfil do Cho sem nomes de dispositivos ou credenciais.
- Validação — cinco processos encerraram com registros de início e fim. A escrita em /dev/full devolveu ENOSPC. O teste cobre a escrita sem encher o disco da sessão.
- O teste live_audio do mecanismo de áudio compartilhado confirmou fluxos simultâneos em saídas diferentes a 25% e 70%. A interação gráfica do mixer exige conferência separada.
- Reversão — restaurar o executável anterior do backup de instalação e reiniciar o aplicativo.

## 01/01/2027 · Operações específicas

- Plano e motivo — complementar o diagnóstico genérico sem registrar conteúdo pessoal.
- Implementação — volumes.rs registra o resultado de ações de áudio sem identificar aplicativos.
- Validação — 179 testes automáticos passaram no workspace. O resultado não cobre todas as interações com hardware.
- Reversão — restaurar a cópia anterior do binário e reiniciar o aplicativo. A restauração do executável não desfaz mudanças de configuração do sistema.

## 01/01/2027 · Validação gráfica isolada

Cliquei nos controles de dois fluxos silenciosos temporários do painel Volumes. O servidor de áudio confirmou 30% e 70% independentes e dois eventos VolumeChange registraram sucesso.

## 01/01/2027 · Contraste e escala · instalado

- Motivo e implementação — Alguns pares de cores tinham contraste insuficiente. Em crates/okami-theme/src/lib.rs ajustei 12 paletas compartilhadas pelos dez aplicativos. O painel usa PopupSize de okami-ui para respeitar margens. Ampliei os alvos do mixer e das abas e ajustei a navegação reversa por teclado. A janela coube em 640 × 400 sem dispositivos de áudio nessa sessão. O teste independente de dois fluxos passou em outra sessão.
- Validação — 22 pares por tema atingiram 4,5:1 nos 15 temas. O teste de catálogo passou nos dez aplicativos. A verificação das cores base não cobre todas as composições com transparência.
- Reversão — Restaurar o executável de okami-before-riot-f7QLQKdH e reabrir o aplicativo.

## 01/01/2027 · Revisão de pendências · instalada

- Motivo e implementação — A auditoria encontrou em sensors.rs um invólucro SFTP sem chamadas. Removi essa função e mantive a abertura por endereço e caminho explícitos.
- Validação — A suíte passou e a janela de áudio coube em 640 × 400. A integração de áudio independente passou com dois fluxos. Não houve conexão a servidor externo.
- Reversão — Restaurar o executável do backup okami-before-riot-g7gvbrmX e reabrir o aplicativo.

## 01/01/2027 · Terceira etapa Neon · implementada e validada em testes

- Contexto e motivo — Garantir cancelamento dos coletores ao fechar o overlay, timeout TCP dentro do limite de 300 ms e testes determinísticos de descoberta de `hwmon`/GPU AMD e fallback de configuração.
- Comportamento observado — `tcp_open` usava 450 ms e os coletores dependiam apenas do descarte implícito da entidade na próxima atualização de UI.
- Decisão e alteração — Em `crates/okami-koma/src/sensors.rs`, reduzido `TCP_PROBE_TIMEOUT` para 250 ms e extraídas `find_hwmon_temp_in` e `find_dedicated_gpu_dir_in`. Em `crates/okami-koma/src/app_main.rs`, adicionada flag `cancelled: Arc<AtomicBool>` acionada no `Drop` do `KomaView` e verificada nos loops de sensores e clima.
- Validação e limites — 11 testes unitários do `okami-koma` passaram, incluindo árvore `/sys` simulada temporária com sensores ausentes e inválidos, timeout TCP limitado e fallback em `koma.json` corrompido. Confirmação de ações de sessão continua pendente de revisão.
- Reversão — Restaurar o executável `okami` do backup mais recente gerado pelo `integrations/install.sh`.

## 01/01/2027 · Auditoria geral (Etapa 8) · instalada

- Contexto e motivo — Eliminar `.unwrap()` em produção em `crates/okami-koma/src/app_main.rs` (`r.lock().unwrap()`).
- Decisão e alteração — Adotada recuperação graciosa `unwrap_or_else(|e| e.into_inner())` no worker de sensores.
- Validação e limites — Suíte completa do workspace aprovada.
