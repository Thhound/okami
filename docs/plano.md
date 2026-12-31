# Okami · Plano de produto e validação

Proposta para discussão. Cada etapa precisa funcionar em uma conta nova e preservar as escolhas de quem já usa a suíte.

## 1. Corrigir antes de expandir

- Suzu. Separar duração padrão, fixação manual e pausa individual. Ao sair do modo infinito, reagendar avisos que herdaram essa preferência. Testar 2, 4, 6 e 10 segundos, troca de modo com itens abertos, mouse sobre um único aviso, substituição e reinício da interface. Histórico independente da exibição.
- Cho. Verificar no compositor se a janela realmente flutua. Testar arraste pelo título e área vazia, oito direções de resize, restauração de geometria após desconectar monitor e retorno a uma janela visível. Preservar o acesso pelo teclado.
- Padrões. Comparar Abrir pasta, Mostrar na pasta, URI file:// com espaços e acentos, portal e atalhos explícitos. Implementar ShowItems e ShowFolders no Tana e ativação D-Bus que respeite o gerenciador escolhido. Validar mídia por família de tipos MIME.
- Áudio. Separar destino padrão de destino efetivo. Confirmar a rota após alteração com áudio tocando. Testar fone removido com alto-falante disponível sem emitir áudio em saída indevida.

## 2. Interface compartilhada

Remover gradientes e molduras empilhadas. Koma e Suzu com texto sombreado, ícone do Suzu preservado. Mado com nomes, favoritos por arraste e rótulo APP nos resultados. Manter Tana e Myaku opacos. Foco visível por teclado. Comparar tema claro, escuro e Riot em fundos claros, escuros e páginas com texto. Testar fontes serifada, sem serifa e monoespaçada em 100%, 150% e 200%, inclusive em 1280×720. Disponibilizar fundo de contraste opcional e restauração de padrões.

## 3. Cho como central de configurações

- Usuário como início. Busca por opção e links diretos para cada aplicativo. Sobre com versões, créditos e agradecimento.
- Aparência. Tema, fonte, tamanho e cor do texto. Galeria por monitor com imagens, cinco cores, hexadecimal e vídeo/GIF em loop silencioso, com pausa e alternativa estática.
- Tela e sessão. Listas dependentes de modo, escala e rotação. Mostrar taxa, proporção e área útil. Esc reverte antes de fechar. Processo independente reverte em 10 s se o Cho travar. Salvar só após confirmar. Separar apagar tela, bloquear, trocar usuário e encerrar sessão.
- Áudio. Saídas escolhidas, adicionar saída, perfis explicados, entrada, diagnóstico no fim. Mixer no Obi com medição real, mudo, volume e destino por aplicativo. Amplificação opcional até 200% compartilhada com controles de teclado. Estilos barra, fios, blocos, batidas, batimentos e raios.
- Rede. Hardware e perfis com criação, edição, ativação e exclusão confirmada. Reversão se uma mudança cortar a conexão. Bluetooth com dispositivos e pareamento. Tailscale ao lado de Rede, com estado, dispositivos e diagnóstico.
- Hyprland. Atalhos com conflitos, integração distribuída com a suíte e removível. Mouse por dispositivo, botões extras, perfis de sensibilidade. Teclado ABNT, ABNT2 e EUA, repetição e teclado virtual. Serviços em segundo plano com explicação e impacto de reiniciar.
- Aplicativos. Padrões em listas pesquisáveis. Terminal detectado com substituição manual e opções por emulador. Pacotes instalados com descrição, dependências e confirmação pelo gerenciador de pacotes no terminal.
- Mado. Busca por nome progressiva, cancelável e limitada às permissões do usuário. Escopo local configurável, volumes removíveis e remotos opcionais. Invalidar resultados ao desmontar ou perder acesso.

## 4. Distribuição

Destino local previsto em ~/Projects/t3/okami. Separar dados pessoais da configuração de exemplo. Auditar caminhos, IPs, credenciais, capturas, dependências e licenças antes do primeiro commit. Incluir instalação, desinstalação, migração, documentação e testes de compilação limpa. Confirmar destino e visibilidade antes de publicar.

## 5. Fumi · editor de notas

- Painel sob demanda como o Koma. Atalho Super + A, preservando Super + N para o Suzu. Esc salva e fecha. Sem processo residente próprio.
- Editor simples com texto, listas, checklists, desfazer, busca, notas fixadas, tema e tipografia da suíte. Persistência local em Markdown, salvamento automático atômico e restauração de cursor e rolagem.
- Capturar o contexto antes de o painel receber foco. Permitir vincular a nota a projeto, pasta, aplicativo ou espaço de trabalho. Exibir o vínculo e permitir troca manual. Usar nota global quando não houver contexto confiável.
- Validar retorno após fechar e após novo login, troca entre projetos do mesmo app, falha de escrita sem perda de texto e abertura sem identificação da janela ativa.

## Pesquisa futura · sessão gráfica nativa

Hipótese em discussão, fora da próxima entrega. Prototipar servidor gráfico próprio sobre Linux e cliente Fumi sem Wayland ou X11. Comparar com a implementação atual. Avaliar compatibilidade opcional com clientes externos em separado.
