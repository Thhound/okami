# Myaku · Histórico de contexto

## 31/12/2026 · Planejamento

A referência prioriza diagnóstico, detalhes sob demanda e posição estável das ações.

Referência no [plano da suíte](../plano-okami.md). Registro inicial de contexto. Sem alteração funcional ou teste nesta etapa.

## 31/12/2026 · Diagnóstico técnico compartilhado

O despacho em okami-bin inicializa okami-core/src/diagnostics.rs para myaku. A fila limitada registra início, encerramento normal, panic e erros da gravação atômica compartilhada. O arquivo myaku.log gira em 2 MiB com uma cópia. O formato aceita eventos tipados e errno, sem texto livre. A gravação atômica agora cria o temporário de forma exclusiva e sincroniza a pasta após publicar.

Validação com cargo test --workspace --locked e compilação de desenvolvimento. Testes de rotação, permissões, link simbólico e remoção do conteúdo de panic passaram. A fila pode perder eventos se saturar ou se o processo for interrompido. Sem instalação. Para reverter a coleta, retirar a inicialização no despacho e revisar os pontos de registro no núcleo.

## 31/12/2026 · Catálogo de 15 temas · implementado

A revisão visual compartilhada em okami-theme/src/lib.rs mantém ACID e Riot renovados e substitui os demais temas internos. O carregador em okami-core/src/lua_config.rs preserva IDs pessoais e traduz escolhas antigas. O primeiro salvamento sobre preferências existentes guarda overrides.pre-15.lua para restauração.

O resumo em app_main.rs reúne CPU, memória e rede antes dos detalhes de diagnóstico.

O teste catalog_contrast_and_resolution verificou os 15 IDs neste aplicativo e contraste mínimo de 4,5 para os pares de texto e fundo avaliados. A inspeção visual de todas as combinações de escala e tema continua pendente.

## 31/12/2026 · Revisão de interface GPUI · implementada

A faixa anterior repetia o consumo de RAM. app_main.rs reúne carga, maior consumidor de memória e tráfego com atalhos para detalhes. A abertura e a leitura de métricas foram conferidas no Wayland. O alerta usa o limiar de 90% e não determina a causa de lentidão.

A suíte compartilhada passou em 167 testes. Ainda falta conferir todas as escalas. Para reverter a interface, restaurar o executável anterior do backup da instalação.

## 31/12/2026 · Correções e testes de regressão

Em app_main.rs, uma leitura isolada acima do limiar recebia o mesmo alerta de uma carga persistente. O diagnóstico distingue pico e cinco amostras consecutivas em 90% ou mais. A faixa destaca o maior consumidor de CPU durante o alerta se a memória estiver abaixo do limiar. A compilação passou. Não foi gerada carga artificial.

A suíte compartilhada passou em 170 testes. A reversão do código pode ser feita pelo backup do instalador.

## 31/12/2026 · Identificação no Linux

O executável multicall podia aparecer com o nome genérico ao receber o aplicativo como argumento. O despacho compartilhado em okami-bin/src/main.rs grava o identificador do app no comm da thread principal antes de iniciar os serviços. A interface do Suzu e o serviço de arquivos do Tana têm nomes próprios. Threads de bibliotecas podem manter nomes internos. A suíte passou em 171 testes e a consulta de processos confirmou suzu e suzu-ui em sessão isolada. Reverter pelo backup do executável e reabrir os aplicativos.


## 01/01/2027 · Revisão das pendências e diagnóstico compartilhado

- Plano e motivo — verificar perda de eventos no encerramento e comportamento sem espaço em disco nos dez aplicativos.
- Implementação — okami-core/src/diagnostics.rs separa a escrita e inclui eventos de rota e perfil do Cho sem nomes de dispositivos ou credenciais.
- Validação — cinco processos encerraram com registros de início e fim. A escrita em /dev/full devolveu ENOSPC. O teste cobre a escrita sem encher o disco da sessão.
- O alerta de CPU em app_main.rs foi isolado para testar o limiar de cinco leituras seguidas em pelo menos 90%. Séries sintéticas confirmaram o limiar. Falta medir sob carga real.
- Reversão — restaurar o executável anterior do backup de instalação e reiniciar o aplicativo.

