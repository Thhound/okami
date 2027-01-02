# Cho · Histórico de contexto

## 31/12/2026 · Planejamento

A bancada atual cobre parte dos ajustes. Migrar para oito abas e 31 painéis mantendo os serviços.

Referência no [plano da suíte](../plano-okami.md). Registro inicial de contexto. Sem alteração funcional ou teste nesta etapa.

## 31/12/2026 · Diagnóstico técnico compartilhado

O despacho em okami-bin inicializa okami-core/src/diagnostics.rs para cho. A fila limitada registra início, encerramento normal, panic e erros da gravação atômica compartilhada. O arquivo cho.log gira em 2 MiB com uma cópia. O formato aceita eventos tipados e errno, sem texto livre. A gravação atômica agora cria o temporário de forma exclusiva e sincroniza a pasta após publicar.

Validação com cargo test --workspace --locked e compilação de desenvolvimento. Testes de rotação, permissões, link simbólico e remoção do conteúdo de panic passaram. A fila pode perder eventos se saturar ou se o processo for interrompido. Sem instalação. Para reverter a coleta, retirar a inicialização no despacho e revisar os pontos de registro no núcleo.

## 31/12/2026 · Catálogo de 15 temas · implementado

A revisão visual compartilhada em okami-theme/src/lib.rs mantém ACID e Riot renovados e substitui os demais temas internos. O carregador em okami-core/src/lua_config.rs preserva IDs pessoais e traduz escolhas antigas. O primeiro salvamento sobre preferências existentes guarda overrides.pre-15.lua para restauração.

A bancada em board.rs distribui 31 painéis em oito abas com busca e prévia local. Alguns controles continuam abrindo editores especializados. O popup em keyboard.rs usa GPUI e xkbcommon. Os testes conferem 107 teclas, símbolos e Shift. O editor de rede ganhou IPv6 e rotas com checkpoint em perfil ativo. Falta validar reversão em rede de laboratório.

O teste catalog_contrast_and_resolution verificou os 15 IDs neste aplicativo e contraste mínimo de 4,5 para os pares de texto e fundo avaliados. A inspeção visual de todas as combinações de escala e tema continua pendente.

## 31/12/2026 · Revisão de interface GPUI · implementada

A bancada deixava controles atrás de atalhos e espaço ocioso ao lado dos temas. board.rs e app_main.rs agora distribuem os painéis em colunas e permitem escolher ícones, papéis de parede, temas por app, volumes e associações antes de Aplicar. As oito abas foram abertas no Wayland. O teste de ícones cobre reversão. Editores especializados conservam ações próprias.

A suíte compartilhada passou em 167 testes. Ainda falta conferir todas as escalas. Para reverter a interface, restaurar o executável anterior do backup da instalação.

## 31/12/2026 · Integração dos editores na bancada

Os editores substituíam a área de conteúdo e o retorno por uma entrada direta podia abrir Personalização em vez do grupo correspondente. Em app_main.rs e board.rs, cada entrada passa a identificar seu grupo e a compartilhar a rolagem com os painéis. A busca global é acessível com Ctrl+F. Ctrl+Enter confirma os rascunhos da bancada. O filtro local de pacotes não deve interferir no retorno de outros editores. A galeria e os serviços deixam de repetir geometria e teclado quando acessados pelos painéis.

A suíte Rust passou em 168 testes, incluindo a associação entre grupos e editores. Abertura dos oito grupos conferida em Wayland. Os editores especializados continuam com comandos próprios e operações imediatas. Não se alteraram perfis de rede reais nem se removeram pacotes durante a validação. A reversão usa a cópia do executável criada pelo instalador.

## 31/12/2026 · Correções e testes de regressão

Os controles de volume por aplicativo e de associações MIME em app_main.rs agora compartilham os rascunhos de board.rs com Aplicar e Descartar. O botão de fechar saía da área útil a 200% no XWayland. O cabeçalho compacto reduz o texto. Em network.rs, perfis Wi-Fi compatíveis podem exigir PMF sem modificar credenciais. O salvamento de perfis ativos verifica a permanência do UUID. O teste de perda de conectividade com nmcli e busctl simulados confirmou CheckpointRollback. O modo offline do nmcli aceitou PMF obrigatório. Falta validar em ponto de acesso de laboratório.

