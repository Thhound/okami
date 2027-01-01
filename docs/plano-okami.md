# Okami · Plano de evolução de 31/12/2026

Este plano atualiza as decisões de interface e temas de [plano.md](plano.md). O diagnóstico é por leitura de código. As rodadas abaixo ainda não foram executadas.

## 1. Contrato da suíte e histórico

Rust para lógica, serviços e integração, GPUI para interface e Lua para configuração e Hyprland. HTML e capturas são referências visuais. Preservar comportamento existente durante a migração. O teclado atual em C/GTK é uma exceção a eliminar. Migrar para Rust/GPUI, mantendo a camada Wayland sem roubar foco, ABNT2 com 107 teclas, modificadores, setas, bloco numérico e Fechar. Só retirar o auxiliar quando o substituto passar nos testes de digitação e foco.

Cada mudança atualiza o [histórico](contexto/README.md) dos apps afetados na mesma revisão. Separar decisões humanas de diagnóstico automático. Implementar em okami-core um coletor Rust compartilhado, inicializado pelo executável e identificado por app. Usar $XDG_STATE_HOME/okami/<app>.log ou ~/.local/state/okami, arquivo atual e uma cópia de até 2 MiB cada. Diretório privado, arquivos 0600, rotação coordenada entre processos, fila limitada fora da thread GPUI. Registrar data, versão, operação, resultado, errno e identificador do evento. Hook de panic único, sem payload bruto. Excluir texto, caminhos pessoais, IPs, credenciais e argumentos. Testar concorrência, rotação, disco cheio, privacidade e encerramento. Não deixar uma falha no log impedir a abertura do app.

## 2. Tana antes da reforma visual

Limitar a correção funcional a crates/okami-tana. Tratar o coletor compartilhado em revisão separada. Preservar [TANA-LOG.md](TANA-LOG.md). Priorizar integridade, recuperação e responsividade, nessa ordem.

### Rodada 1 · Transferências

- fs_ops.rs, rename_new e move_new. Manter RENAME_NOREPLACE. EINVAL também pode significar operação inválida. Evitar checar existência e depois renomear com substituição. Só aceitar alternativa com garantia de criação exclusiva e semântica compatível. Se indisponível, preservar a origem e explicar a limitação. Simular EINVAL, ENOSYS, EOPNOTSUPP e criação concorrente do destino.
- EXDEV já copia em área temporária, verifica conteúdo, publica e remove item a item. Sincronizar diretórios necessários e o pai do destino antes de limpar a origem. Se falhar após publicar, manter o destino e informar o que sobrou. Representar publicação e limpeza separadamente no resultado e no histórico. Revalidar identidade dos diretórios sem comparar timestamps alterados pela própria remoção dos filhos. Nunca apagar recursivamente a origem.
- Já há rejeição de especiais na cópia e create_new na criação. Testar FIFO, socket, link quebrado, cancelamento com subpasta 0555, arquivos novos na origem e falha de limpeza. Diferenciar renomeação local de leitura de um FIFO. Revisar erros ignorados em cleanup_stage.

### Rodada 2 · Reversibilidade

- execute_undo_op e tests/transfers.rs já cobrem itens pendentes. Revalidar conflitos em renomear, mover e restaurar. A lixeira usa o caminho do link. Testar link relativo, quebrado e nomes não UTF-8, pois há conversão com perda em to_string_lossy.
- batch_rename.rs já usa duas fases e tem teste de corrida. Capturar erros ignorados ao reverter ambas as fases e devolver o mapa dos itens recuperáveis. Injetar falha na própria reversão. Confirmar que Ctrl+Z mantém apenas os pendentes.

### Rodada 3 · Edição, monitoramento e persistência

- text_input.rs usa chars. Migrar todos os índices de cursor e seleção para grafemas com unicode-segmentation, incluindo inserções que juntam grafemas. Testar NFD, emoji familiar, setas, Backspace e Delete. Reaproveitar os casos no Fumi.
- watch.rs retorna Option. Distinguir limite de inotify, permissão, falha parcial e montagem remota sem eventos confiáveis. Permitir atualizar ao recuperar foco e manualmente. Não deduzir montagem remota apenas por errno. Auditar I/O bloqueante nos callbacks GPUI.
- config.rs já chama okami_core::atomic::write_atomic_str, com temporário, sync_all e rename. Verificar durabilidade do diretório pai, concorrência e propagação de erros antes de alterar o helper. Integrar o coletor e testar com XDG isolado.

### Rodada 4 · FileManager1

- file_manager.rs já converte URLs locais e testa espaços, acentos e esquemas externos. Trocar o prazo fixo de 30 s por inatividade renovável em ShowItems e ShowFolders. Não encerrar durante despacho. Testar em dbus-run-session com prazo de 500 ms, duas chamadas separadas por 350 ms e encerramento após a última. Cobrir lote misto sem abertura parcial indevida.

### Critérios para avançar

Registrar a linha de base e repetir cargo test -p okami-tana --locked a cada rodada. Usar raiz exclusiva /tmp/tana-test-XXXXXX, HOME e XDG descartáveis e toolchain isolada dos dados pessoais. Auditar caminhos fixos antes de rodar. Atualizar Cargo.lock deliberadamente se a dependência de grafemas exigir. Executar cargo fmt --all --check e registrar divergências preexistentes separadamente. Guardar comando, resultado, arquivo, função e teste no histórico. Não avançar com regressão. Validar depois em volumes locais distintos, exFAT, SFTP/GVfs e NFS, falha de energia em ambiente descartável e outros compositores.

