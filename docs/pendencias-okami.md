# Okami · revisão de 01/01/2027

Referências em [plano de evolução](plano-okami.md) e [históricos dos aplicativos](contexto/README.md). Esta lista separa implementação de validação. O workspace passou em 185 testes automáticos. Os cinco testes de integração que exigem recursos locais passaram em execuções separadas. O catálogo passou na integração com 15 temas e 10 aplicativos.

## Preparação da versão 1.0

A [revisão técnica do Neon](revisao-neon.md) organiza 111 critérios e testes por aplicativo. A primeira etapa instalou proteções no Fumi, Miru e Suzu. A segunda etapa cobre gravação assíncrona das notas, busca Unicode no Mado e reconexão do Obi. Ainda faltam medição de memória prolongada e controle da taxa de notificações.

## Entregas verificadas

- Os dez aplicativos têm histórico e arquivo de log técnico. O ponto de entrada atribui nomes aos processos. Threads de bibliotecas podem ter nomes próprios.
- ACID e Riot foram renovados e o catálogo inclui mais 13 temas. A revisão mais recente do Cho definiu oito abas e 31 painéis. A ideia anterior de uma grade global fixável foi substituída por esse desenho.
- Cho inclui teclado virtual ABNT2 com direcionais e fechamento, perfis de rede, controle de monitores com reversão, Tailscale via terminal, pacotes por categoria, tamanho e risco estimado.
- A Waybar abre Koma em Volumes. Koma distingue fluxos de reprodução e usa cartões. Hibiki mostra o volume. Mado, Tana e Myaku receberam revisões visuais, com validação parcial.
- Fumi tem seleção, edição por grafemas e testes contra reaparecimento de notas excluídas. Miru separa visualização, captura e anotação. O menu do Obi usa GPUI.
- Tana tem testes de movimentos, conflitos, desfazer, nomes Unicode, monitoramento, persistência e FileManager1. F3 e o acesso por ShowItems foram conferidos nesta revisão.
- Suzu recebeu monitor de USB, Bluetooth e conectividade. A queda e o retorno da rede foram simulados em barramento isolado.

## Revisão de implementação e testes

- **Cho e Koma** — No Cho, o volume e a saída de cada fluxo ficam pendentes até Aplicar. Descartar limpa ambos. O programa verifica aplicativo, destino e rota efetiva e mantém a seleção quando não consegue confirmá-la. Silenciar, definir dispositivo padrão e reiniciar serviços têm efeito imediato. O teste [live_audio](../crates/okami-cho/tests/live_audio.rs) usou duas saídas reais e dois fluxos silenciosos, a 25% e 70%. Testou o mecanismo compartilhado, sem clicar no Koma.
- **Rede** — Criação sem ativação automática de perfis pessoais WPA2 e WPA3, OWE, PEAP com MSCHAPv2 e TTLS com PAP. O Cho também cria perfis EAP-TLS e permite substituir a autenticação de perfis Wi-Fi inativos pelo UUID. A confirmação remove credenciais salvas e preserva o SSID. Os modos corporativos exigem identidade e domínio, aceitam CA própria ou do sistema e não gravam a senha. O [teste offline](../crates/okami-cho/tests/wifi_offline.rs) passou pelos seis formatos com certificado temporário e verificou a remoção de dados de autenticação incompatíveis. O Tailscale consulta preferências conhecidas, oferece seletores booleanos e de netfilter e valida portas, endpoints IPv4 e IPv6, nomes e rotas CIDR. Há atalhos para seleção automática do nó de saída e da porta de retransmissão. A confirmação continua no terminal. Valores ausentes ficam sem confirmação.
- **Interface** — Ampliação de alvos para 40 px, foco visível e quebra de linhas em grupos de ações do Cho. Os 13 atalhos do Cho abriram e fecharam, e o teclado virtual alternou entre ativo e inativo. A reversão de vídeo passou nos cenários simulados de confirmação, encerramento inesperado e tempo esgotado.
- **Tana** — F3 abriu e fechou a divisão preservando 37,1% em uma configuração temporária. A resolução do caminho inicial, a leitura da configuração e a restauração dos favoritos agora rodam em segundo plano. No [teste de sessão](../integrations/test-tana-large.sh) com 10 mil arquivos, a janela apareceu em 594 ms e quatro alternâncias de F3 foram gravadas em 10 a 11 ms cada. A medição não inclui a renderização completa de cada quadro. A leitura de caminho digitado foi para segundo plano e o arraste usa metadados da listagem. Passaram a ordenação de 10 mil entradas, ShowItems e o [teste entre volumes](../crates/okami-tana/tests/cross_volume.rs). A remoção da origem foi impedida por permissões após a publicação e as duas cópias permaneceram intactas.
- **Mado, Myaku e Suzu** — Cinco ciclos de abertura e fechamento do Mado passaram. O Myaku distingue picos de cinco leituras altas consecutivas em teste sintético. No teste isolado do Suzu os seis avisos ativos expiraram e o histórico permaneceu.
- **Miru** — O grim capturou uma região de 32 × 32. Com geometria fixa e cópia redirecionada, o PNG salvo coincidiu byte a byte com o enviado para cópia.
- **Diagnóstico** — Os dez aplicativos registram eventos próprios de operação sem conteúdo de notas, caminhos, nomes de dispositivos ou credenciais. Os históricos detalham quais ações registram tentativa, confirmação ou resultado. Cinco processos registraram início e fim no mesmo log. A escrita em /dev/full retornou ENOSPC. A verificação não esgotou o armazenamento do computador.