A suíte compartilhada passou em 170 testes. A reversão do código pode ser feita pelo backup do instalador.

## 31/12/2026 · Revisão após conferência da sessão

A grade antiga em board.rs empilhava papéis de parede sob tipografia. A distribuição agora usa 2, 4 ou 6 unidades com cálculo dos pesos da referência HTML. Densidade e ícones monocromáticos têm prévia e persistência em cho-layout.lua. Mantidos os 15 temas e os editores especializados. Os testes verificam preenchimento das linhas e a ordem das duas primeiras duplas.

A suíte passou em 170 testes. O backup da instalação anterior permite restaurar o executável. Para o Mado também há cópia da regra Lua na pasta de organização dos projetos.

## 31/12/2026 · Bancada única

**Motivo e decisão** — A rota direta ainda montava um editor completo antes da grade e bloqueava a busca global. O plano foi manter as oito abas de grupos e remover a segunda árvore de telas, preservando as operações dos serviços.

**Implementação** — Em app_main.rs e board.rs foram removidos os renderizadores das telas antigas, o retorno ao editor e os estados duplicados. A grade incorpora diagnóstico e perfis de rede, monitores com reversão, dispositivos e rotas de áudio, serviços, pacotes paginados e temas por aplicativo. A busca inclui os pacotes. Ações operacionais como silenciar, selecionar a saída e reiniciar serviços continuam imediatas. A edição de perfis e os relatórios preservam suas janelas de confirmação e consulta.

**Validação** — Os 170 testes do workspace passaram. O simulador de monitor passou em confirmação, falha e expiração. Conferência visual em janela de Personalização, Áudio e Conectividade. Sem mudança real de perfis de rede, remoção de pacotes ou troca de modos de vídeo. Não foi feita a matriz completa de escalas em hardware real.

**Instalação e reversão** — A versão otimizada passou nos 13 atalhos de abertura e fechamento, no teclado virtual e nos 15 temas para 10 apps. O executável instalado é idêntico ao testado. Para reverter, restaurar o executável okami do backup okami-before-riot-oQxfXo5v.

## 31/12/2026 · Grade e controles integrados

**Motivo** — Alturas desiguais deixavam espaços entre cartões. O botão de rede ainda iniciava o editor GTK e os menus de monitor escondiam as alternativas.

**Implementação** — board.rs organiza os grupos em colunas independentes quando há largura, simplifica a busca, introduz amostras de tema e amplia os dados de sistema. app_main.rs coloca a edição de perfis existentes no fluxo do painel, agrupa modos por resolução e limita a área de texto dos serviços. packages.rs usa os dados locais do Pacman para somar tamanhos e indicar dependências e riscos. A classificação é indicativa. tailscale.rs lista nós e opções de set disponíveis localmente, exceto o aceite automático de risco. A execução é individual, com revisão no terminal.

**Validação** — 170 testes passaram. Conferência em janela da grade, consulta de pacotes e leitura do Tailscale. Sem alterar a rede ou remover pacotes. Não há criação e exclusão de perfis no formulário. Reverter restaurando o binário anterior do instalador.

## 31/12/2026 · Identificação no Linux

O executável multicall podia aparecer com o nome genérico ao receber o aplicativo como argumento. O despacho compartilhado em okami-bin/src/main.rs grava o identificador do app no comm da thread principal antes de iniciar os serviços. A interface do Suzu e o serviço de arquivos do Tana têm nomes próprios. Threads de bibliotecas podem manter nomes internos. A suíte passou em 171 testes e a consulta de processos confirmou suzu e suzu-ui em sessão isolada. Reverter pelo backup do executável e reabrir os aplicativos.

## 31/12/2026 · Áudio e ciclo de vida dos perfis

audio.rs fornece ao Koma leitura leve e identificação alternativa quando falta o nome do aplicativo. Teste de dois fluxos homônimos aprovado. Em network.rs, app_main.rs e board.rs o editor permite criar Ethernet ou Wi-Fi pessoal WPA sem ativação automática e excluir perfil inativo por UUID após confirmação e nova consulta. O nmcli aceitou a configuração Wi-Fi em modo offline. Sem alteração de perfis reais. A reversão do executável não desfaz operações de rede confirmadas pelo usuário.