## 01/01/2027 · Operações específicas

- Plano e motivo — complementar o diagnóstico genérico sem registrar conteúdo pessoal.
- Implementação — app_main.rs registra a confirmação de uma ação de processo sem PID ou nome. A confirmação não indica sucesso do sinal.
- Validação — 179 testes automáticos passaram no workspace. O resultado não cobre todas as interações com hardware.
- Reversão — restaurar a cópia anterior do binário e reiniciar o aplicativo. A restauração do executável não desfaz mudanças de configuração do sistema.

## 01/01/2027 · Validação gráfica isolada

Com um núcleo sob carga sustentada e prioridade reduzida, a interface mostrou o processo e atualizou o gráfico. O teste não saturou o computador para atingir o alerta global de 90%.

## 01/01/2027 · Contraste e escala · instalado

- Motivo e implementação — Alguns pares de cores tinham contraste insuficiente. Em crates/okami-theme/src/lib.rs ajustei 12 paletas compartilhadas pelos dez aplicativos. Esta revisão do aplicativo se limita à paleta compartilhada.
- Validação — 22 pares por tema atingiram 4,5:1 nos 15 temas. O teste de catálogo passou nos dez aplicativos. A verificação das cores base não cobre todas as composições com transparência.
- Reversão — Restaurar o executável de okami-before-riot-f7QLQKdH e reabrir o aplicativo.

## 01/01/2027 · Revisão de pendências · instalada

- Motivo e implementação — O limiar de CPU só tinha amostras sintéticas. O teste opcional live_core_warning em app_main.rs usa o coletor real no núcleo indicado por OKAMI_BUSY_CORE.
- Validação — Passou com carga limitada a um núcleo e cinco leituras consecutivas altas. Não mede o alerta visual com carga global de 90%.
- Reversão — Restaurar o executável do backup okami-before-riot-g7gvbrmX e reabrir o aplicativo.

## 01/01/2027 · Terceira etapa Neon · implementada e validada em testes

- Contexto e motivo — Cobrir com testes diretos o parser de `/proc/<pid>/stat` com espaços/parênteses aninhados, cálculo de `/proc/meminfo` sem underflow, descoberta de GPU/hwmon tolerante a arquivos vazios e proteção contra PID reciclado.
- Comportamento observado — As verificações existiam em produção, mas faltavam funções puras e testes isolados reproduzindo os cenários extremos da revisão Neon.
- Decisão e alteração — Em `crates/okami-myaku/src/system.rs`, extraídas `parse_proc_stat_start_time`, `parse_meminfo` e `find_gpu_dir_in`, com quatro novos testes unitários (incluindo processo descartável real para validar recusa de `start_time` divergente).
- Validação e limites — 23 testes unitários do `okami-myaku` passaram (1 ignorado por exigir núcleo sob carga). Desacoplamento de consultas do Hyprland para `WmBackend` permanece para a etapa de arquitetura.
- Reversão — Restaurar o executável `okami` do backup mais recente gerado pelo `integrations/install.sh`.

## 02/01/2027 · Wave 3 · Modularização de `app_main.rs` · implementada e validada

- Contexto e motivo — Reduzir o monólito `crates/okami-myaku/src/app_main.rs` (4.131 linhas) em submódulos coesos sem alterar comportamento nem a API pública.
- Decisão e alteração — Extraídos `src/app_main/charts.rs`, `src/app_main/process_table.rs` e `src/app_main/tabs.rs`, reduzindo `app_main.rs` para 1.708 linhas (-59%).
- Validação e limites — `cargo test -p okami-myaku --locked` aprovado (23 passed, 1 ignored, 0 failed, 0 avisos).
- Reversão — Restaurar `okami` do backup gerado pelo `integrations/install.sh` ou reverter o commit da Wave 3.