## 3. Fumi e temas compartilhados

- Fumi primeiro entre as correções de interface. Ctrl+A seleciona tudo. Shift com setas, Home e End mantém âncora. Testar seleção reversa, cópia, substituição, exclusão, desfazer, acentos e emojis. Preservar notas e migração.
- Catálogo de 15 temas internos. Manter IDs acid e riot. Renovar ACID com grafite, verde-lima e superfícies neutras. Renovar Riot com fundo vinho escuro, vermelho coral e texto claro. Reservar destaque para foco, seleção e ações. Diferenciar erros por ícone e texto.
- Treze propostas novas extraídas do HTML do Cho. Catppuccin Mocha, Catppuccin Latte, Gruvbox, Nord, Dracula, Tokyo Night, Rosé Pine, One Dark, Solarized Light, Kanagawa, Nightfox, Ayu Dark e GitHub Dark. Retirar os outros nove internos, inclusive Everforest e Rosé Pine Dawn. Preservar temas pessoais em Lua fora da contagem. Migrar IDs antigos globais e por app com backup, equivalentes claros ou escuros e reversão. Testar 15 IDs únicos, contraste, foco e legibilidade em todos os apps.

## 4. Cho e demais interfaces

Refazer a camada visual do Cho em GPUI com referência no HTML e na linguagem do Mado e Koma. Reaproveitar serviços Rust. A organização por abas substitui a grade global de favoritos. Painéis visíveis dentro do grupo, busca entre grupos, cabeçalho e rodapé fixos, uma rolagem, sem lateral. Usar larguras proporcionais, bordas de 1 px, ícones monocromáticos, sem gradientes ou cartões aninhados. Validar janela e tela cheia, 1280×720, escalas de 100% a 200%, teclado e alvos de 40 px.

| Aba | Painéis |
|---|---|
| Personalização | Aparência, Tipografia, Papéis de parede, Ícones |
| Áudio | Saída, Entrada, Mixer, Visualizador |
| Conectividade | Rede, Bluetooth, Tailscale |
| Dispositivos | Monitores, Mouse, Teclado |
| Sistema | Energia, Sessão, Serviços, Atalhos |
| Aplicativos | Padrões, Terminal, Pacotes |
| Okami | Obi, Koma, Suzu, Mado, Tana, Fumi, Myaku |
| Informações | Usuário, Sistema, Sobre |

Entregar primeiro Personalização e Áudio para validar o padrão. Depois Conectividade e Dispositivos, Sistema e Aplicativos, Okami e Informações. Os 31 painéis devem usar dados reais ou informar indisponibilidade. Busca e troca de aba preservam rascunhos. Prévia local de tema, Aplicar e Descartar globais, erros por opção e confirmação de rota efetiva. Manter reversão de tela em 10 s. Rede nativa por NetworkManager com perfis, IPv4/IPv6, DNS, rotas, segurança e reversão ao perder conectividade. Separar ações imediatas explicitamente confirmadas, como remover pacotes. Remover telas antigas apenas após verificar paridade, atalhos e abertura direta.

Depois migrar Mado para Moldura, Tana para Bancada + Trilho e Myaku para diagnóstico primeiro, detalhes por demanda e ações estáveis. Confirmar as variantes pelas capturas antes de substituir telas. Validar integração com Obi, Koma e Suzu, sem regressões no controle de volume e notificações.

## Verificação de 31/12/2026

Catálogo concluído com 15 temas internos. A suíte Rust passou em 166 testes. O teste de integração test-themes.sh confirmou a persistência das 15 escolhas globais e a definição e remoção de preferências para os dez aplicativos no executável de produção, usando diretório temporário. Foram conferidos seis atalhos do Cho e a abertura e o fechamento do teclado no Wayland. Suzu passou nos testes de temporizador e de abertura após troca do executável. A proteção de tela passou nos cenários de confirmação, falha e expiração com compositor simulado.

A revisão de interface continua parcial. Há editores especializados com aplicação própria. Faltam inspeção visual em todas as escalas, paridade de segurança dos perfis de rede e teste de perda de conexão em ambiente controlado. A validação de contraste cobre os pares definidos em okami-theme e não substitui a inspeção das telas.

## Processo de conclusão das interfaces · 31/12/2026

1. Auditar as entradas do Cho. Mapear os 12 editores e a bancada para os oito grupos e identificar controles com aplicação própria.
2. Unificar a área de trabalho. Manter rolagem única, grupo correto, retorno, busca e rascunhos. Distinguir operações imediatas das alterações em espera.
3. Verificar no Wayland as oito abas, as entradas diretas e o teclado. Conferir a abertura das demais interfaces reformuladas.
4. Rodar a suíte Rust e as integrações de temas e notificações. Instalar somente após aprovação dos testes, com cópia recuperável e comparação do executável.

### Resultado do processo

As quatro etapas foram executadas. O teste de sessão confirmou abertura e fechamento das 13 entradas e do teclado. As oito abas e as janelas de Mado, Myaku e Tana abriram no Wayland. Passaram os 168 testes Rust, a proteção de tela simulada, o catálogo de temas e os testes isolados do Suzu. O instalador preservou o executável anterior e a comparação binária dos quatro comandos passou. Estes testes não cobrem a matriz completa de escalas nem uma desconexão de rede real.