## Validação em sessões Wayland isoladas

- **Tana** — O documento previa grade, mas só havia lista e Recentes. Em app_main.rs adicionei a alternância Grade/Lista em diretórios, colunas conforme espaço disponível, navegação por setas e reutilização dos eventos de seleção e arraste. A escolha vale na janela atual. Em navigation.rs, corrigi a posição da rolagem ao renomear e o estado de leitura pendente. A pausa do servidor SFTP exibia Pasta vazia antes da resposta. A versão corrigida mostrou Carregando pasta e depois 320 itens. O servidor de teste era local com SSHFS somente leitura. O arraste levou o divisor de 50% a 60,876% e o clique duplo o restaurou. O inspetor suprimiu a prévia flutuante na lista e na grade. Reversão pelo binário anterior.
- **Cho** — Nas oito abas, conferi a geometria e a presença de conteúdo em 1.200 capturas em Sway isolado, combinando 15 temas, cinco escalas de 100% a 200%, janela de 720 × 450 e tela cheia. Conferi visualmente uma amostra. O teclado virtual avançou foco com Tab e ativou Conectividade com Enter. Digitou em Tana e Fumi e fechou pelo botão. A matriz não certifica contraste em todos os controles.
- **Fumi** — Criei uma nota temporária pelo teclado virtual, movi à lixeira e reabri o mesmo contexto. O texto ficou na lixeira e a nota não voltou. O evento NoteTrash registrou sucesso. A nota pessoal original não foi acessada.
- **Koma** — Cliquei nos controles de dois fluxos silenciosos temporários do painel Volumes. O servidor de áudio confirmou 30% e 70% independentes e dois eventos VolumeChange registraram sucesso.
- **Myaku** — Com um núcleo sob carga sustentada e prioridade reduzida, a interface mostrou o processo e atualizou o gráfico. O teste não saturou o computador para atingir o alerta global de 90%.
- **Obi** — O Persepolis registrou o menu via StatusNotifierWatcher em sessão isolada. O menu GPUI minimizou e restaurou a janela. A versão instalada fornece seis ações diretas e nenhum submenu.
- **Miru** — O seletor slurp, o grim e a área de transferência Wayland em sessão isolada produziram um PNG de 301 × 201. A leitura por wl-paste foi idêntica ao arquivo salvo.

## Revisão de escala e eventos

- O [teste de popups](../integrations/test-popups.sh) confirmou que teclado, Fumi, Koma e central do Suzu cabem em 640 × 400 lógicos. O teclado digitou em nota temporária, moveu o cursor à esquerda e fechou. O Koma estava sem dispositivos nessa sessão.
- A [verificação do Cho](../integrations/check-cho-layout.py) mede tamanho, posição e variação de cor. A revisão das paletas cobre 22 combinações por tema com contraste mínimo de 4,5:1.
- O [teste do Suzu](../integrations/test-suzu-events.py) registrou seis eventos de conexão e desconexão sem duplicação em ambiente simulado. No [teste de rede](../crates/okami-cho/tests/network_checkpoint.rs), o NetworkManager isolado restaurou a rota ativa e a salva após perda induzida de conectividade.
- As cinco integrações separadas cobriram Wi-Fi offline, áudio independente, reversão de rede, transferência entre volumes e carga real em um núcleo.

## Revisão de 01/01 · telas estreitas e regressões