## 01/01/2027 · Revisão das pendências e diagnóstico compartilhado

- Plano e motivo — verificar perda de eventos no encerramento e comportamento sem espaço em disco nos dez aplicativos.
- Implementação — okami-core/src/diagnostics.rs separa a escrita e inclui eventos de rota e perfil do Cho sem nomes de dispositivos ou credenciais.
- Validação — cinco processos encerraram com registros de início e fim. A escrita em /dev/full devolveu ENOSPC. O teste cobre a escrita sem encher o disco da sessão.
- O mixer agora mantém a saída por fluxo como rascunho, verifica a rota ao aplicar e preserva os dados da placa. Ações imediatas receberam rótulos e controles ganharam foco e alvos maiores em board.rs e app_main.rs. network.rs cria perfis inativos WPA3, OWE, PEAP e TTLS sem armazenar senha. tailscale.rs lê preferências permitidas e mantém confirmação no terminal. Validação offline com nmcli e dois fluxos silenciosos reais em saídas distintas. Falta conectar a uma rede de teste.
- Reversão — restaurar o executável anterior do backup de instalação e reiniciar o aplicativo.
- Teste complementar — 13 atalhos e alternância do teclado passaram na sessão gráfica.

## 01/01/2027 · Operações específicas

- Plano e motivo — complementar o diagnóstico genérico sem registrar conteúdo pessoal.
- Implementação — O editor não aceitava certificados locais. network.rs e app_main.rs oferecem EAP-TLS, CA própria e troca explícita da autenticação de Wi-Fi inativo. A troca remove credenciais antigas. O teste wifi_offline passou por seis modos com nmcli offline e certificado temporário. board.rs e tailscale.rs validam rotas CIDR, porta, endereços e nome do host. Sem conexão real ou alteração do Tailscale.
- Validação — 179 testes automáticos passaram no workspace. O resultado não cobre todas as interações com hardware.
- Reversão — restaurar a cópia anterior do binário e reiniciar o aplicativo. A restauração do executável não desfaz mudanças de configuração do sistema.

## 01/01/2027 · Validação gráfica isolada

Na tela de áudio, conferi a geometria de 150 capturas em Sway isolado, combinando 15 temas, cinco escalas de 100% a 200%, janela de 720 × 450 e tela cheia. Conferi visualmente uma amostra. O teclado virtual avançou foco com Tab e ativou Conectividade com Enter. Digitou em Tana e Fumi e fechou pelo botão. A matriz não certifica contraste em todos os controles.

## 01/01/2027 · Contraste e escala · instalado

- Motivo e implementação — Alguns pares de cores tinham contraste insuficiente. Em crates/okami-theme/src/lib.rs ajustei 12 paletas compartilhadas pelos dez aplicativos. O tamanho fixo cortava as teclas nas extremidades. Em keyboard.rs o teclado acompanha a área lógica e abrevia rótulos. No Fumi isolado, digitação, seta esquerda e fechamento passaram. Em oito abas, 1.200 capturas passaram nos critérios automáticos de geometria e conteúdo. A inspeção visual foi amostral. Em tests/network_checkpoint.rs, o NetworkManager isolado recuperou a rota ativa e a salva após perda simulada da conexão.
- Validação — 22 pares por tema atingiram 4,5:1 nos 15 temas. O teste de catálogo passou nos dez aplicativos. A verificação das cores base não cobre todas as composições com transparência.
- Reversão — Restaurar o executável de okami-before-riot-f7QLQKdH e reabrir o aplicativo.

## 01/01/2027 · Revisão de pendências · instalada

- Motivo e implementação — Em 640 × 400 as 21 colunas comprimiam as teclas. keyboard.rs deriva duas camadas do mapa ABNT2 nas larguras abaixo de 896 px. As setas ficam à direita na camada principal e ambas têm fechamento.
- Validação — Cobertura dos códigos, troca 123/ABC, digitação, seta e fechamento passaram em sessão privada. Abaixo de 640 × 400 não há garantia de 40 px.
- Reversão — Restaurar o executável do backup okami-before-riot-g7gvbrmX e reabrir o aplicativo.

