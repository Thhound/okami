# Okami

Suíte de aplicativos para Linux em Rust, GPUI 0.3 e Lua 5.4. Este projeto usa o compositor existente. As integrações distribuídas foram preparadas para Hyprland com configuração Lua.

## Desenvolvimento

Use Rust com suporte à edição 2024 e LLD no Linux x86_64. A compilação usa as bibliotecas gráficas e de fontes exigidas pelo GPUI. A sessão de desktop precisa de D-Bus. As integrações usam ferramentas do sistema como pactl, nmcli, xdg-utils, hyprctl e hyprpaper. A listagem de pacotes usa Pacman.

```sh
cargo test --workspace
cargo build --release
cargo run --bin okami -- list
cargo run --bin okami -- fumi --note Projeto
```

O pacote okami-bin fornece o executável único. Cada aplicativo abre em seu próprio processo. Os módulos compartilhados ficam em okami-core, okami-theme e okami-ui. A entrada do Fumi fica em crates/okami-bin/src/fumi.rs.

## Atualização de uma sessão existente

```sh
bash integrations/install.sh target/release/okami --shortcuts
```

O instalador cria uma cópia dos arquivos substituídos na pasta de dados do usuário e atualiza o executável em ~/.local/bin. Não instala dependências do sistema. Omita --shortcuts para preservar a configuração de atalhos. Confira conflitos antes de importar o arquivo Lua. Reabra os aplicativos. Reinicie o serviço do Suzu para atualizar o daemon.

## Uso

- Super + A alterna o Fumi. Super + apóstrofo abre o Cho. Super + N continua disponível para o Suzu.
- Fumi salva Markdown em Fumi dentro de Documentos (XDG). Na primeira abertura copia as notas antigas sem sobrescrever arquivos. Ctrl+Tab abre a lista, Ctrl+N ou Ctrl+E cria uma nota, Ctrl+W move a nota para a lixeira. Ctrl+B e Ctrl+I formatam a palavra sob o cursor. A nota inicial usa aplicativo e espaço de trabalho quando disponíveis. Tab alterna entre as notas. Ctrl+F e Enter buscam a próxima correspondência. Ctrl+P prioriza a nota na próxima abertura. Ctrl+L insere uma tarefa. Ctrl+C copia a nota inteira. Ctrl+V cola. Ctrl+Z desfaz edições da nota aberta. Esc encerra o processo.
- Cho oferece o tema Riot em Temas. Os ajustes de tipografia e símbolos são locais. Reabra os outros aplicativos para carregá-los.
- A pesquisa por nome do Mado começa em três caracteres. Mostra até 150 resultados de arquivos e pastas. Ignora /proc, /sys, /dev e /run. A varredura pode acessar volumes montados e demorar em discos grandes.
- A seleção de pastas do Tana usa URLs file locais. O serviço D-Bus é ativado sob demanda, atende ShowFolders e ShowItems e encerra após 30 segundos. ShowItemProperties ainda não está disponível.
- A integração de celular aceita um arquivo privado ~/.config/okami/phone com uma linha por campo, na ordem de serial USB, endereço ADB remoto opcional e caminho opcional para o auxiliar local.

## Validação adicional

```sh
python3 integrations/test-guard.py
bash integrations/test-suzu.sh "$PWD/target/release/okami"
bash integrations/smoke.sh "$PWD/target/release/okami"
```

O último comando abre janelas na sessão atual. Os demais usam um compositor simulado ou um barramento D-Bus isolado. Consulte [o plano de produto](docs/plano.md) para os requisitos ainda em desenvolvimento.

## Recursos opcionais do Cho

- **Visual & Wall** aceita MP4, WebM, GIF, MKV e MOV locais. A galeria mostra 12 arquivos por página. Use “Abrir pasta no Tana” para localizar a pasta, copie o arquivo e atualize com F5. O vídeo toca em loop silencioso em todas as telas durante a sessão. O Obi restaura a animação ao iniciar. A imagem estática permanece como alternativa se o arquivo estiver ausente. Selecione uma imagem ou encerre a animação para voltar ao fundo estático.
- **Sistema** abre e fecha o teclado virtual. O instalador também cria o lançador “Teclado virtual” quando encontra o wvkbd-mobintl. O comando equivalente é `cho --keyboard`.
- As integrações usam [mpvpaper](https://github.com/GhostNaN/mpvpaper) e [wvkbd](https://git.sr.ht/~proycon/wvkbd), instalados separadamente em ~/.local/bin ou no PATH. Exigem sessão Wayland compatível e systemd de usuário. O Cho gerencia somente as unidades okami-wallpaper.service e okami-keyboard.service. Para diagnóstico, consulte `journalctl --user -u okami-wallpaper.service -u okami-keyboard.service`.
- **Mixer** aceita clique ou arraste em passos de 5% por aplicativo. O controle representa volume configurado. A amplificação opcional é habilitada em Áudio e vale durante a sessão.

## Áudio, sessão e dispositivos

No Cho, a aba Áudio controla a amplificação temporária, o estilo do medidor e a troca automática de saída. O limite de amplificação também vale para o Obi e para as ações de volume do Hibiki. O mixer usa um processo parec por reprodução enquanto estiver aberto. O nível é calculado em memória, sem gravação em arquivo. O suporte a monitoramento individual depende do servidor de áudio.

O Obi observa os eventos do pactl. Quando detecta uma saída removida, avisa pelo serviço de notificações. Com troca automática desmarcada, tenta silenciar os fluxos associados à saída anterior. O servidor de áudio pode mudar a rota antes dessa reação. Para áudio sensível, pause antes de desconectar o dispositivo.

A aba Rede consulta o BlueZ pelo busctl e, quando há adaptador, mostra controles de energia e conexão. O pareamento usa o Blueman. Em Sistema, o preset ABNT usa o layout br com modelo pc105 e o ABNT2 usa o modelo abnt2. Para editar atalhos ou o arquivo do terminal, escolha primeiro um editor para texto simples. A troca direta de usuário depende de dm-tool e de uma sessão compatível.