- Cho — Em 640 × 400 a camada principal tem no máximo 14 colunas. As teclas 123 e ABC alternam entre as duas camadas, ambas com Fechar. O teste de cobertura compara a união dos códigos com o teclado completo.
- Fumi — Um rascunho sem arquivo não é uma nota excluída que reapareceu. A barra agora distingue descarte de rascunho e envio de arquivo à lixeira. Nos testes, o descarte preservou a nota vizinha e as quatro réplicas de metadados saíram da listagem após a exclusão.
- Tana — Um servidor SFTP local somente leitura, com atraso artificial de 60 ms em cada sentido, serviu 320 itens. F3 no teclado do Cho abriu a divisão e o Tana registrou a mudança. O teste de renovação de FileManager1 passou a esperar o nome no barramento privado antes das chamadas.
- Myaku — O critério de cinco leituras altas consecutivas passou com amostras reais de um núcleo ocupado. O uso agregado da máquina não foi elevado a 90%.
- Manutenção — Removidos um atalho de código sem uso para SFTP no Koma e um alias de paleta no Tana. O Cargo removeu 15,8 GiB de artefatos de desenvolvimento, incluindo compilações desta rodada. O perfil de produção foi preservado. Também foram removidos 11.100 arquivos sintéticos após conferir nome e conteúdo contra o gerador do teste antigo do Tana.

- Obi — Corrigida a posição do menu perto da borda direita. A simulação D-Bus com 16 ações longas passou em 640 × 400. O [teste dos popups](../integrations/test-popups.sh) cobre também a alternância 123/ABC e o descarte de rascunho.

## Limites da validação

- A máquina não tem placa Wi-Fi e não há adaptador Bluetooth disponível. Os testes físicos desses recursos ficam fora do escopo desta instalação. Continuam sem ensaio físico os eventos USB, uma queda real da internet, troca de resolução em monitor físico e alteração real das rotas do Tailscale. Os testes simulados anteriores permanecem registrados.
- O servidor SSHFS era local. A pausa forçou espera real de E/S e a rolagem respondeu, sem medir taxa de quadros nem latência de uma rede externa.
- A matriz não detecta todo recorte interno. Ainda falta conferir todas as transparências, alvos e sequências de foco. O teclado compacto foi verificado em 640 × 400. Abaixo desse tamanho não há garantia de 40 px por tecla. O teste do Fumi usou cópias dos metadados com texto fictício e preservou as notas pessoais.

## Fora da suíte

No boot de 01/01, o OpenTabletDriver iniciou e detectou a LetSketch. O systemd mediu 28,56 s no total, incluindo 10,93 s de firmware e 2,46 s em espaço de usuário. O atraso anterior de 46 s não reapareceu. Persistem quatro unidades com falha relacionadas ao TPM e dois erros X.509 de código -22. A Ethernet negociou 100 Mb/s full duplex embora ambos os lados anunciem gigabit. Não houve erros RX/TX na leitura. O responsável confirmou que o cabo limita a conexão a 100 Mb/s. Diagnóstico encerrado. O TPM foi detectado. O diário aponta ausência de inicialização dos NvPCR no initrd. A configuração do mkinitcpio usa udev e o hook systemd disponível inclui a unidade de inicialização que faltou. Os dois erros X.509 vieram da base UEFI db. O OpenSSL leu os cinco certificados, sem identificar por que o kernel rejeitou dois. A negociação da Ethernet e as chaves UEFI foram preservadas.


## Inicialização · correção instalada em 01/01/2027

- A imagem anterior não incluía a inicialização de NvPCR. O mkinitcpio passou a usar systemd e sd-vconsole, mantendo base, microcódigo, drivers, teclado e fsck. A imagem de produção contém o serviço de inicialização antecipada do TPM habilitado, as bibliotecas TSS e quatro definições NvPCR. Kernel e linha de comando conferidos byte a byte. As duas configurações GRUB passaram em grub-script-check.
- No boot das 14h29, o initrd com systemd carregou. As quatro falhas persistiram. O diário registrou que o udev ainda não havia processado o dispositivo TPM2 quando o serviço tentou inicializar os NvPCR. A ordem de inicialização precisa de investigação. Os erros X.509 da UEFI têm origem separada.
- Recuperação para este kernel — No GRUB, selecionar “Arch Linux - initrd anterior (recuperacao)”. A imagem anterior está em /boot/EFI/Recovery/arch-before-initrd-nghln6BC.efi e a configuração anterior em /root/okami-initrd-nghln6BC/original.conf. Após atualização de kernel, reconstruir com o preset linux em vez de reutilizar uma imagem de versão diferente.

## Instalação de 01/01/2027

O executável instalado foi comparado byte a byte com a compilação de produção pelos dez atalhos. O Suzu e o Obi voltaram ativos. A cópia anterior está no diretório okami-before-riot-g7gvbrmX da pasta local de dados. As janelas abertas anteriormente podem continuar usando a versão anterior até serem reabertas.