## 01/01/2027 · Terceira etapa Neon · implementada e validada em testes

- Contexto e motivo — Validar parâmetros de vídeo antes de aplicar ao compositor e garantir o encerramento dos medidores `parec` e da descoberta Bluetooth ao fechar o painel.
- Comportamento observado — `build_monitor_spec` não protegia contra `NaN`/valores `<= 0` fora do `clamp`, e `close_window`/`Drop` não encerravam explicitamente `meters` nem chamavam `StopDiscovery`.
- Decisão e alteração — Em `crates/okami-cho/src/display_visual.rs`, adicionada `validate_monitor_params` e guarda contra escala não finita. Em `crates/okami-cho/src/bluetooth.rs`, adicionada `stop_discovery()`. Em `crates/okami-cho/src/app_main.rs`, `close_window` e `Drop for ChoView` encerram `meters` e disparam `stop_discovery`.
- Validação e limites — 27 testes unitários do `okami-cho` passaram, incluindo rejeição de resoluções, taxas e escalas inválidas. Sem adaptador Bluetooth físico nesta máquina para teste de rádio real.
- Reversão — Restaurar o executável `okami` do backup mais recente gerado pelo `integrations/install.sh`.

## 01/01/2027 · Quinta etapa Neon · implementada e validada em testes

- Contexto e motivo — Iniciar a migração das chamadas diretas ao `hyprctl` para a abstração `WmBackend` em `okami-core`.
- Decisão e alteração — Em `crates/okami-cho/src/display_visual.rs` (`read_hypr_monitors`, `apply_monitor_spec`) e `crates/okami-cho/src/system_input.rs` (`InputSettings::save_and_apply`), as consultas e `eval` passaram a usar `okami_core::wm::default_backend()`.
- Validação e limites — 27 testes unitários do `okami-cho` passaram. Chamadas secundárias de diagnóstico/reload e wallpaper ainda usam comandos diretos e serão migradas na etapa seguinte.
- Reversão — Restaurar `okami` do backup mais recente gerado pelo `integrations/install.sh`.

## 01/01/2027 · Sexta etapa Neon · implementada e validada em testes

- Contexto e motivo — Isolar consultas de pacotes atrás de `PackageBackend` e garantir redação de credenciais de Wi-Fi em logs/erros.
- Decisão e alteração — Em `crates/okami-cho/src/packages.rs`, adicionados `PackageBackend` e `PacmanBackend`. Em `crates/okami-cho/src/network.rs`, adicionada `redact_credentials` com teste `logs_and_errors_never_leak_wifi_password`.
- Validação e limites — 28 testes unitários do `okami-cho` passaram na suíte completa do workspace.
- Reversão — Restaurar `okami` do backup mais recente gerado pelo `integrations/install.sh`.

## 01/01/2027 · Reforma editorial · implementação em andamento

- Referência — [Reforma do Okami · Wave 2](../log-reforma-okami.md).
- Planejamento e motivo — Facilitar a leitura dos ajustes e distinguir alterações em rascunho usando os recursos compartilhados de `okami-theme` e `okami-ui`.
- Comportamento observado — A coleta síncrona de dados de `/proc` durante a renderização pode atrasar a interface. O impacto em tempo de quadro ainda não foi medido.
- Implementação — Em `crates/okami-cho/src/`, a revisão de `app_main.rs`, `board.rs`, `helpers.rs` e `theme.rs` abrange a coluna única centralizada, listas agrupadas, resposta ao ponteiro e ao foco, filete Hanko de rascunho, galeria editorial e retirada das leituras síncronas de `/proc` de `render()`.
- Validação e limites — Os 6 testes de `okami-theme` passaram na Wave 1. A integração visual do Cho ainda aguarda validação.
- Pendências e reversão — Compilar, instalar e conferir os estados interativos e a coleta de dados. Para reverter, restaurar o executável `okami` do backup anterior à reforma gerado por `integrations/install.sh` e reabrir o Cho.