A atualização Neon foi conferida pelos atalhos Fumi, Miru e Suzu. O Suzu voltou ativo. Backup imediatamente anterior em okami-before-riot-PG8mlaat.

Segunda etapa Neon instalada e conferida pelos atalhos Fumi, Mado e Obi. Passaram 21 testes dos componentes e os ensaios isolados de interface e reconexão. Backup imediatamente anterior em okami-before-riot-DxqlJHJD.

Terceira etapa Neon instalada e conferida (Hibiki, Koma, Myaku, Cho e Tana). Passaram 103 testes unitários nos cinco módulos alterados. Backup imediatamente anterior em okami-before-riot-27Ws2k37.

Quarta etapa Neon instalada e conferida (Miru, Fumi, Mado e fundação WmBackend em okami-core). Passaram 39 testes unitários nos quatro pacotes alterados. Backup imediatamente anterior em okami-before-riot-S8IgJjuP.

Quinta etapa Neon instalada e conferida (Suzu, Obi e Cho). Passaram 47 testes unitários nos três pacotes alterados; suzu.service voltou ativo. Backup imediatamente anterior em okami-before-riot-P3H5yQ7F.

Sexta etapa Neon instalada e conferida (Suzu, Mado, Miru, Obi e Cho). A suíte completa do workspace passou com 173 testes unitários aprovados; suzu.service voltou ativo. Backup imediatamente anterior em okami-before-riot-wPktbAjI.

Sétima etapa Neon (escopo maior + integrações reais) instalada e validada: 175 testes unitários do workspace, Suzu flood 1.000 notificações, Suzu eventos, Suzu D-Bus NotificationClosed real (6,7 MiB PSS), Mado 5 ciclos, Hibiki 20 eventos via IPC/flock em Wayland real, e medição em repouso (Obi 21,3 MiB PSS / 0,00% CPU; Suzu 7,7 MiB PSS / 0,00% CPU). Backup em okami-before-riot-jIL8buMy.

## Auditoria geral · Etapa 8 · 01/01/2027

Decisões técnicas a partir do brief de auditoria geral pós-`1568be2`:
- **Eliminação de `.unwrap()` em produção:** substituídos `lock().unwrap()` por recuperação graciosa (`unwrap_or_else(|e| e.into_inner())`) em Suzu (`daemon.rs`), Koma (`app_main.rs`) e Hibiki (`app_main.rs`), e `path.parent().unwrap()` no Mado (`app_main.rs`). Verificado que `keyboard.rs:346` pertencia apenas a `#[test]`.
- **Expansão do `WmBackend` (`okami-core/src/wm.rs`):** adicionados `exit_session()` e `set_wallpaper(path)`; migrados `activewindow` do Fumi, `Logout`/`resize` do Mado e `set_wallpaper` do Tana e Miru. A refatoração monolítica dos arquivos de 3k–11k linhas e a consolidação `okami-shell` foram mantidas para etapas graduais dedicadas, evitando risco desnecessário de regressão nesta revisão.
- **`ShowItemProperties` no Tana:** implementado em `org.freedesktop.FileManager1` abrindo o Tana na pasta do item com `--inspect` + `--select` (ativando `preview_mode`).
- **Base compartilhada `okami-core::text_edit`:** criadas primitivas puras de edição por grafemas Unicode (NFD/ZWJ) com testes unitários para unificação progressiva entre Fumi, Mado e Tana.
- **Verificação do Miru `wl-copy`:** confirmado que `copy_png_to_clipboard` já usa `try_wait()` com deadline limitado, sem travar a thread GPUI.

## Evolução do Fumi · 01/01/2027

Aplicadas as melhorias do brief `05_fumi_correcoes_ergonomia_e_evolucao.md` (mark com seleção/toggle, Undo agrupado + Redo, pilha `trashed_stack` restaurando `.pin`, busca com destaque e auto-scroll, clique em linhas/checklists, checklists vivos, renomeação `F2`, `Ctrl+D`, estilização Markdown leve e botão explícito `MD` na barra superior para abrir o `.md` atual diretamente — sem ponte automática ao ecossistema). 13 testes unitários do Fumi aprovados.

## Evolução do Tana · colunas redimensionáveis e visual SSH/FTP · 01/01/2027

Implementado redimensionamento persistente de colunas na visão lista detalhada (`column_widths` em `config.rs`, alça de 6 px com `stop_propagation()` e duplo clique para resetar, travado por teste unitário `column_widths_persist_clamp_and_reset`) e destaque visual por painel em conexões SSH/SFTP (`p.warn`) e FTP (`#38bdf8`) com borda de 2 px e faixa de contexto remoto. Validado com 59 testes do Tana + ensaio de sessão com 10.000 arquivos.
